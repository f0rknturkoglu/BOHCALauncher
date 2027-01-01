//! Fetches the large files of a game. An interrupted download goes on where it stopped: what is
//! on the disk is checked first, and only what is missing or damaged is asked for again. So
//! nothing needs to be noted along the way, and a power cut costs a few megabytes at most.
use crate::Told as _;
use anyhow::{Context, Result, bail, ensure};
use bohca_core::t;
use md5::{Digest, Md5};
use reqwest::{Client, Response, StatusCode, header, redirect::Policy};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const LARGEST_CHECKS: usize = 8 * 1024 * 1024;
/// How often a pause is noticed.
const LOOK: Duration = Duration::from_millis(250);
const PATIENCE: Duration = Duration::from_secs(40);
/// Failures in a row, without anything arriving in between.
const ATTEMPTS: u32 = 6;
/// Data is forced onto the disk this often. Without checksums for its pieces, this much of the
/// end of a file is fetched again.
const SAFE: u64 = 64 * 1024 * 1024;

type Sum = [u8; 16];

#[derive(Clone, Debug, PartialEq, Eq)]
struct Piece {
    from: u64,
    /// The first byte after it.
    to: u64,
    sum: Sum,
}

/// What the store says about a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Checks {
    size: u64,
    whole: Option<Sum>,
    /// Without gaps from the first to the last byte, or none at all.
    pieces: Vec<Piece>,
}

/// A file that can be fetched. The address is a temporary one: it is never shown or stored.
#[derive(Clone)]
pub struct Found {
    url: String,
    pub name: String,
    pub size: u64,
    checks: Option<Checks>,
}

/// In errors that come from the connection: trying again later may help.
#[derive(Debug)]
pub struct Lost;
impl std::fmt::Display for Lost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(t!("fetch.connection_lost"))
    }
}
impl std::error::Error for Lost {}

/// Why fetching ended without an error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    Whole(PathBuf),
    Stopped,
    /// The temporary address is too old; the store has to give a new one.
    Expired,
}

/// What the one who asked gets to say and hear while a file is fetched.
pub trait Watch {
    fn stop(&self) -> bool;
    /// Bytes of this file that are here and right.
    fn at(&self, bytes: u64);
    fn checking(&self, _now: bool) {}
    /// How long to rest after so many bytes, so that others get something of the line too.
    fn rest(&self, _bytes: usize) -> Duration {
        Duration::ZERO
    }
}

#[derive(Clone)]
pub struct Fetcher {
    client: Client,
}

impl Fetcher {
    pub fn new(https_only: bool) -> Result<Self> {
        Self::with_redirects(https_only, Policy::limited(5))
    }

    pub fn with_redirects(https_only: bool, redirects: Policy) -> Result<Self> {
        Ok(Self {
            client: Client::builder()
                .https_only(https_only)
                .redirect(redirects)
                .connect_timeout(Duration::from_secs(15))
                // The checksums count for the bytes as they are stored.
                .no_gzip()
                .user_agent("BOHCA")
                .build()?,
        })
    }

    async fn ask(&self, url: &str, from: u64, to: Option<u64>) -> Result<Response> {
        let to = to.map(|to| to.to_string()).unwrap_or_default();
        let request = self
            .client
            .get(url)
            .header(header::RANGE, format!("bytes={from}-{to}"));
        tokio::time::timeout(PATIENCE, request.send_told())
            .await
            .map_err(|_| Lost)?
            .map_err(|error| super::safe_http(error).context(Lost))
    }

    /// Asks for name, size and checksums. `None` when the address is too old.
    pub async fn look(&self, url: &str) -> Result<Option<Found>> {
        let Some(mut found) = self.measure(url, file_name(url)?).await? else {
            return Ok(None);
        };
        // Some files have none. That is no reason to refuse them: installers check themselves.
        let checks = self.checks(url).await.ok().flatten();
        found.checks = checks.filter(|checks| checks.size == found.size);
        Ok(Some(found))
    }

    /// For stores that tell the name, and perhaps the checksum, somewhere else.
    pub async fn look_for(
        &self,
        url: &str,
        name: &str,
        md5: Option<&str>,
    ) -> Result<Option<Found>> {
        let plain = Path::new(name).file_name().is_some_and(|last| last == name);
        ensure!(plain, t!("fetch.unexpected_file"));
        let Some(mut found) = self.measure(url, name.to_owned()).await? else {
            return Ok(None);
        };
        found.checks = md5.and_then(sum_from).map(|sum| Checks {
            size: found.size,
            whole: Some(sum),
            pieces: Vec::new(),
        });
        Ok(Some(found))
    }

    async fn measure(&self, url: &str, name: String) -> Result<Option<Found>> {
        let first = self.ask(url, 0, Some(0)).await?;
        if is_expired(first.status()) {
            return Ok(None);
        }
        ensure!(
            first.status().is_success(),
            t!("fetch.server_said", status = first.status().as_u16())
        );
        let size = match range_of(&first) {
            Some((_, total)) => total,
            None => first.content_length().unwrap_or(0),
        };
        drop(first);
        ensure!(size > 0, t!("fetch.size_unknown"));
        Ok(Some(Found {
            url: url.to_owned(),
            name,
            size,
            checks: None,
        }))
    }

    async fn checks(&self, url: &str) -> Result<Option<Checks>> {
        let mut address = reqwest::Url::parse(url)?;
        let path = format!("{}.xml", address.path());
        address.set_path(&path);
        let response = tokio::time::timeout(PATIENCE, self.client.get(address).send_told())
            .await?
            .map_err(super::safe_http)?;
        if !response.status().is_success() {
            return Ok(None);
        }
        let bytes = super::bounded_response(response, LARGEST_CHECKS).await?;
        Ok(read_checks(&String::from_utf8_lossy(&bytes)))
    }

    /// Fetches the file into `folder`, or what is still missing of it.
    pub async fn fetch(&self, found: &Found, folder: &Path, watch: &dyn Watch) -> Result<End> {
        std::fs::create_dir_all(folder)?;
        let target = folder.join(&found.name);
        // The last step gives a file its name, after it was checked and safely stored.
        if std::fs::metadata(&target).is_ok_and(|m| m.len() == found.size) {
            watch.at(found.size);
            return Ok(End::Whole(target));
        }
        let part = folder.join(format!("{}.part", found.name));
        let writing = || t!("fetch.write", name = found.name);
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&part)
            .with_context(writing)?;
        let nothing = Checks::default();
        let checks = found.checks.as_ref().unwrap_or(&nothing);
        watch.checking(true);
        let kept = kept(&mut file, found.size, checks, watch);
        watch.checking(false);
        let Some(mut at) = kept.with_context(writing)? else {
            return Ok(End::Stopped);
        };
        file.set_len(at).with_context(writing)?;
        file.seek(SeekFrom::Start(at)).with_context(writing)?;
        watch.at(at);

        let mut failures = 0;
        let mut damaged = 0;
        while at < found.size {
            let before = at;
            match self.stream(found, checks, &mut file, &mut at, watch).await {
                Ok(Stream::Stopped) => {
                    // Cut to what is known to be right, so that the shown state is true.
                    file.set_len(at).with_context(writing)?;
                    file.sync_all().with_context(writing)?;
                    return Ok(End::Stopped);
                }
                Ok(Stream::Expired) => return Ok(End::Expired),
                Ok(Stream::Damaged) => {
                    damaged += 1;
                    ensure!(damaged < 4, t!("fetch.damaged", name = found.name));
                }
                Ok(Stream::Ended) => {}
                Err(error) => {
                    if error.downcast_ref::<std::io::Error>().is_some() {
                        return Err(error.context(writing()));
                    }
                    if at > before {
                        failures = 0;
                    }
                    failures += 1;
                    if failures >= ATTEMPTS {
                        return Err(error.context(Lost));
                    }
                    let until = Instant::now() + Duration::from_secs(1 << failures.min(5));
                    while Instant::now() < until {
                        if watch.stop() {
                            file.sync_all().with_context(writing)?;
                            return Ok(End::Stopped);
                        }
                        tokio::time::sleep(LOOK).await;
                    }
                }
            }
            // Bytes behind the last good piece are written again.
            file.set_len(at).with_context(writing)?;
            file.seek(SeekFrom::Start(at)).with_context(writing)?;
            watch.at(at);
        }
        file.sync_all().with_context(writing)?;
        if checks.pieces.is_empty()
            && let Some(sum) = checks.whole
        {
            file.seek(SeekFrom::Start(0)).with_context(writing)?;
            watch.checking(true);
            let right = sum_of(&mut file, found.size, watch).with_context(writing)?;
            watch.checking(false);
            let Some(right) = right else {
                return Ok(End::Stopped);
            };
            if right != sum {
                drop(file);
                std::fs::remove_file(&part).with_context(writing)?;
                bail!(t!("fetch.damaged", name = found.name));
            }
        }
        drop(file);
        std::fs::rename(&part, &target).with_context(writing)?;
        Ok(End::Whole(target))
    }

    /// Reads from `at` on. When it returns, `at` stands behind the last byte that counts.
    async fn stream(
        &self,
        found: &Found,
        checks: &Checks,
        file: &mut File,
        at: &mut u64,
        watch: &dyn Watch,
    ) -> Result<Stream> {
        let mut response = self.ask(&found.url, *at, None).await?;
        let status = response.status();
        if is_expired(status) {
            return Ok(Stream::Expired);
        }
        ensure!(
            status.is_success(),
            t!("fetch.server_said", status = status.as_u16())
        );
        if status != StatusCode::PARTIAL_CONTENT || range_of(&response).map(|r| r.0) != Some(*at) {
            // This server sends the file from its start only.
            ensure!(
                status == StatusCode::OK,
                t!("fetch.server_said", status = status.as_u16())
            );
            file.set_len(0)?;
            file.seek(SeekFrom::Start(0))?;
            *at = 0;
        }
        let mut piece = checks.pieces.partition_point(|p| p.to <= *at);
        let mut sum = Md5::new();
        let mut position = *at;
        let mut synced = position;
        let mut heard = Instant::now();
        loop {
            if watch.stop() {
                return Ok(Stream::Stopped);
            }
            let Ok(next) = tokio::time::timeout(LOOK, response.chunk()).await else {
                ensure!(heard.elapsed() < PATIENCE, Lost);
                continue;
            };
            let Some(chunk) = next.map_err(super::safe_http)? else {
                ensure!(position >= found.size, Lost);
                return Ok(Stream::Ended);
            };
            let rest = watch.rest(chunk.len());
            if !rest.is_zero() {
                tokio::time::sleep(rest).await;
            }
            heard = Instant::now();
            let room = usize::try_from(found.size - position).unwrap_or(usize::MAX);
            let mut rest = chunk.get(..room.min(chunk.len())).unwrap_or_default();
            file.write_all(rest)?;
            while !rest.is_empty() {
                let Some(current) = checks.pieces.get(piece) else {
                    // Nothing to check these against.
                    position += rest.len() as u64;
                    *at = position;
                    break;
                };
                let left = usize::try_from(current.to - position).unwrap_or(usize::MAX);
                let (now, later) = rest.split_at(left.min(rest.len()));
                sum.update(now);
                position += now.len() as u64;
                rest = later;
                if position == current.to {
                    if <Sum>::from(sum.finalize_reset()) != current.sum {
                        return Ok(Stream::Damaged);
                    }
                    piece += 1;
                    *at = position;
                }
            }
            watch.at(position);
            if position - synced >= SAFE {
                file.sync_data()?;
                synced = position;
            }
            if position >= found.size {
                return Ok(Stream::Ended);
            }
        }
    }
}

enum Stream {
    Ended,
    Stopped,
    Expired,
    Damaged,
}

fn is_expired(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::GONE
    )
}

/// The start of what was sent and the size of the whole file.
fn range_of(response: &Response) -> Option<(u64, u64)> {
    let text = response
        .headers()
        .get(header::CONTENT_RANGE)?
        .to_str()
        .ok()?;
    let (range, total) = text.strip_prefix("bytes ")?.split_once('/')?;
    Some((range.split_once('-')?.0.parse().ok()?, total.parse().ok()?))
}

/// The last part of the address, if it is a plain name of an installer.
fn file_name(url: &str) -> Result<String> {
    let url = reqwest::Url::parse(url)?;
    let last = url.path().rsplit('/').next().unwrap_or_default();
    let mut bytes = Vec::with_capacity(last.len());
    let mut rest = last.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let digits = [rest.next(), rest.next()].map(|d| d.and_then(|d| (d as char).to_digit(16)));
        let [Some(high), Some(low)] = digits else {
            bail!(t!("fetch.unexpected_file"));
        };
        bytes.push((high * 16 + low) as u8);
    }
    let name = String::from_utf8(bytes)?;
    let (stem, end) = name.rsplit_once('.').unwrap_or_default();
    let plain = (1..=160).contains(&stem.len())
        && !stem.starts_with('.')
        && !stem.contains("..")
        && stem
            .chars()
            .all(|c| c.is_alphanumeric() || " _-.()[]+,'&!".contains(c));
    ensure!(
        plain && ["exe", "bin"].contains(&end.to_ascii_lowercase().as_str()),
        t!("fetch.unexpected_file")
    );
    Ok(name)
}

fn sum_from(text: &str) -> Option<Sum> {
    crate::updates::from_hex(text).ok()?.try_into().ok()
}

/// Reads `<file md5="…" total_size="…"><chunk from="0" to="9">…</chunk>…</file>`. The last byte
/// of a chunk is part of it.
fn read_checks(text: &str) -> Option<Checks> {
    fn value<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
        let (_, after) = tag.split_once(&format!(" {name}=\""))?;
        Some(after.split_once('"')?.0)
    }
    let (_, after) = text.split_once("<file ")?;
    let (head, body) = after.split_once('>')?;
    let head = format!(" {head}");
    let size: u64 = value(&head, "total_size")?.parse().ok()?;
    let mut pieces = Vec::new();
    let mut end = 0;
    for chunk in body.split("<chunk ").skip(1) {
        let (tag, rest) = chunk.split_once('>')?;
        let tag = format!(" {tag}");
        let from: u64 = value(&tag, "from")?.parse().ok()?;
        let to = value(&tag, "to")?.parse::<u64>().ok()?.checked_add(1)?;
        let sum = sum_from(rest.split_once('<')?.0)?;
        if from != end || to <= from || value(&tag, "method").is_some_and(|m| m != "md5") {
            return None;
        }
        end = to;
        pieces.push(Piece { from, to, sum });
    }
    if !pieces.is_empty() && end != size {
        return None;
    }
    Some(Checks {
        size,
        whole: value(&head, "md5").and_then(sum_from),
        pieces,
    })
}

/// How many bytes from the start are here and right. `None` when it was stopped.
fn kept(
    file: &mut File,
    size: u64,
    checks: &Checks,
    watch: &dyn Watch,
) -> std::io::Result<Option<u64>> {
    let length = file.metadata()?.len().min(size);
    if checks.pieces.is_empty() {
        // The end may never have reached the disk.
        return Ok(Some(length.saturating_sub(SAFE)));
    }
    file.seek(SeekFrom::Start(0))?;
    let mut right = 0;
    for piece in checks.pieces.iter().take_while(|p| p.to <= length) {
        match sum_of(file, piece.to - piece.from, watch)? {
            Some(sum) if sum == piece.sum => right = piece.to,
            Some(_) => break,
            None => return Ok(None),
        }
        watch.at(right);
    }
    Ok(Some(right))
}

/// The checksum of the next `length` bytes. `None` when it was stopped.
fn sum_of(file: &mut File, length: u64, watch: &dyn Watch) -> std::io::Result<Option<Sum>> {
    let mut sum = Md5::new();
    let mut buffer = vec![0; 1024 * 1024];
    let mut left = length;
    while left > 0 {
        if watch.stop() {
            return Ok(None);
        }
        let want = usize::try_from(left)
            .unwrap_or(usize::MAX)
            .min(buffer.len());
        let read = file.read(&mut buffer[..want])?;
        if read == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        sum.update(&buffer[..read]);
        left -= read as u64;
    }
    Ok(Some(sum.finalize().into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        cell::Cell,
        io::{BufRead, BufReader},
        net::TcpListener,
        sync::{
            Arc,
            atomic::{AtomicU64, AtomicUsize, Ordering},
        },
    };

    #[derive(Default)]
    struct Eye {
        at: Cell<u64>,
        stop_at: Option<u64>,
    }
    impl Watch for Eye {
        fn stop(&self) -> bool {
            self.stop_at.is_some_and(|stop| self.at.get() >= stop)
        }
        fn at(&self, bytes: u64) {
            self.at.set(bytes);
        }
    }

    fn sum(bytes: &[u8]) -> String {
        crate::updates::to_hex(&Md5::digest(bytes))
    }

    const PIECE: usize = 100_000;

    /// What a server does wrong.
    #[derive(Clone, Copy, PartialEq)]
    enum Fault {
        None,
        /// Hangs up after this many bytes of every answer.
        HangsUp(usize),
        /// One wrong byte, the first time it is sent.
        Damages(usize),
        NoRanges,
        NoChecks,
        Expired,
    }

    struct Server {
        address: String,
        sent: Arc<AtomicU64>,
    }

    fn serve(data: Vec<u8>, fault: Fault) -> Result<Server> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = format!(
            "http://{}/game/setup%20game_1.0.exe?token=x",
            listener.local_addr()?
        );
        let sent = Arc::new(AtomicU64::new(0));
        let counter = sent.clone();
        let answers = Arc::new(AtomicUsize::new(0));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (data, counter, answers) = (data.clone(), counter.clone(), answers.clone());
                std::thread::spawn(move || -> Result<()> {
                    let mut stream = stream;
                    let mut lines = BufReader::new(stream.try_clone()?).lines();
                    let request = lines.next().context("no request")??;
                    let mut from = None;
                    for line in lines {
                        let line = line?;
                        if let Some(range) = line.to_lowercase().strip_prefix("range: bytes=") {
                            let (start, end) = range.split_once('-').unwrap_or_default();
                            from = Some((start.parse::<usize>()?, end.parse::<usize>().ok()));
                        }
                        if line.is_empty() {
                            break;
                        }
                    }
                    if request.contains(".xml") {
                        let pieces: String = data
                            .chunks(PIECE)
                            .enumerate()
                            .map(|(i, bytes)| {
                                let from = i * PIECE;
                                let to = from + bytes.len() - 1;
                                format!("<chunk id=\"{i}\" from=\"{from}\" to=\"{to}\" method=\"md5\">{}</chunk>\n", sum(bytes))
                            })
                            .collect();
                        let xml = format!(
                            "<file name=\"setup\" available=\"1\" md5=\"{}\" chunks=\"1\" timestamp=\"\" total_size=\"{}\">\n{pieces}</file>",
                            sum(&data),
                            data.len()
                        );
                        let status = if fault == Fault::NoChecks {
                            "404 Not Found"
                        } else {
                            "200 OK"
                        };
                        write!(
                            stream,
                            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{xml}",
                            xml.len()
                        )?;
                        return Ok(());
                    }
                    if fault == Fault::Expired {
                        write!(
                            stream,
                            "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        )?;
                        return Ok(());
                    }
                    let (start, end) = from
                        .filter(|_| fault != Fault::NoRanges)
                        .unwrap_or_default();
                    let end = end.map_or(data.len(), |end| end + 1);
                    let mut body = data[start..end].to_vec();
                    let status = if fault == Fault::NoRanges {
                        "200 OK".to_owned()
                    } else {
                        format!(
                            "206 Partial Content\r\nContent-Range: bytes {start}-{}/{}",
                            end - 1,
                            data.len()
                        )
                    };
                    write!(
                        stream,
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    )?;
                    if body.len() > 1 {
                        let turn = answers.fetch_add(1, Ordering::Relaxed);
                        match fault {
                            Fault::HangsUp(after) => body.truncate(after),
                            Fault::Damages(byte) if turn == 0 => body[byte] ^= 1,
                            _ => {}
                        }
                        counter.fetch_add(body.len() as u64, Ordering::Relaxed);
                    }
                    stream.write_all(&body)?;
                    Ok(())
                });
            }
        });
        Ok(Server { address, sent })
    }

    fn data() -> Vec<u8> {
        (0..1_050_003u32).map(|i| (i * 7 + i / 251) as u8).collect()
    }

    fn run<T>(work: impl Future<Output = T>) -> Result<T> {
        Ok(tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(work))
    }

    fn fetched(server: &Server, folder: &Path, eye: &Eye) -> Result<End> {
        run(async {
            let fetcher = Fetcher::new(false)?;
            let found = fetcher.look(&server.address).await?.context("expired")?;
            assert_eq!(found.name, "setup game_1.0.exe");
            assert_eq!(found.size, data().len() as u64);
            fetcher.fetch(&found, folder, eye).await
        })?
    }

    #[test]
    fn a_file_arrives_whole_even_with_a_bad_connection() -> Result<()> {
        for fault in [
            Fault::None,
            Fault::HangsUp(400_000),
            Fault::Damages(250_000),
            Fault::NoRanges,
            Fault::NoChecks,
        ] {
            let folder = tempfile::tempdir()?;
            let server = serve(data(), fault)?;
            let eye = Eye::default();
            let end = fetched(&server, folder.path(), &eye)?;
            let target = folder.path().join("setup game_1.0.exe");
            assert_eq!(end, End::Whole(target.clone()));
            assert!(std::fs::read(&target)? == data());
            assert_eq!(eye.at.get(), data().len() as u64);
            assert_eq!(std::fs::read_dir(folder.path())?.count(), 1);
            // It is not fetched twice.
            let sent = server.sent.load(Ordering::Relaxed);
            fetched(&server, folder.path(), &Eye::default())?;
            // Without ranges, asking for the size already sends everything.
            let same = server.sent.load(Ordering::Relaxed) == sent;
            assert!(same || fault == Fault::NoRanges);
        }
        Ok(())
    }

    #[test]
    fn it_goes_on_after_a_power_cut_and_repairs_what_was_lost() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let part = folder.path().join("setup game_1.0.exe.part");
        // Six pieces were written, but the last two never reached the disk.
        let mut torn = data()[..600_000].to_vec();
        torn[400_000..].fill(0);
        std::fs::write(&part, torn)?;
        let server = serve(data(), Fault::None)?;
        fetched(&server, folder.path(), &Eye::default())?;
        assert!(std::fs::read(folder.path().join("setup game_1.0.exe"))? == data());
        assert_eq!(server.sent.load(Ordering::Relaxed), 650_003);
        Ok(())
    }

    #[test]
    fn a_pause_keeps_what_is_there() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let server = serve(data(), Fault::None)?;
        let eye = Eye {
            stop_at: Some(300_000),
            ..Default::default()
        };
        assert_eq!(fetched(&server, folder.path(), &eye)?, End::Stopped);
        let kept = std::fs::metadata(folder.path().join("setup game_1.0.exe.part"))?.len();
        assert!(
            kept >= 200_000 && kept.is_multiple_of(PIECE as u64),
            "{kept}"
        );
        let end = fetched(&server, folder.path(), &Eye::default())?;
        assert!(matches!(end, End::Whole(_)));
        assert!(std::fs::read(folder.path().join("setup game_1.0.exe"))? == data());
        Ok(())
    }

    #[test]
    fn an_old_address_is_told_apart_from_a_failure() -> Result<()> {
        let server = serve(data(), Fault::Expired)?;
        let found = run(async { Fetcher::new(false)?.look(&server.address).await })??;
        assert!(found.is_none());
        Ok(())
    }

    #[test]
    fn a_missing_connection_is_no_final_failure() -> Result<()> {
        // Nobody listens there any more.
        let address = TcpListener::bind("127.0.0.1:0")?.local_addr()?;
        let url = format!("http://{address}/setup.exe");
        let error = run(async { Fetcher::new(false)?.look(&url).await })?.err();
        assert!(error.is_some_and(|error| error.downcast_ref::<Lost>().is_some()));
        Ok(())
    }

    #[test]
    fn only_plain_installer_names_are_taken() {
        for good in [
            "https://cdn.example/token=a~b/setup_game_1.0_(64bit)_(123).exe",
            "https://cdn.example/x/setup_game-1.bin?a=/../b.dll",
        ] {
            assert!(file_name(good).is_ok(), "{good}");
        }
        for bad in [
            "https://cdn.example/x/readme.html",
            "https://cdn.example/x/..%5C..%5Cevil.exe",
            "https://cdn.example/x/a%2Fb.exe",
            "https://cdn.example/x/a:b.exe",
            "https://cdn.example/x/.exe",
            "https://cdn.example/",
        ] {
            assert!(file_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn checksums_with_gaps_are_not_trusted() {
        let sum = "00".repeat(16);
        let xml = |second: u64| {
            format!(
                "<file name=\"a\" md5=\"{sum}\" total_size=\"20\"><chunk id=\"0\" from=\"0\" to=\"9\" method=\"md5\">{sum}</chunk><chunk id=\"1\" from=\"{second}\" to=\"19\" method=\"md5\">{sum}</chunk></file>"
            )
        };
        assert_eq!(read_checks(&xml(10)).map(|c| c.pieces.len()), Some(2));
        assert_eq!(read_checks(&xml(11)), None);
        assert_eq!(read_checks("<html>"), None);
    }
}
