//! What itch.io offers for a game, where its files lie now, and how they become a game.
//!
//! The key of the account goes to itch.io's own API only. It is not handed to butler: that would
//! write it to the disk in plain text.
use crate::{
    game_files::{self, Change, Pace, Receipt},
    itch::{ButlerVerdict, resolve_itch_executable},
    zipped,
};
use anyhow::{Context, Result, bail, ensure};
use bohca_core::{
    AccountFailure, Source,
    downloads::{Edition, Offer, Part, Placed, Version, Why, folder_name},
    now, t,
};
use bohca_metadata::Told as _;
use bohca_platform_windows::{butler::Butler, game_setup};
use reqwest::{Client, Response, StatusCode, header, redirect::Policy};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

pub const API: &str = "https://api.itch.io";
/// The name of the file with the checksums of a build.
pub const SIGNATURE: &str = "signature.pws";
const LARGEST_ANSWER: usize = 8 * 1024 * 1024;
const MOST_PAGES: u32 = 200;
/// What butler can unpack. The longer ones come first.
const ARCHIVES: [&str; 9] = [
    "tar.gz", "tar.bz2", "tar.xz", "tgz", "tbz2", "txz", "tar", "zip", "7z",
];

/// One account at itch.io.
pub struct Api {
    client: Client,
    base: String,
    key: String,
}

impl Api {
    pub fn new(base: &str, key: &str) -> Result<Self> {
        let key = key.trim();
        let plain = |c: char| !c.is_control() && !c.is_whitespace();
        ensure!(
            (1..=512).contains(&key.len()) && key.chars().all(plain),
            AccountFailure::Expired
        );
        Ok(Self {
            client: Client::builder()
                // The key must not follow to another server.
                .redirect(Policy::none())
                .https_only(base.starts_with("https://"))
                .timeout(Duration::from_secs(20))
                .user_agent(concat!("BOHCA-Launcher/", env!("CARGO_PKG_VERSION")))
                .build()?,
            base: base.trim_end_matches('/').to_owned(),
            key: key.to_owned(),
        })
    }

    async fn ask(&self, path: &str) -> Result<Response> {
        let response = self
            .client
            .get(format!("{}{path}", self.base))
            .header(header::AUTHORIZATION, format!("Bearer {}", self.key))
            .send_told()
            .await
            .map_err(|_| AccountFailure::Unavailable)?;
        match response.status() {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => bail!(AccountFailure::Expired),
            StatusCode::BAD_REQUEST | StatusCode::NOT_FOUND | StatusCode::GONE => {
                bail!(t!("itch.no_longer_there"))
            }
            status if status.is_success() || status.is_redirection() => Ok(response),
            _ => bail!(AccountFailure::Unavailable),
        }
    }

    async fn json(&self, path: &str) -> Result<Value> {
        let mut response = self.ask(path).await?;
        let mut bytes = Vec::new();
        while let Some(chunk) = (response.chunk().await).map_err(|_| AccountFailure::Unavailable)? {
            ensure!(
                bytes.len() + chunk.len() <= LARGEST_ANSWER,
                AccountFailure::InvalidData
            );
            bytes.extend_from_slice(&chunk);
        }
        let value: Value =
            serde_json::from_slice(&bytes).map_err(|_| AccountFailure::InvalidData)?;
        if let Some(problems) = value.get("errors").and_then(Value::as_array)
            && !problems.is_empty()
        {
            let refused = problems.iter().filter_map(Value::as_str).any(|problem| {
                let problem = problem.to_lowercase();
                ["key", "token", "auth", "scope"]
                    .iter()
                    .any(|word| problem.contains(word))
            });
            bail!(if refused {
                AccountFailure::Expired
            } else {
                AccountFailure::Unavailable
            });
        }
        Ok(value)
    }

    /// What was paid for is only shown together with the number of its purchase.
    async fn purchase(&self, game: u64) -> Result<Option<u64>> {
        for page in 1..=MOST_PAGES {
            let value = self
                .json(&format!("/profile/owned-keys?page={page}&per_page=50"))
                .await?;
            let owned = list(&value, "owned_keys");
            if owned.is_empty() {
                break;
            }
            let of_game = |key: &&Value| {
                let id = key.get("game_id").and_then(Value::as_u64);
                id.or_else(|| key.pointer("/game/id")?.as_u64()) == Some(game)
            };
            if let Some(key) = owned.iter().find(of_game) {
                return Ok(key.get("id").and_then(Value::as_u64));
            }
        }
        Ok(None)
    }

    pub async fn offer(&self, source_id: &str) -> Result<Offer> {
        let game: u64 = source_id.parse().context(t!("itch.no_longer_there"))?;
        let purchase = self.purchase(game).await?;
        let path = with_purchase(format!("/games/{game}/uploads"), purchase);
        read_offer(&self.json(&path).await?, purchase)
    }

    /// Asks for the temporary address of a file. It needs no key, and is never shown or stored.
    pub async fn address(&self, page: &str) -> Result<String> {
        ensure!(is_page(page), t!("fetch.unexpected_file"));
        let response = self.ask(page).await?;
        let address = (response.headers().get(header::LOCATION))
            .and_then(|value| value.to_str().ok())
            .context(AccountFailure::InvalidData)?;
        let scheme = if self.base.starts_with("https://") {
            "https://"
        } else {
            "http://"
        };
        ensure!(address.starts_with(scheme), AccountFailure::InvalidData);
        Ok(address.to_owned())
    }
}

/// itch.io writes empty lists as `{}`.
fn list<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    (value.get(name).and_then(Value::as_array)).map_or(&[], Vec::as_slice)
}

fn with_purchase(path: String, purchase: Option<u64>) -> String {
    match purchase {
        Some(id) => format!("{path}?download_key_id={id}"),
        None => path,
    }
}

fn is_page(page: &str) -> bool {
    (page.starts_with("/uploads/") || page.starts_with("/builds/"))
        && page.len() < 200
        && page
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/_-=?".contains(c))
}

/// A name that Windows accepts, with the ending of the uploaded file. `None` for what cannot be
/// installed.
fn file_name(uploaded: &str) -> Option<String> {
    let lower = uploaded.to_lowercase();
    let end = (ARCHIVES.iter().chain(&["rar", "exe"]))
        .find(|end| lower.strip_suffix(**end).is_some_and(|s| s.ends_with('.')))?;
    // Lowercase letters of some languages take more bytes than their capitals.
    let stem: String = {
        let count = uploaded.chars().count().checked_sub(end.len() + 1)?;
        uploaded.chars().take(count).collect()
    };
    Some(format!("{}.{end}", folder_name(&stem)))
}

fn is_for_windows(upload: &Value, name: &str) -> bool {
    let traits = list(upload, "traits");
    let has = |name: &str| traits.iter().any(|t| t.as_str() == Some(name));
    let platforms = upload.get("platforms").and_then(Value::as_object);
    let named = |name: &str| {
        platforms.is_some_and(|p| {
            p.get(name)
                .is_some_and(|v| !v.is_null() && v.as_bool() != Some(false))
        })
    };
    if has("p_windows") || named("windows") {
        return true;
    }
    let other = ["p_osx", "p_linux", "p_android"].iter().any(|t| has(t))
        || ["osx", "linux"].iter().any(|p| named(p));
    !other && name.ends_with(".exe")
}

fn read_offer(value: &Value, purchase: Option<u64>) -> Result<Offer> {
    let mut found = Vec::new();
    for upload in list(value, "uploads") {
        let text = |name: &str| {
            (upload.get(name).and_then(Value::as_str))
                .map(str::trim)
                .filter(|text| !text.is_empty() && !text.chars().any(char::is_control))
        };
        let marked = |name: &str| {
            upload.get(name).and_then(Value::as_bool) == Some(true)
                || (list(upload, "traits").iter()).any(|t| t.as_str() == Some(name))
        };
        let (Some(id), Some(uploaded)) =
            (upload.get("id").and_then(Value::as_u64), text("filename"))
        else {
            continue;
        };
        let Some(name) = file_name(uploaded) else {
            continue;
        };
        let elsewhere = text("storage") == Some("external");
        let is_game = text("type").is_none_or(|kind| kind == "default");
        if elsewhere || !is_game || marked("preorder") || !is_for_windows(upload, &name) {
            continue;
        }
        let build = (upload.get("build_id").and_then(Value::as_u64))
            .or_else(|| upload.pointer("/build/id")?.as_u64());
        let mut label = text("display_name").unwrap_or(uploaded).to_owned();
        let version = (upload.pointer("/build/user_version"))
            .and_then(Value::as_str)
            .filter(|v| (1..=40).contains(&v.len()) && !v.chars().any(char::is_control));
        if let Some(version) = version {
            label += &format!(" · {version}");
        }
        let demo = marked("demo");
        if demo {
            label += &format!(" ({})", t!("itch.demo"));
        }
        let mut parts = vec![Part {
            label: label.clone(),
            page: with_purchase(
                match build {
                    Some(build) => format!("/builds/{build}/download/archive/default"),
                    None => format!("/uploads/{id}/download"),
                },
                purchase,
            ),
            about: upload.get("size").and_then(Value::as_u64).unwrap_or(0),
            name: Some(name),
            md5: (build.is_none())
                .then(|| text("md5_hash").map(str::to_owned))
                .flatten(),
        }];
        if let Some(build) = build {
            parts.push(Part {
                label: SIGNATURE.into(),
                page: with_purchase(
                    format!("/builds/{build}/download/signature/default"),
                    purchase,
                ),
                name: Some(SIGNATURE.into()),
                ..Part::default()
            });
        }
        let lower = format!("{label} {uploaded}").to_lowercase();
        let old = ["32bit", "32-bit", "32 bit", "win32", "x86"];
        let is_old = !lower.contains("x86_64") && old.iter().any(|word| lower.contains(word));
        found.push((
            (demo, is_old),
            Edition {
                language: label,
                version: Version {
                    edition: id.to_string(),
                    // Another file under the same number has another sum, or at least size.
                    mark: match (build, &parts[0].md5) {
                        (Some(build), _) => format!("build {build}"),
                        (None, Some(sum)) => sum.clone(),
                        (None, None) => format!("{} bytes", parts[0].about),
                    },
                    name: version.map(str::to_owned),
                },
                parts,
                add_ons: Vec::new(),
            },
        ));
    }
    // Otherwise in the order its makers chose.
    found.sort_by_key(|(rank, _)| *rank);
    ensure!(
        !found.is_empty(),
        t!("files.no_windows_version", store = Source::Itch.name())
    );
    Ok(Offer {
        editions: found.into_iter().map(|(_, edition)| edition).collect(),
    })
}

/// Whether something lies where the game shall go.
pub fn is_taken(target: &Path) -> bool {
    std::fs::read_dir(target).map_or(target.exists(), |mut inside| inside.next().is_some())
}

/// A game that was fetched and shall be installed.
pub struct Setup {
    pub source_id: String,
    pub title: String,
    /// Where the files lie, and their names.
    pub folder: PathBuf,
    pub files: Vec<String>,
    pub target: PathBuf,
    pub quiet: bool,
    /// What was fetched.
    pub page: String,
    pub why: Why,
    pub version: Version,
    /// Add-ons that the person did not want.
    pub left_out: Vec<String>,
    /// Where BOHCA writes down what belongs to the game.
    pub receipt: PathBuf,
    /// Where it writes down that one version is being replaced by another.
    pub journal: PathBuf,
}

/// Whether a game may go into a folder: into an empty one, where it is already, or where it left
/// its saves behind.
pub fn is_free_for(target: &Path, why: Why, receipt: &Path) -> bool {
    why != Why::Install
        || !is_taken(target)
        || Receipt::load(receipt)
            .is_some_and(|r| r.is_left_behind() && game_files::is_same_place(&r.folder, target))
}

impl Setup {
    /// Unpacks beside the downloaded file, checks, and moves the finished game to its place.
    /// So an interruption never leaves half a game behind.
    pub fn run(&self, butler: &Butler, leave: &Arc<AtomicBool>) -> Result<Placed> {
        ensure!(
            is_free_for(&self.target, self.why, &self.receipt),
            t!("itch.folder_is_taken", folder = self.target.display())
        );
        let file = (self.files.iter())
            .find(|name| *name != SIGNATURE)
            .map(|name| self.folder.join(name))
            .context(t!("fetch.unexpected_file"))?;
        let is_program = file
            .extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("exe"));
        let maker = if is_program {
            game_setup::maker(&file)?
        } else {
            None
        };
        let look = |folder: &Path| {
            let verdict = butler.programs(folder, leave).ok().and_then(|found| {
                let mut verdict: ButlerVerdict = serde_json::from_value(found).ok()?;
                verdict.candidates.sort_by_key(|c| is_helper(&c.path));
                Some(verdict)
            });
            resolve_itch_executable(folder, verdict.as_ref())
                .context(t!("itch.no_program_found", folder = self.target.display()))
        };
        let (program, arguments) = if let Some(maker) = maker {
            game_setup::install(&file, &self.target, maker, self.quiet, leave)?;
            look(&self.target)?
        } else {
            let unpacked = self.folder.join("unpacked");
            if unpacked.exists() {
                std::fs::remove_dir_all(&unpacked).context(t!("itch.unpack"))?;
            }
            std::fs::create_dir_all(&unpacked).context(t!("itch.unpack"))?;
            if is_program {
                let name = file.file_name().context(t!("fetch.unexpected_file"))?;
                std::fs::copy(&file, unpacked.join(name)).context(t!("itch.unpack"))?;
            } else {
                self.unpack(butler, &file, &unpacked, leave)?;
            }
            let mut found = look(&unpacked);
            if self.why != Why::Install {
                // Without a program, the version that is there stays.
                found = Ok(found?);
            }
            self.settle(&unpacked, leave)?;
            let (program, arguments) = found?;
            let program = (program.strip_prefix(&unpacked))
                .map(|program| self.target.join(program))
                .unwrap_or(program.clone());
            (program, arguments)
        };
        Ok(Placed {
            source: Source::Itch,
            source_id: self.source_id.clone(),
            title: self.title.clone(),
            folder: self.target.clone(),
            program,
            arguments,
            page: self.page.clone(),
            placed_at: now(),
            version: self.version.clone(),
            newer: None,
            looked_at: now(),
            left_out: Vec::new(),
        })
    }

    /// Puts the unpacked game in its place, together with the saves of an earlier version.
    fn settle(&self, unpacked: &Path, leave: &Arc<AtomicBool>) -> Result<()> {
        let pace = Pace {
            cancel: leave.clone(),
            ..Pace::default()
        };
        let mut comes = Receipt::of(unpacked, &pace)?;
        comes.folder.clone_from(&self.target);
        if is_taken(&self.target) {
            let came = Receipt::load(&self.receipt);
            game_files::carry_over(
                &self.target,
                came.as_ref(),
                unpacked,
                &comes,
                self.why,
                &pace,
            )?;
            Change::replace(&self.journal, &self.target, unpacked)?;
        } else {
            move_to(unpacked, &self.target)?;
        }
        comes.save(&self.receipt)
    }

    /// Damaged files are deleted, so that the next try fetches them again.
    fn unpack(
        &self,
        butler: &Butler,
        file: &Path,
        folder: &Path,
        leave: &AtomicBool,
    ) -> Result<()> {
        let left = || leave.load(Ordering::Relaxed);
        if let Err(error) = butler.unpack(file, folder, leave) {
            if left() {
                return Err(error);
            }
            // A full disk or a virus scanner may be the reason just as well.
            bail!(t!("itch.unpack_again", problem = format!("{error:#}")));
        }
        let signed = self.files.iter().any(|name| name == SIGNATURE);
        let signature = self.folder.join(SIGNATURE);
        let is_zip = (file.extension()).is_some_and(|end| end.eq_ignore_ascii_case("zip"));
        let right = if signed {
            match butler.check(&signature, folder, file, leave) {
                Err(error) if left() => return Err(error),
                Err(error) => {
                    tracing::warn!(error = %error, "A game differs from its signature");
                    false
                }
                Ok(()) => true,
            }
        } else {
            !is_zip || zipped::fits(file, folder, leave)?
        };
        if !right {
            for file in [file, &signature] {
                if file.exists() {
                    std::fs::remove_file(file).context(t!("itch.unpack"))?;
                }
            }
            bail!(t!("itch.damaged"));
        }
        Ok(())
    }
}

/// Programs that come along with a game without being it.
fn is_helper(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let name = name.to_lowercase();
    [
        "unins",
        "crashhandler",
        "crashreport",
        "redist",
        "dxsetup",
        "dotnet",
        "notification_helper",
    ]
    .iter()
    .any(|word| name.contains(word))
}

fn move_to(from: &Path, to: &Path) -> Result<()> {
    if to.is_dir() {
        // Empty, as was checked before; it fails otherwise.
        std::fs::remove_dir(to).context(t!("itch.unpack"))?;
    }
    game_files::rename(from, to).context(t!("itch.unpack"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_games_for_windows_are_offered_and_demos_come_last() -> Result<()> {
        let offer = read_offer(
            &json!({"uploads":[
                {"id":1,"filename":"demo.zip","storage":"hosted","type":"default","traits":["p_windows","demo"],"size":5},
                {"id":2,"filename":"game-win32.zip","storage":"hosted","type":"default","traits":["p_windows"],"size":6},
                {"id":3,"filename":"game.zip","display_name":"Game for Windows","storage":"build","type":"default",
                 "traits":["p_windows"],"size":7,"build_id":70,"build":{"id":70,"user_version":"1.2"},"md5_hash":"no"},
                {"id":4,"filename":"game.dmg","storage":"hosted","type":"default","traits":["p_osx"]},
                {"id":5,"filename":"game-mac.zip","storage":"hosted","type":"default","traits":["p_osx"]},
                {"id":6,"filename":"songs.zip","storage":"hosted","type":"soundtrack","traits":["p_windows"]},
                {"id":7,"filename":"far.zip","storage":"external","type":"default","traits":["p_windows"]},
                {"id":8,"filename":"plain.exe","storage":"hosted","type":"default","traits":{},"size":8,"md5_hash":"ab"}
            ]}),
            Some(9),
        )?;
        let labels: Vec<_> = offer.editions.iter().map(|e| e.language.as_str()).collect();
        assert_eq!(
            labels[..3],
            ["Game for Windows · 1.2", "plain.exe", "game-win32.zip"]
        );
        assert!(labels[3].starts_with("demo.zip ("));
        let build = &offer.editions[0].parts;
        assert_eq!(
            build[0].page,
            "/builds/70/download/archive/default?download_key_id=9"
        );
        assert_eq!(build[1].name.as_deref(), Some(SIGNATURE));
        assert_eq!(build[0].md5, None);
        let file = &offer.editions[1].parts;
        assert_eq!((file.len(), file[0].md5.as_deref()), (1, Some("ab")));
        assert_eq!(file[0].page, "/uploads/8/download?download_key_id=9");
        assert!(
            offer
                .editions
                .iter()
                .flat_map(|e| &e.parts)
                .all(|p| is_page(&p.page))
        );
        Ok(())
    }

    #[test]
    fn nothing_for_windows_is_said_plainly() {
        assert!(read_offer(&json!({"uploads":{}}), None).is_err());
        assert!(read_offer(&json!({}), None).is_err());
    }

    #[test]
    fn uploaded_names_cannot_lead_elsewhere() {
        for (uploaded, name) in [
            ("My Game (v1).zip", Some("My Game (v1).zip")),
            ("..\\..\\evil.EXE", Some("evil.exe")),
            ("C:/Windows/x.tar.gz", Some("C - Windows x.tar.gz")),
            ("İSTANBUL.ZIP", Some("İSTANBUL.zip")),
            (".zip", Some("Game.zip")),
            ("game.rar", Some("game.rar")),
            ("game.dmg", None),
            ("zip", None),
        ] {
            assert_eq!(file_name(uploaded).as_deref(), name, "{uploaded}");
        }
        assert!(!is_page("/uploads/1/../../profile"));
        assert!(!is_page("/profile"));
    }

    #[test]
    fn helpers_are_not_taken_for_the_game() {
        assert!(is_helper("bin/UnityCrashHandler64.exe") && is_helper("redist\\vcredist.exe"));
        assert!(!is_helper("redist/game.exe"));
    }

    #[test]
    fn a_folder_with_something_in_it_is_taken() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let target = folder.path().join("Game");
        assert!(!is_taken(&target));
        std::fs::create_dir(&target)?;
        assert!(!is_taken(&target));
        std::fs::write(target.join("save.dat"), "x")?;
        assert!(is_taken(&target));
        Ok(())
    }
}
