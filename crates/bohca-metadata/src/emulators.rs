//! Where emulators come from: only from the servers of their own makers. Nothing about the
//! person or this PC is sent, and nothing is fetched that the person did not ask for.
use crate::Told as _;
use crate::{
    bounded_response,
    fetch::{End, Fetcher, Watch},
    safe_http,
    updates::to_hex,
};
use anyhow::{Context, Result, bail, ensure};
use aws_lc_rs::digest;
use bohca_core::{
    emulation::{Emulator, Version},
    t,
};
use reqwest::{Client, StatusCode, redirect::Policy};
use serde_json::Value;
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const LARGEST_ANSWER: usize = 8 * 1024 * 1024;
const LARGEST_ARCHIVE: u64 = 1024 * 1024 * 1024;

/// A file on the server of its makers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Archive {
    url: String,
    pub name: String,
    /// What the makers say about it. Dolphin and RetroArch say nothing.
    size: Option<u64>,
    sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Newest {
    pub version: Version,
    pub archive: Archive,
}

#[derive(Clone)]
pub struct Makers {
    client: Client,
    fetcher: Fetcher,
    api: String,
    github: String,
    dolphin: String,
    dolphin_files: String,
    libretro: String,
}

impl Makers {
    pub fn new() -> Result<Self> {
        // A development build can be pointed at a test server. A release cannot.
        #[cfg(debug_assertions)]
        if let Ok(address) = std::env::var("BOHCA_TEST_EMULATORS") {
            return Self::at_test(&address);
        }
        Self::at(
            [
                "https://api.github.com",
                "https://github.com",
                "https://dolphin-emu.org",
                "https://dl.dolphin-emu.org",
                "https://buildbot.libretro.com",
            ],
            true,
        )
    }

    #[cfg(debug_assertions)]
    fn at_test(address: &str) -> Result<Self> {
        Self::at([address; 5], false)
    }

    fn at(places: [&str; 5], https_only: bool) -> Result<Self> {
        let [api, github, dolphin, dolphin_files, libretro] = places.map(str::to_owned);
        Ok(Self {
            client: Client::builder()
                .https_only(https_only)
                .redirect(Policy::none())
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(30))
                .user_agent("BOHCA")
                .build()?,
            fetcher: Fetcher::new(https_only)?,
            api,
            github,
            dolphin,
            dolphin_files,
            libretro,
        })
    }

    async fn ask(&self, address: String) -> Result<Vec<u8>> {
        let response = self
            .client
            .get(address)
            .send_told()
            .await
            .map_err(safe_http)?;
        let status = response.status();
        // GitHub answers only so often to those who do not say who they are.
        ensure!(
            !matches!(
                status,
                StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS
            ),
            t!("emulators.asked_too_often")
        );
        ensure!(
            status.is_success(),
            t!("fetch.server_said", status = status.as_u16())
        );
        bounded_response(response, LARGEST_ANSWER).await
    }

    async fn release(&self, project: &str) -> Result<Value> {
        let address = format!("{}/repos/{project}/releases/latest", self.api);
        serde_json::from_slice(&self.ask(address).await?).context(t!("emulators.unknown_answer"))
    }

    /// The newest version that the makers call finished.
    pub async fn newest(&self, emulator: Emulator) -> Result<Newest> {
        let unknown = || t!("emulators.unknown_answer");
        let found = match emulator {
            Emulator::Pcsx2 => {
                self.on_github("PCSX2/pcsx2", |name| {
                    name.starts_with("pcsx2-") && name.ends_with("-windows-x64-Qt.7z")
                })
                .await?
            }
            Emulator::Ppsspp => {
                self.on_github("hrydgard/ppsspp", |name| {
                    name.starts_with("PPSSPP-") && name.ends_with("-Windows-x64.zip")
                })
                .await?
            }
            Emulator::DuckStation => {
                // Its usual build needs a processor of the last ten years or so.
                let wanted = if has_avx2() {
                    "duckstation-windows-x64-release.zip"
                } else {
                    "duckstation-windows-x64-sse2-release.zip"
                };
                (self.on_github("stenzek/duckstation", |name| name == wanted)).await?
            }
            Emulator::Dolphin => {
                let address = format!("{}/update/latest/beta/", self.dolphin);
                let answer: Value =
                    serde_json::from_slice(&self.ask(address).await?).with_context(unknown)?;
                dolphin(&answer, &self.dolphin_files).with_context(unknown)?
            }
            Emulator::RetroArch => {
                let answer = self.release("libretro/RetroArch").await?;
                let version = version_of(&answer).with_context(unknown)?;
                let number = version.name.trim_start_matches('v').to_owned();
                ensure!(
                    number.chars().all(|c| c.is_ascii_digit() || c == '.'),
                    unknown()
                );
                Newest {
                    archive: Archive {
                        url: format!(
                            "{}/stable/{number}/windows/x86_64/RetroArch.7z",
                            self.libretro
                        ),
                        name: "RetroArch.7z".into(),
                        size: None,
                        sha256: None,
                    },
                    version: Version {
                        name: number,
                        ..version
                    },
                }
            }
        };
        ensure!(is_plain(&found.archive.name), unknown());
        Ok(found)
    }

    async fn on_github(&self, project: &str, wanted: impl Fn(&str) -> bool) -> Result<Newest> {
        let answer = self.release(project).await?;
        let files = format!("{}/{project}/releases/download/", self.github);
        github(&answer, &files, wanted).context(t!("emulators.unknown_answer"))
    }

    /// The cores that RetroArch's own server has, with the checksum of each.
    pub async fn cores(&self) -> Result<HashMap<String, u32>> {
        let address = format!(
            "{}/nightly/windows/x86_64/latest/.index-extended",
            self.libretro
        );
        let list = self.ask(address).await?;
        Ok(cores(&String::from_utf8_lossy(&list)))
    }

    pub fn core(&self, core: &str) -> Archive {
        let name = format!("{core}_libretro.dll.zip");
        Archive {
            url: format!("{}/nightly/windows/x86_64/latest/{name}", self.libretro),
            name,
            size: None,
            sha256: None,
        }
    }

    /// Fetches a file and checks it. Nothing if it was stopped.
    pub async fn fetch(
        &self,
        archive: &Archive,
        folder: &Path,
        watch: &dyn Watch,
        size: impl Fn(u64),
    ) -> Result<Option<PathBuf>> {
        let found = (self.fetcher.look_for(&archive.url, &archive.name, None)).await?;
        let found = found.context(t!("emulators.unknown_answer"))?;
        let damaged = || t!("fetch.damaged", name = archive.name);
        ensure!(
            found.size <= LARGEST_ARCHIVE && archive.size.is_none_or(|size| size == found.size),
            damaged()
        );
        size(found.size);
        let file = match self.fetcher.fetch(&found, folder, watch).await? {
            End::Whole(file) => file,
            End::Stopped => return Ok(None),
            End::Expired => bail!(t!("emulators.unknown_answer")),
        };
        if let Some(wanted) = &archive.sha256
            && sha256(&file)? != *wanted
        {
            std::fs::remove_file(&file)?;
            bail!(damaged());
        }
        Ok(Some(file))
    }
}

fn has_avx2() -> bool {
    #[cfg(target_arch = "x86_64")]
    return std::arch::is_x86_feature_detected!("avx2");
    #[cfg(not(target_arch = "x86_64"))]
    false
}

fn sha256(file: &Path) -> Result<String> {
    let mut file = std::fs::File::open(file)?;
    let mut sum = digest::Context::new(&digest::SHA256);
    let mut buffer = vec![0; 1024 * 1024];
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(to_hex(sum.finish().as_ref())),
            count => sum.update(&buffer[..count]),
        }
    }
}

/// A name that is safe as the name of a file.
fn is_plain(name: &str) -> bool {
    (1..=120).contains(&name.len())
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

fn seconds(date: &str) -> Option<i64> {
    Some(OffsetDateTime::parse(date, &Rfc3339).ok()?.unix_timestamp())
}

fn version_of(release: &Value) -> Option<Version> {
    let date = release["published_at"].as_str()?;
    let tag = release["tag_name"].as_str()?;
    let name = match tag {
        // DuckStation calls every one of them the same.
        "latest" => date.get(..10)?,
        tag => tag.trim_start_matches('v'),
    };
    is_plain(name).then_some(())?;
    Some(Version {
        name: name.to_owned(),
        released: seconds(date)?,
    })
}

fn github(release: &Value, files: &str, wanted: impl Fn(&str) -> bool) -> Option<Newest> {
    let asset = (release["assets"].as_array()?.iter())
        .find(|asset| asset["name"].as_str().is_some_and(&wanted))?;
    let url = asset["browser_download_url"].as_str()?;
    // GitHub has counted these for all files since 2025.
    let sum = asset["digest"].as_str()?.strip_prefix("sha256:")?;
    let known = sum.len() == 64 && sum.chars().all(|c| c.is_ascii_hexdigit());
    (known && url.starts_with(files)).then_some(())?;
    Some(Newest {
        version: version_of(release)?,
        archive: Archive {
            url: url.to_owned(),
            name: asset["name"].as_str()?.to_owned(),
            size: Some(asset["size"].as_u64()?),
            sha256: Some(sum.to_ascii_lowercase()),
        },
    })
}

/// Dolphin names its releases by year and month.
fn dolphin(answer: &Value, files: &str) -> Option<Newest> {
    let name = answer["shortrev"].as_str().filter(|name| is_plain(name))?;
    let url = (answer["artifacts"].as_array()?.iter())
        .find(|artifact| artifact["system"] == "Windows x64")?["url"]
        .as_str()
        .filter(|url| url.starts_with(&format!("{files}/")) && url.ends_with(".7z"))?;
    Some(Newest {
        version: Version {
            name: name.to_owned(),
            released: seconds(answer["date"].as_str()?)?,
        },
        archive: Archive {
            url: url.to_owned(),
            name: format!("dolphin-{name}-x64.7z"),
            size: None,
            sha256: None,
        },
    })
}

/// Each line has a date, a checksum and a name.
fn cores(list: &str) -> HashMap<String, u32> {
    list.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace().skip(1);
            let sum = u32::from_str_radix(parts.next()?, 16).ok()?;
            let core = parts.next()?.strip_suffix("_libretro.dll.zip")?;
            Some((core.to_owned(), sum))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{io::Write, net::TcpListener};

    struct Patient;
    impl Watch for Patient {
        fn stop(&self) -> bool {
            false
        }
        fn at(&self, _: u64) {}
    }

    const FILE: &[u8] = b"not really an emulator";

    /// Serves fixed answers, one connection at a time.
    fn serve(answers: impl Fn(&str) -> Vec<(String, Vec<u8>)>) -> Result<Makers> {
        let server = TcpListener::bind("127.0.0.1:0")?;
        let address = format!("http://{}", server.local_addr()?);
        let answers = answers(&address);
        let makers = Makers::at_test(&address)?;
        std::thread::spawn(move || {
            for stream in server.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut request = [0; 4096];
                let length = stream.read(&mut request).unwrap_or(0);
                let request = String::from_utf8_lossy(&request[..length]).into_owned();
                let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
                let found = answers.iter().find(|(name, _)| *name == path);
                let (status, body) = found.map_or((404, &[][..]), |(_, body)| (200, body));
                let head = format!(
                    "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&[head.as_bytes(), body].concat());
            }
        });
        Ok(makers)
    }

    fn release(address: &str, project: &str, tag: &str, file: &str, sum: &str) -> Value {
        json!({
            "tag_name": tag,
            "published_at": "2026-12-26T03:04:07Z",
            "assets": [
                { "name": "source.tar.gz", "browser_download_url": "x", "size": 1 },
                {
                    "name": file,
                    "browser_download_url":
                        format!("{address}/{project}/releases/download/{tag}/{file}"),
                    "size": FILE.len(),
                    "digest": format!("sha256:{sum}"),
                },
            ],
        })
    }

    fn sum() -> String {
        to_hex(digest::digest(&digest::SHA256, FILE).as_ref())
    }

    #[tokio::test]
    async fn an_archive_is_only_kept_when_it_is_what_the_makers_announced() -> Result<()> {
        let file = "PPSSPP-v2.0.2-Windows-x64.zip";
        let path = "/hrydgard/ppsspp/releases/download/v2.0.2/PPSSPP-v2.0.2-Windows-x64.zip";
        for (sum, good) in [(sum(), true), ("0".repeat(64), false)] {
            let makers = serve(|address| {
                let release = release(address, "hrydgard/ppsspp", "v2.0.2", file, &sum);
                vec![
                    (
                        "/repos/hrydgard/ppsspp/releases/latest".into(),
                        release.to_string().into(),
                    ),
                    (path.into(), FILE.into()),
                ]
            })?;
            let newest = makers.newest(Emulator::Ppsspp).await?;
            assert_eq!(newest.version.name, "2.0.2");
            assert_eq!(newest.version.released, 1_798_254_247);
            let folder = tempfile::tempdir()?;
            let fetched = (makers.fetch(&newest.archive, folder.path(), &Patient, |_| ())).await;
            if good {
                assert_eq!(std::fs::read(fetched?.context("stopped")?)?, FILE);
            } else {
                assert!(fetched.is_err());
                assert_eq!(std::fs::read_dir(folder.path())?.count(), 0);
            }
        }
        Ok(())
    }

    #[test]
    fn only_files_from_the_makers_count() {
        let files = "https://github.com/a/b/releases/download/";
        let good = release("https://github.com", "a/b", "latest", "a.zip", &sum());
        let found = github(&good, files, |name| name == "a.zip");
        assert_eq!(
            found.map(|found| found.version.name).as_deref(),
            Some("2026-12-26")
        );
        let elsewhere = release("https://example.com", "a/b", "v1", "a.zip", &sum());
        assert_eq!(github(&elsewhere, files, |name| name == "a.zip"), None);
        let other = release("https://github.com", "a/c", "v1", "a.zip", &sum());
        assert_eq!(github(&other, files, |name| name == "a.zip"), None);
        let unchecked = release("https://github.com", "a/b", "v1", "a.zip", "");
        assert_eq!(github(&unchecked, files, |name| name == "a.zip"), None);
        let odd = release("https://github.com", "a/b", "../v1", "a.zip", &sum());
        assert_eq!(github(&odd, files, |name| name == "a.zip"), None);

        let answer = |url: &str| {
            json!({
                "shortrev": "2612",
                "date": "2026-12-25T02:34:32.715Z",
                "artifacts": [
                    { "system": "Windows arm64", "url": "https://dl.dolphin-emu.org/arm.7z" },
                    { "system": "Windows x64", "url": url },
                ],
            })
        };
        let home = "https://dl.dolphin-emu.org";
        let found = dolphin(&answer("https://dl.dolphin-emu.org/releases/x64.7z"), home);
        assert_eq!(
            found.map(|found| (found.version.name, found.archive.name)),
            Some(("2612".into(), "dolphin-2612-x64.7z".into()))
        );
        for url in [
            "https://dl.dolphin-emu.org.example.com/x64.7z",
            "http://dl.dolphin-emu.org/x64.7z",
            "https://dl.dolphin-emu.org/x64.exe",
        ] {
            assert_eq!(dolphin(&answer(url), home), None, "{url}");
        }
    }

    #[test]
    fn the_list_of_cores_is_read() {
        let list = "2026-12-28 d9b5b20b snes9x_libretro.dll.zip\n\
                    2026-12-28 14e0d7f1 mgba_libretro.dll.zip\nodd line\n\
                    2026-12-28 xyz bad_libretro.dll.zip\n2026-12-28 1 notes.txt\n";
        let found = cores(list);
        assert_eq!(found.len(), 2);
        assert_eq!(found.get("snes9x"), Some(&0xd9b5_b20b));
    }

    /// Only when asked for: this goes to the makers. It fetches no emulator.
    #[tokio::test]
    #[ignore = "asks the makers of the emulators"]
    async fn the_makers_answer() -> Result<()> {
        let makers = Makers::new()?;
        for emulator in Emulator::ALL {
            let newest = makers.newest(emulator).await?;
            println!("{}: {newest:?}", emulator.name());
            let archive = &newest.archive;
            let there = makers.fetcher.look_for(&archive.url, &archive.name, None);
            let there = there.await?.context("not there")?;
            assert!(archive.size.is_none_or(|size| size == there.size));
            let checked = !matches!(emulator, Emulator::Dolphin | Emulator::RetroArch);
            assert_eq!(archive.sha256.is_some(), checked);
        }
        let cores = makers.cores().await?;
        for platform in bohca_core::emulation::Platform::ALL {
            let core = platform.cores().first().context("no core")?;
            assert!(cores.contains_key(*core), "{core}");
        }
        Ok(())
    }
}
