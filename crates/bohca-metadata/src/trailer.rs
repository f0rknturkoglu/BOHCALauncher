//! Steam no longer has its trailers as one file, only as a stream: lists of short pieces, sound and
//! picture apart. Windows cannot follow such lists, but plays the pieces put together. So a trailer
//! is fetched into two files: first its beginning, to start with, then the whole. The files of the
//! last trailers are kept.
use crate::Told as _;
use crate::{bounded_response, safe_http};
use anyhow::{Context, Result, bail, ensure};
use bohca_core::{AccountFailure, t};
use reqwest::{Client, Url, redirect::Policy};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime},
};
use tokio::{io::AsyncWriteExt, task::JoinSet};

/// Twice the size would mean twice the wait and the data, for a picture beside the text of a game.
/// The large window plays the stream itself, as good as it gets.
const TALLEST: u32 = 480;
/// Seconds that are there before it starts. The rest arrives while they play.
const BEGINNING: f64 = 12.0;
const AT_ONCE: usize = 8;
/// A piece is there within a second, or its connection hangs and a new one does better.
const PATIENCE: Duration = Duration::from_secs(12);
const TRIES: usize = 3;
const MOST_PIECES: usize = 1200;
const LARGEST_PIECE: usize = 16 * 1024 * 1024;
const LARGEST_FILE: u64 = 256 * 1024 * 1024;
const KEPT_BYTES: u64 = 300 * 1024 * 1024;

pub fn is_stream(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| url.path().ends_with(".m3u8"))
}

#[derive(Clone, Debug)]
pub struct Files {
    pub picture: PathBuf,
    pub sound: Option<PathBuf>,
    /// Else only the beginning, and the whole follows.
    pub whole: bool,
    pub seconds: f64,
}

/// Fetches a trailer and waits for it. `ready` gets its beginning and then the whole. Ends early
/// once `leave` is set. Not for the thread that draws.
pub fn fetch(url: &str, folder: &Path, leave: &AtomicBool, ready: &dyn Fn(Files)) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let left = async {
            while !leave.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::select! {
            done = load(url, folder, ready) => done,
            () = left => bail!(AccountFailure::Unavailable),
        }
    })
}

async fn load(url: &str, folder: &Path, ready: &dyn Fn(Files)) -> Result<()> {
    let url = checked(Url::parse(url)?)?;
    let name = name_of(&url);
    let client = Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(PATIENCE)
        .user_agent(concat!("BOHCA/", env!("CARGO_PKG_VERSION")))
        .build()?;
    tokio::fs::create_dir_all(folder).await?;
    let streams = read_streams(&text(&client, &url).await?, &url)?;
    make_room(folder, &name);
    let place = |end: &str| folder.join(format!("{name}-{end}.mp4"));
    let mut picture = Track::new(&client, &streams.picture, folder).await?;
    let mut sound = match &streams.sound {
        Some(url) => Some(Track::new(&client, url, folder).await?),
        None => None,
    };
    let files = |begin: &str, whole: bool, sound: bool, seconds: f64| Files {
        picture: place(&format!("{begin}picture")),
        sound: sound.then(|| place(&format!("{begin}sound"))),
        whole,
        seconds,
    };
    let whole = files("", true, sound.is_some(), picture.seconds());
    let there = whole.picture.is_file() && whole.sound.as_ref().is_none_or(|path| path.is_file());
    if !there {
        let begin = files("begin-", false, sound.is_some(), picture.seconds());
        both(&client, &mut picture, sound.as_mut(), BEGINNING).await?;
        picture.copy(&begin.picture).await?;
        if let (Some(sound), Some(path)) = (&mut sound, &begin.sound) {
            sound.copy(path).await?;
        }
        ready(begin);
        both(&client, &mut picture, sound.as_mut(), f64::INFINITY).await?;
        picture.keep(&whole.picture)?;
        if let (Some(sound), Some(path)) = (sound, &whole.sound) {
            sound.keep(path)?;
        }
    }
    ready(whole);
    Ok(())
}

async fn both(
    client: &Client,
    picture: &mut Track,
    sound: Option<&mut Track>,
    until: f64,
) -> Result<()> {
    tokio::try_join!(picture.fetch(client, until), async {
        match sound {
            Some(sound) => sound.fetch(client, until).await,
            None => Ok(()),
        }
    })?;
    Ok(())
}

/// Only from where Steam keeps its trailers, whatever a list says.
fn checked(url: Url) -> Result<Url> {
    ensure!(
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.port_or_known_default() == Some(443)
            && (url.host_str()).is_some_and(|host| host.ends_with(".steamstatic.com")),
        t!("metadata.invalid_metadata_url")
    );
    Ok(url)
}

/// The same for the same trailer. The end of an address only says when the page last changed.
fn name_of(url: &Url) -> String {
    use md5::{Digest, Md5};
    let sum = Md5::digest(url.path().as_bytes());
    sum.iter().map(|byte| format!("{byte:02x}")).collect()
}

async fn bytes(client: &Client, url: &Url, most: usize) -> Result<Vec<u8>> {
    let mut tries = 1;
    loop {
        let answer = async {
            let answer = client
                .get(url.clone())
                .send_told()
                .await
                .map_err(safe_http)?;
            bounded_response(answer, most).await
        };
        match answer.await {
            Err(_) if tries < TRIES => tries += 1,
            answer => return answer,
        }
    }
}

async fn text(client: &Client, url: &Url) -> Result<String> {
    let bytes = bytes(client, url, 1024 * 1024).await?;
    String::from_utf8(bytes).context(AccountFailure::InvalidData)
}

#[derive(Debug, PartialEq)]
struct Streams {
    picture: Url,
    sound: Option<Url>,
}

/// The value of a name in a line of a list: `NAME=value` or `NAME="value"`.
fn attribute<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = line.split_once(':')?.1;
    loop {
        let (key, after) = rest.split_once('=')?;
        let (value, next) = match after.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"')?,
            None => after.split_at(after.find(',').unwrap_or(after.len())),
        };
        if key.trim() == name {
            return Some(value);
        }
        rest = next.strip_prefix(',')?;
    }
}

/// The largest picture that the player can show, and the sound that belongs to it.
fn read_streams(list: &str, base: &Url) -> Result<Streams> {
    let mut best: Option<((bool, u32), &str, Option<&str>)> = None;
    let mut lines = list.lines().map(str::trim);
    while let Some(line) = lines.next() {
        if !line.starts_with("#EXT-X-STREAM-INF:") {
            continue;
        }
        let height = attribute(line, "RESOLUTION")
            .and_then(|size| size.split_once('x')?.1.parse::<u32>().ok())
            .unwrap_or(0);
        let Some(address) = lines.find(|line| !line.is_empty() && !line.starts_with('#')) else {
            break;
        };
        // Of those that are all too tall, the smallest.
        let fits = height <= TALLEST;
        let rank = (fits, if fits { height } else { u32::MAX - height });
        if best.as_ref().is_none_or(|(other, ..)| rank > *other) {
            best = Some((rank, address, attribute(line, "AUDIO")));
        }
    }
    let (_, address, group) = best.context(AccountFailure::InvalidData)?;
    let sound = group.and_then(|group| {
        (list.lines())
            .filter(|line| line.starts_with("#EXT-X-MEDIA:"))
            .find(|line| {
                attribute(line, "TYPE") == Some("AUDIO")
                    && attribute(line, "GROUP-ID") == Some(group)
            })
            .and_then(|line| attribute(line, "URI"))
    });
    Ok(Streams {
        picture: checked(base.join(address)?)?,
        sound: (sound.map(|sound| checked(base.join(sound)?))).transpose()?,
    })
}

/// The addresses of all pieces in their order with the seconds they play, the one with the head of
/// the file first.
fn read_pieces(list: &str, base: &Url) -> Result<Vec<(Url, f64)>> {
    let locked = list
        .lines()
        .any(|line| line.starts_with("#EXT-X-KEY:") || line.starts_with("#EXT-X-BYTERANGE:"));
    let whole = list.lines().any(|line| line.trim() == "#EXT-X-ENDLIST");
    ensure!(whole && !locked, AccountFailure::InvalidData);
    let head = (list.lines())
        .find(|line| line.starts_with("#EXT-X-MAP:"))
        .and_then(|line| attribute(line, "URI"))
        .context(AccountFailure::InvalidData)?;
    let mut found = vec![(checked(base.join(head)?)?, 0.0)];
    let mut seconds = 0.0;
    for line in list.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if let Some(length) = line.strip_prefix("#EXTINF:") {
            let length = length.split(',').next().unwrap_or_default().parse::<f64>();
            seconds = length.unwrap_or(0.0).clamp(0.0, 60.0);
        } else if !line.starts_with('#') {
            found.push((checked(base.join(line)?)?, std::mem::take(&mut seconds)));
            ensure!(found.len() <= MOST_PIECES, AccountFailure::InvalidData);
        }
    }
    ensure!(found.len() > 1, AccountFailure::InvalidData);
    Ok(found)
}

/// The picture or the sound of a trailer while it is fetched.
struct Track {
    pieces: Vec<(Url, f64)>,
    next: usize,
    /// It gets its name only once it is whole. Two may fetch the same trailer.
    part: tempfile::NamedTempFile,
    writer: tokio::fs::File,
    size: u64,
}

impl Track {
    async fn new(client: &Client, list: &Url, folder: &Path) -> Result<Self> {
        let part = tempfile::Builder::new()
            .suffix(".part")
            .tempfile_in(folder)?;
        Ok(Self {
            pieces: read_pieces(&text(client, list).await?, list)?,
            next: 0,
            writer: tokio::fs::File::from_std(part.reopen()?),
            part,
            size: 0,
        })
    }

    fn seconds(&self) -> f64 {
        self.pieces.iter().map(|(_, seconds)| seconds).sum()
    }

    /// Fetches the pieces that play before `until`.
    async fn fetch(&mut self, client: &Client, until: f64) -> Result<()> {
        let mut begins = 0.0;
        let end = (self.pieces.iter())
            .take_while(|(_, seconds)| {
                let before = begins;
                begins += seconds;
                before < until
            })
            .count();
        while self.next < end {
            let some = &self.pieces[self.next..end.min(self.next + AT_ONCE)];
            let mut asked = JoinSet::new();
            for (at, (url, _)) in some.iter().cloned().enumerate() {
                let client = client.clone();
                asked.spawn(async move { (at, bytes(&client, &url, LARGEST_PIECE).await) });
            }
            let mut answers = vec![Vec::new(); some.len()];
            while let Some(done) = asked.join_next().await {
                let (at, answer) = done?;
                answers[at] = answer?;
            }
            self.next += answers.len();
            for bytes in answers {
                self.size += bytes.len() as u64;
                ensure!(self.size <= LARGEST_FILE, AccountFailure::InvalidData);
                self.writer.write_all(&bytes).await?;
            }
        }
        self.writer.flush().await?;
        Ok(())
    }

    async fn copy(&self, target: &Path) -> Result<()> {
        // The one that is there may be playing, and holds the same.
        if !tokio::fs::try_exists(target).await? {
            let name = target.with_extension("part");
            tokio::fs::copy(self.part.path(), &name).await?;
            tokio::fs::rename(name, target).await?;
        }
        Ok(())
    }

    fn keep(self, target: &Path) -> Result<()> {
        drop(self.writer);
        if !target.is_file() {
            self.part.persist(target)?;
        }
        Ok(())
    }
}

/// Takes away the oldest trailers until the rest is small. One that plays stays: Windows keeps it.
fn make_room(folder: &Path, name: &str) {
    let mut kept: Vec<(SystemTime, PathBuf, u64)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let file = entry.file_name().into_string().ok()?;
            let ours = file.ends_with("-picture.mp4") || file.ends_with("-sound.mp4");
            let about = entry.metadata().ok()?;
            (ours && about.is_file() && !file.starts_with(name))
                .then(|| Some((about.modified().ok()?, entry.path(), about.len())))?
        })
        .collect();
    kept.sort();
    let mut size: u64 = kept.iter().map(|(.., size)| size).sum();
    for (_, path, bytes) in kept {
        if size <= KEPT_BYTES {
            break;
        }
        if std::fs::remove_file(path).is_ok() {
            size -= bytes;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"#EXTM3U
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="audio",NAME="Default, all",DEFAULT=YES,URI="sound.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=5200000,CODECS="avc1.640029,mp4a.40.2",RESOLUTION=1920x1080,AUDIO="audio"
0.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=2600000,CODECS="avc1.640029,mp4a.40.2",RESOLUTION=1280x720,AUDIO="audio"
1.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=1400000,CODECS="avc1.640029,mp4a.40.2",RESOLUTION=854x480,AUDIO="audio"
2.m3u8
"#;

    fn base() -> Result<Url> {
        let url = "https://video.akamai.steamstatic.com/store_trailers/1/all.m3u8?t=5";
        Ok(Url::parse(url)?)
    }

    #[test]
    fn the_largest_picture_that_is_shown_is_taken_with_its_sound() -> Result<()> {
        let streams = read_streams(LIST, &base()?)?;
        assert!(streams.picture.path().ends_with("/1/2.m3u8"));
        assert!(
            streams
                .sound
                .is_some_and(|s| s.path().ends_with("/1/sound.m3u8"))
        );
        let tall = "#EXT-X-STREAM-INF:RESOLUTION=3840x2160\na.m3u8\n\
                    #EXT-X-STREAM-INF:RESOLUTION=1920x1080\nb.m3u8";
        let streams = read_streams(tall, &base()?)?;
        assert!(streams.picture.path().ends_with("b.m3u8") && streams.sound.is_none());
        assert!(read_streams("#EXTM3U", &base()?).is_err());
        Ok(())
    }

    #[test]
    fn pieces_come_in_their_order_and_only_from_steam() -> Result<()> {
        let list =
            "#EXTM3U\n#EXT-X-MAP:URI=\"d/head.m4s\"\n#EXTINF:3\nd/1.m4s\n#EXTINF:2.5,\nd/2.m4s\n";
        // A list without an end is still being written.
        assert!(read_pieces(list, &base()?).is_err());
        let list = format!("{list}#EXT-X-ENDLIST\n");
        let pieces = read_pieces(&list, &base()?)?;
        let names: Vec<_> = (pieces.iter())
            .filter_map(|(url, _)| url.path().rsplit('/').next())
            .collect();
        assert_eq!(names, ["head.m4s", "1.m4s", "2.m4s"]);
        let seconds: Vec<f64> = pieces.iter().map(|(_, seconds)| *seconds).collect();
        assert_eq!(seconds, [0.0, 3.0, 2.5]);
        for bad in ["https://example.com/1.m4s", "http://a.steamstatic.com/1"] {
            assert!(read_pieces(&list.replace("d/1.m4s", bad), &base()?).is_err());
        }
        assert!(is_stream(base()?.as_str()) && !is_stream("https://a.steamstatic.com/a.mp4"));
        Ok(())
    }

    #[test]
    fn leaving_ends_the_wait() {
        let gone = AtomicBool::new(true);
        let dir = std::env::temp_dir().join("bohca-trailer-that-is-left");
        let began = std::time::Instant::now();
        assert!(fetch("https://example.com/all.m3u8", &dir, &gone, &|_| {}).is_err());
        assert!(began.elapsed() < Duration::from_secs(2));
    }

    #[test]
    #[ignore = "asks Steam"]
    fn a_trailer_of_today_is_fetched() -> Result<()> {
        let runtime = tokio::runtime::Runtime::new()?;
        let media = runtime.block_on(crate::Providers::new()?.fetch_game_media(
            Some("2246340"),
            "Monster Hunter Wilds",
            None,
        ))?;
        let url = (media.trailers.iter())
            .find_map(|trailer| trailer.video_url.clone())
            .context("no trailer")?;
        let dir = tempfile::tempdir()?;
        let began = std::time::Instant::now();
        let found = std::cell::RefCell::new(Vec::new());
        fetch(&url, dir.path(), &AtomicBool::new(false), &|files| {
            let size = std::fs::metadata(&files.picture).map_or(0, |about| about.len());
            println!("{size} bytes in {:?}: {files:?}", began.elapsed());
            found.borrow_mut().push((files, size));
        })?;
        let found = found.into_inner();
        let [(begin, few), (whole, all)] = found.as_slice() else {
            bail!("{found:?}");
        };
        assert!(!begin.whole && whole.whole && *few > 100_000 && few < all);
        assert!(whole.sound.as_ref().is_some_and(|path| path.is_file()));
        assert!(whole.seconds > BEGINNING);
        assert_eq!(std::fs::read_dir(dir.path())?.count(), 4);
        Ok(())
    }
}
