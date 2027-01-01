//! Pictures and details of console games. A game of the same name for something else must not be
//! taken for them, so everything here is asked for one console.
use super::*;
use bohca_core::{
    emulation::{Platform, title_of},
    search::plain_words,
};
use std::cmp::Reverse;

/// The pictures that RetroArch uses too. They lie in one folder for every console and are named
/// like the files of the games. No key is needed.
const COLLECTION: &str = "https://thumbnails.libretro.com/";
/// Lists of names that are remembered while BOHCA runs.
const KEPT_LISTS: usize = 6;
/// Characters that the collection does not have in names.
const NOT_IN_NAMES: [char; 11] = ['&', '*', '/', ':', '`', '<', '>', '?', '\\', '|', '"'];
/// Marks of versions that only few have.
const UNUSUAL: [&str; 9] = [
    "beta",
    "proto",
    "demo",
    "sample",
    "pirate",
    "aftermarket",
    "unl",
    "kiosk",
    "test program",
];

pub(super) type Lists = Arc<Mutex<Vec<(String, Arc<Vec<String>>)>>>;

impl Providers {
    /// The box or the logo of a game, or nothing if the collection does not have it.
    /// `file` is the name of the game's file without its ending.
    pub async fn console_artwork(
        &self,
        console: Platform,
        file: &str,
        title: &str,
        kind: ArtworkKind,
        root: &Path,
        game: &str,
    ) -> Result<Option<MetadataResult>> {
        Uuid::parse_str(game).context(t!("metadata.invalid_canonical_game_id"))?;
        let folder = match kind {
            ArtworkKind::Grid => "Named_Boxarts",
            ArtworkKind::Logo => "Named_Logos",
            ArtworkKind::Hero | ArtworkKind::Icon => return Ok(None),
        };
        // The files of arcade games only have short names.
        let file = if console == Platform::Arcade {
            title
        } else {
            file
        };
        for system in console.pictures() {
            let names = self.names_in(system, folder).await?;
            let Some(name) = fitting(&names, file, title) else {
                continue;
            };
            let url = address(&[system, folder, &format!("{name}.png")])?;
            let Some(bytes) = self.listed(&url).await? else {
                continue;
            };
            let (root, game) = (root.to_owned(), game.to_owned());
            let (path, thumbnail) = tokio::task::spawn_blocking(move || {
                let framed = (kind == ArtworkKind::Grid)
                    .then(|| framed(&bytes))
                    .transpose()?
                    .flatten();
                store_asset(framed.as_deref().unwrap_or(&bytes), &root, &game, kind)
            })
            .await
            .context(t!("metadata.artwork_decoder_stopped"))??;
            return Ok(Some(MetadataResult {
                provider: "libretro".into(),
                artwork: Some((path, thumbnail, url.to_string())),
                ..Default::default()
            }));
        }
        Ok(None)
    }

    /// A picture that the collection lists. The servers in between remember for weeks that
    /// something was missing, also when it has been added since. They have not seen the second
    /// way of writing the address.
    async fn listed(&self, url: &Url) -> Result<Option<Vec<u8>>> {
        let mut again = url.clone();
        again.set_query(Some("listed"));
        for url in [url, &again] {
            self.throttle().await;
            let request = self.client.get(url.clone()).send_told();
            let response = request.await.map_err(safe_http)?;
            if response.status() != reqwest::StatusCode::NOT_FOUND {
                return Ok(Some(self.receive_bytes(response, 20 * 1024 * 1024).await?));
            }
        }
        Ok(None)
    }

    /// The names of all pictures in a folder of the collection.
    async fn names_in(&self, system: &str, folder: &str) -> Result<Arc<Vec<String>>> {
        let key = format!("{system}/{folder}");
        // Others wait here instead of asking for the same list.
        let mut lists = self.console_lists.lock().await;
        if let Some((_, names)) = lists.iter().find(|(known, _)| *known == key) {
            return Ok(names.clone());
        }
        self.throttle().await;
        let request = self.client.get(address(&[system, folder, ""])?).send_told();
        let response = request.await.map_err(safe_http)?;
        // Some consoles have no logos.
        let names = if response.status() == reqwest::StatusCode::NOT_FOUND {
            Vec::new()
        } else {
            let page = self.receive_bytes(response, 16 * 1024 * 1024).await?;
            names_on(&String::from_utf8_lossy(&page))
        };
        let names = Arc::new(names);
        if lists.len() == KEPT_LISTS {
            lists.remove(0);
        }
        lists.push((key, names.clone()));
        Ok(names)
    }

    /// Games of this name that were made for this console.
    pub async fn search_igdb_for(
        &self,
        client_id: &str,
        token: &str,
        title: &str,
        console: Platform,
    ) -> Result<Vec<ProviderMatch>> {
        let numbers: Vec<String> = console.igdb().iter().map(u32::to_string).collect();
        let only = format!(" where platforms = ({});", numbers.join(","));
        self.search_igdb_where(client_id, token, title, &only).await
    }

    /// Games of this name that are not from after the time of this console.
    pub async fn search_sgdb_for(
        &self,
        key: &str,
        title: &str,
        console: Platform,
    ) -> Result<Vec<ProviderMatch>> {
        let mut games = self.sgdb_games(key, title).await?;
        games.retain(|game| is_of_its_time(game.release_date, console));
        Ok(games.into_iter().map(SgGame::into_match).collect())
    }
}

fn is_of_its_time(released: Option<i64>, console: Platform) -> bool {
    released
        .and_then(|at| time::OffsetDateTime::from_unix_timestamp(at).ok())
        .is_none_or(|at| at.year() <= console.last_year())
}

fn address(parts: &[&str]) -> Result<Url> {
    let mut url = Url::parse(COLLECTION)?;
    url.path_segments_mut()
        .map_err(|()| anyhow::anyhow!(t!("metadata.invalid_metadata_url")))?
        .pop_if_empty()
        .extend(parts);
    Ok(url)
}

/// The pictures that a list of files links to, without their ending.
fn names_on(page: &str) -> Vec<String> {
    (page.split("<a href=\"").skip(1))
        .filter_map(|rest| {
            let (link, _) = rest.split_once('"')?;
            let name = decoded(link.strip_suffix(".png")?)?;
            (!name.contains('/')).then_some(name)
        })
        .collect()
}

/// Undoes the writing of characters as "%20".
fn decoded(link: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(link.len());
    let mut rest = link.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        if first == b'%' {
            let (code, after) = after.split_at_checked(2)?;
            bytes.push(u8::from_str_radix(std::str::from_utf8(code).ok()?, 16).ok()?);
            rest = after;
        } else {
            bytes.push(first);
            rest = after;
        }
    }
    String::from_utf8(bytes).ok()
}

/// The words of a title in the order of the title, so that small differences in writing do not
/// matter but another number does.
pub(crate) fn words(title: &str) -> Vec<String> {
    (plain_words(title).split_whitespace())
        .filter(|word| *word != "and")
        .map(|word| match word {
            "ii" => "2".into(),
            "iii" => "3".into(),
            "iv" => "4".into(),
            "v" => "5".into(),
            "vi" => "6".into(),
            "vii" => "7".into(),
            "viii" => "8".into(),
            "ix" => "9".into(),
            other => other.to_owned(),
        })
        .collect()
}

/// What stands in brackets behind a name: the region, the languages and the version.
fn marks(name: &str) -> Vec<String> {
    (name.split(['(', '[']).skip(1))
        .filter_map(|rest| Some(rest.split_once([')', ']'])?.0))
        .flat_map(|marks| marks.split(','))
        .map(|mark| mark.trim().to_lowercase())
        .collect()
}

/// The picture of the same file, else the best one of a game with the same title.
fn fitting<'a>(names: &'a [String], file: &str, title: &str) -> Option<&'a str> {
    let plain = file.replace(NOT_IN_NAMES, "_").to_lowercase();
    if let Some(same) = names.iter().find(|name| name.to_lowercase() == plain) {
        return Some(same);
    }
    // The file says more than the title, which the person may have changed.
    let of_file = words(&title_of(file));
    let of_title = words(&title_of(title));
    let own = marks(file);
    for wanted in [of_file, of_title] {
        if wanted.is_empty() {
            continue;
        }
        let best = (names.iter())
            .filter(|name| words(&title_of(name)) == wanted)
            .max_by_key(|name| {
                let marks = marks(name);
                let shared = marks.iter().filter(|mark| own.contains(mark)).count();
                let unusual = marks.iter().any(|mark| {
                    !own.contains(mark)
                        && (mark.starts_with("t-")
                            || UNUSUAL.iter().any(|word| mark.starts_with(word)))
                });
                let region = ["japan", "europe", "world", "usa"]
                    .iter()
                    .rposition(|region| marks.iter().any(|mark| mark.starts_with(region)));
                // A short name has the fewest additions, and the first disc comes first.
                let name: &'a str = name;
                (!unusual, shared, region, Reverse((name.len(), name)))
            });
        if let Some(best) = best {
            return Some(best);
        }
    }
    None
}

/// Covers are upright, but many boxes are wide or square. Those are shown whole, on a dimmed
/// and blurred copy of themselves.
fn framed(bytes: &[u8]) -> Result<Option<Vec<u8>>> {
    use image::imageops::{FilterType, blur, overlay};
    const SIZE: (u32, u32) = (600, 900);
    let picture = decode(bytes)?;
    if picture.width() * 10 <= picture.height() * 8 {
        return Ok(None);
    }
    let small = picture.resize_to_fill(40, 60, FilterType::Triangle);
    let mut ground = image::DynamicImage::from(blur(&small.to_rgba8(), 4.0))
        .resize_exact(SIZE.0, SIZE.1, FilterType::Triangle)
        .to_rgba8();
    for pixel in ground.pixels_mut() {
        for part in &mut pixel.0[..3] {
            *part /= 2;
        }
        pixel.0[3] = 255;
    }
    let box_art = picture.resize(SIZE.0 - 32, SIZE.1 - 32, FilterType::Lanczos3);
    let left = i64::from((SIZE.0 - box_art.width()) / 2);
    let top = i64::from((SIZE.1 - box_art.height()) / 2);
    overlay(&mut ground, &box_art.to_rgba8(), left, top);
    let mut bytes = Cursor::new(Vec::new());
    image::DynamicImage::from(ground)
        .to_rgb8()
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut bytes, 90,
        ))?;
    Ok(Some(bytes.into_inner()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_read_from_the_list() {
        let page = "<a href=\"../\">../</a>\n<a href=\"%2799%20Caf%C3%A9%20%28Japan%29.png\">'99..&gt;</a> 1\n\
                    <a href=\"notes.txt\">notes</a><a href=\"a%2Fb.png\">x</a><a href=\"bad%zz.png\">x</a>";
        assert_eq!(names_on(page), ["'99 Café (Japan)"]);
    }

    #[test]
    fn the_picture_of_the_same_game_is_taken() {
        let names = [
            "Example _ Friends (USA)",
            "Example _ Friends (Europe) (En,Fr)",
            "Example _ Friends (Europe) (Beta)",
            "Example _ Friends II (USA)",
            "Legend of Something, The - The Lost Cap (Japan)",
            "Legend of Something, The - The Lost Cap (Japan) [T-En by Somebody]",
            "Third Game (USA) (Disc 1)",
            "Third Game (USA) (Disc 2)",
        ]
        .map(str::to_owned);
        let fit = |file: &str, title: &str| fitting(&names, file, title);
        // The very same name first, then the same region, then the usual version.
        assert_eq!(fit("Example & Friends (USA)", ""), Some(names[0].as_str()));
        let europe = fit("Example & Friends (Europe) (Rev 1)", "");
        assert_eq!(europe, Some(names[1].as_str()));
        assert_eq!(fit("example and friends", ""), Some(names[0].as_str()));
        // Another number is another game.
        assert_eq!(fit("Example & Friends 2", ""), Some(names[3].as_str()));
        assert_eq!(fit("Example & Friends 3 (USA)", ""), None);
        let cap = fit("lost", "The Legend of Something: The Lost Cap");
        assert_eq!(cap, Some(names[4].as_str()));
        assert_eq!(fit("Third Game (USA)", ""), Some(names[6].as_str()));
        assert_eq!(fit("", ""), None);
    }

    #[test]
    fn new_versions_for_other_systems_are_left_out() {
        let year = |year: i64| Some((year - 1970) * 31_557_600 + 1_000_000);
        assert!(is_of_its_time(year(1998), Platform::PlayStation));
        assert!(!is_of_its_time(year(2019), Platform::PlayStation));
        assert!(is_of_its_time(None, Platform::PlayStation));
    }

    #[test]
    fn wide_boxes_are_shown_whole() -> Result<()> {
        let picture = |width, height| -> Result<Vec<u8>> {
            let mut bytes = Cursor::new(Vec::new());
            image::RgbaImage::from_pixel(width, height, image::Rgba([200, 40, 40, 255]))
                .write_to(&mut bytes, image::ImageFormat::Png)?;
            Ok(bytes.into_inner())
        };
        assert!(framed(&picture(200, 290)?)?.is_none());
        let framed = framed(&picture(290, 200)?)?.context("stays as it is")?;
        let framed = decode(&framed)?.to_rgb8();
        assert_eq!(framed.dimensions(), (600, 900));
        // The box itself in the middle, and a darker ground above it.
        assert!(framed.get_pixel(300, 450).0[0] > 180);
        assert!(framed.get_pixel(300, 60).0[0] < 120);
        Ok(())
    }

    #[tokio::test]
    #[ignore = "asks the collection of pictures on the internet"]
    async fn live_pictures_are_of_the_right_console() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let providers = Providers::new()?;
        let game = Uuid::new_v4().to_string();
        for (console, file, title, kind, there) in [
            (
                Platform::Snes,
                "Super Metroid (Europe) (En,Fr,De)",
                "",
                ArtworkKind::Grid,
                true,
            ),
            (
                Platform::PlayStation,
                "Resident Evil 2",
                "",
                ArtworkKind::Grid,
                true,
            ),
            (
                Platform::GameBoyAdvance,
                "metroid fusion",
                "",
                ArtworkKind::Logo,
                true,
            ),
            (
                Platform::Arcade,
                "sf2",
                "Street Fighter II: The World Warrior",
                ArtworkKind::Grid,
                true,
            ),
            (
                Platform::Nes,
                "No Such Game (USA)",
                "",
                ArtworkKind::Grid,
                false,
            ),
        ] {
            let found = providers
                .console_artwork(console, file, title, kind, dir.path(), &game)
                .await?;
            println!(
                "{file}: {:?}",
                found.as_ref().and_then(|f| f.artwork.as_ref())
            );
            assert_eq!(found.is_some(), there, "{file}");
            if let Ok(folder) = std::env::var("BOHCA_LOOK_AT")
                && let Some((picture, _, _)) = found.and_then(|found| found.artwork)
            {
                std::fs::copy(picture, Path::new(&folder).join(format!("{file}.img")))?;
            }
        }
        Ok(())
    }

    #[test]
    fn addresses_keep_names_in_one_piece() -> Result<()> {
        let url = address(&["Sony - PlayStation", "Named_Boxarts", "What #1 (USA).png"])?;
        assert_eq!(
            url.as_str(),
            "https://thumbnails.libretro.com/Sony%20-%20PlayStation/Named_Boxarts/What%20%231%20(USA).png"
        );
        assert!(address(&["a", "b", ""])?.as_str().ends_with("/a/b/"));
        Ok(())
    }
}
