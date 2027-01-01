//! Looks for a newer BOHCA on the project's release page and fetches its installer.
//!
//! The request names nothing but the file it wants: no account, library or version. What comes
//! back counts only with a signature from the key whose public half is part of this program.
use crate::Told as _;
use crate::{bounded_response, safe_http};
use anyhow::{Context, Result, bail, ensure};
use aws_lc_rs::{
    digest,
    signature::{ED25519, UnparsedPublicKey},
};
use bohca_core::t;
use reqwest::{Client, StatusCode, redirect::Policy};
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

const RELEASES: &str = "https://github.com/f0rknturkoglu/BOHCALauncher/releases";
/// The public half of the signing key, in hex. `examples/sign_update.rs` makes the pair.
pub const PUBLIC_KEY: &str = include_str!("update-key.pub");
const MAX_MANIFEST_BYTES: usize = 16 * 1024;
const MAX_INSTALLER_BYTES: u64 = 200 * 1024 * 1024;

/// What a release says about itself, in `update.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Update {
    pub version: String,
    /// The installer's size in bytes and its SHA-256 in hex.
    pub size: u64,
    pub sha256: String,
}

impl Update {
    pub fn page(&self) -> String {
        format!("{RELEASES}/tag/v{}", self.version)
    }

    fn installer(&self) -> String {
        format!("BOHCA-{}-windows-x64-setup.exe", self.version)
    }
}

/// Orders `1.2.3` and `1.2.3-alpha.4`; an alpha comes before its release. Anything else is
/// refused, which also keeps the version safe to use in an address or a file name.
fn version_order(version: &str) -> Option<(u64, u64, u64, bool, u64)> {
    let number = |text: &str| {
        let plain = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        plain.then(|| text.parse::<u64>().ok()).flatten()
    };
    let (numbers, alpha) = match version.split_once("-alpha") {
        None => (version, None),
        Some((numbers, "")) => (numbers, Some(0)),
        Some((numbers, rest)) => (numbers, Some(number(rest.strip_prefix('.')?)?)),
    };
    let mut parts = numbers.split('.').map(number);
    let order = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some((
        order.0,
        order.1,
        order.2,
        alpha.is_none(),
        alpha.unwrap_or(0),
    ))
}

pub fn from_hex(text: &str) -> Result<Vec<u8>> {
    let text = text.trim().as_bytes();
    ensure!(
        text.len().is_multiple_of(2),
        t!("metadata.incomplete_hex_text")
    );
    text.chunks(2)
        .map(|pair| {
            let digits = std::str::from_utf8(pair)?;
            ensure!(
                pair.iter().all(u8::is_ascii_hexdigit),
                t!("metadata.unexpected_character_in_hex_text")
            );
            Ok(u8::from_str_radix(digits, 16)?)
        })
        .collect()
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Reads a manifest, but only if `signature` (hex) was made for exactly these bytes.
pub fn verified(manifest: &[u8], signature: &str, public_key: &str) -> Result<Update> {
    let key = from_hex(public_key).context(t!("metadata.read_the_update_key"))?;
    let signature = from_hex(signature).context(t!("metadata.read_the_updates_signature"))?;
    if UnparsedPublicKey::new(&ED25519, key)
        .verify(manifest, &signature)
        .is_err()
    {
        bail!(t!("metadata.the_update_information_is_not_signed"));
    }
    let update: Update =
        serde_json::from_slice(manifest).context(t!("metadata.read_the_update_information"))?;
    ensure!(
        version_order(&update.version).is_some(),
        t!("metadata.the_update_has_an_unknown_version")
    );
    ensure!(
        (1..=MAX_INSTALLER_BYTES).contains(&update.size) && from_hex(&update.sha256)?.len() == 32,
        t!("metadata.the_update_information_is_incomplete")
    );
    Ok(update)
}

#[derive(Clone)]
pub struct Updates {
    client: Client,
    releases: String,
    public_key: String,
}

impl Updates {
    pub fn new() -> Result<Self> {
        // A development build can be pointed at a test server. A release cannot.
        #[cfg(debug_assertions)]
        if let (Ok(releases), Ok(key)) = (
            std::env::var("BOHCA_TEST_UPDATE_SERVER"),
            std::env::var("BOHCA_TEST_UPDATE_KEY"),
        ) {
            return Self::from_server(releases, key, false);
        }
        Self::from_server(RELEASES.into(), PUBLIC_KEY.into(), true)
    }

    fn from_server(releases: String, public_key: String, https_only: bool) -> Result<Self> {
        // GitHub answers with the address of its file storage.
        let redirects = Policy::custom(|attempt| {
            let trusted = attempt.url().host_str().is_some_and(|host| {
                host == "github.com" || host.ends_with(".githubusercontent.com")
            });
            if trusted && attempt.previous().len() < 5 {
                attempt.follow()
            } else {
                attempt.error(t!("metadata.unexpected_redirect"))
            }
        });
        Ok(Self {
            client: Client::builder()
                .https_only(https_only)
                .redirect(redirects)
                .connect_timeout(Duration::from_secs(10))
                .read_timeout(Duration::from_secs(30))
                .user_agent("BOHCA")
                .build()?,
            releases,
            public_key,
        })
    }

    /// The newest release, if it is newer than `running`.
    pub async fn check(&self, running: &str) -> Result<Option<Update>> {
        let Some(manifest) = self.latest("update.json").await? else {
            return Ok(None);
        };
        let signature = self
            .latest("update.json.sig")
            .await?
            .context(t!("metadata.the_update_information_is_not_signed_2"))?;
        let update = verified(
            &manifest,
            std::str::from_utf8(&signature).context(t!("metadata.read_the_updates_signature"))?,
            &self.public_key,
        )?;
        let newer = version_order(&update.version) > version_order(running);
        Ok(newer.then_some(update))
    }

    /// A small file of the newest release; `None` when there is no such release or file.
    async fn latest(&self, file: &str) -> Result<Option<Vec<u8>>> {
        let response = self
            .client
            .get(format!("{}/latest/download/{file}", self.releases))
            .send_told()
            .await
            .map_err(safe_http)?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        bounded_response(response, MAX_MANIFEST_BYTES)
            .await
            .map(Some)
    }

    /// Fetches the installer into `folder`. It is only kept when size and checksum are right.
    pub async fn download(&self, update: &Update, folder: &Path) -> Result<PathBuf> {
        let name = update.installer();
        let mut response = self
            .client
            .get(format!(
                "{}/download/v{}/{name}",
                self.releases, update.version
            ))
            .send_told()
            .await
            .map_err(safe_http)?;
        ensure!(
            response.status().is_success(),
            t!(
                "metadata.the_download_server_answered_with_http",
                status = response.status().as_u16()
            )
        );
        std::fs::create_dir_all(folder).context(t!("metadata.create_the_folder_for_updates"))?;
        let mut file =
            tempfile::NamedTempFile::new_in(folder).context(t!("metadata.store_the_update"))?;
        let mut checksum = digest::Context::new(&digest::SHA256);
        let mut size = 0u64;
        while let Some(chunk) = response.chunk().await.map_err(safe_http)? {
            size += chunk.len() as u64;
            ensure!(
                size <= update.size,
                t!("metadata.the_downloaded_update_is_too_large")
            );
            checksum.update(&chunk);
            file.write_all(&chunk)
                .context(t!("metadata.store_the_update"))?;
        }
        ensure!(
            size == update.size
                && checksum.finish().as_ref() == from_hex(&update.sha256)?.as_slice(),
            t!("metadata.the_downloaded_update_is_damaged_and")
        );
        file.as_file()
            .sync_all()
            .context(t!("metadata.store_the_update"))?;
        let path = folder.join(name);
        file.persist(&path)
            .context(t!("metadata.store_the_update"))?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};
    use std::{
        io::Read,
        net::TcpListener,
        sync::{Arc, Mutex},
    };

    const INSTALLER: &[u8] = b"not really an installer";

    fn signed(version: &str) -> Result<(String, String, String)> {
        let key = Ed25519KeyPair::generate()?;
        let manifest = serde_json::to_string(&Update {
            version: version.into(),
            size: INSTALLER.len() as u64,
            sha256: to_hex(digest::digest(&digest::SHA256, INSTALLER).as_ref()),
        })?;
        let signature = to_hex(key.sign(manifest.as_bytes()).as_ref());
        Ok((manifest, signature, to_hex(key.public_key().as_ref())))
    }

    type Requests = Arc<Mutex<Vec<String>>>;

    /// Serves fixed files, one connection at a time, and remembers what was asked.
    fn serve(files: Vec<(String, Vec<u8>)>) -> Result<(String, Requests)> {
        let server = TcpListener::bind("127.0.0.1:0")?;
        let address = format!("http://{}", server.local_addr()?);
        let requests = Requests::default();
        let seen = requests.clone();
        std::thread::spawn(move || {
            for stream in server.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut request = [0; 4096];
                let length = stream.read(&mut request).unwrap_or(0);
                let request = String::from_utf8_lossy(&request[..length]).into_owned();
                let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
                if let Ok(mut seen) = seen.lock() {
                    seen.push(request);
                }
                let (status, body) = files
                    .iter()
                    .find(|(name, _)| *name == path)
                    .map_or((404, &[][..]), |(_, body)| (200, body.as_slice()));
                let head = format!(
                    "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&[head.as_bytes(), body].concat());
            }
        });
        Ok((address, requests))
    }

    fn release(version: &str, installer: &[u8]) -> Result<(Updates, Requests)> {
        let (manifest, signature, key) = signed(version)?;
        let (address, requests) = serve(vec![
            ("/latest/download/update.json".into(), manifest.into()),
            ("/latest/download/update.json.sig".into(), signature.into()),
            (
                format!("/download/v{version}/BOHCA-{version}-windows-x64-setup.exe"),
                installer.into(),
            ),
        ])?;
        Ok((Updates::from_server(address, key, false)?, requests))
    }

    #[test]
    fn versions_are_ordered_and_odd_ones_refused() {
        let ascending = [
            "0.6.3-alpha",
            "0.6.3-alpha.2",
            "0.6.3",
            "0.7.0-alpha",
            "0.10.0",
        ];
        for pair in ascending.windows(2) {
            assert!(
                version_order(pair[0]) < version_order(pair[1]),
                "{} < {}",
                pair[0],
                pair[1]
            );
        }
        for odd in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "+1.2.3",
            "1.2.3-alpha.",
            "1.2.3/..",
            "1.2.3-beta",
        ] {
            assert_eq!(version_order(odd), None, "{odd}");
        }
        assert!(version_order(env!("CARGO_PKG_VERSION")).is_some());
    }

    #[test]
    fn the_built_in_key_is_a_key() -> Result<()> {
        assert_eq!(from_hex(PUBLIC_KEY)?.len(), 32);
        Ok(())
    }

    #[test]
    fn only_an_untouched_manifest_from_the_right_key_counts() -> Result<()> {
        let (manifest, signature, key) = signed("9.0.0")?;
        assert_eq!(
            verified(manifest.as_bytes(), &signature, &key)?.version,
            "9.0.0"
        );
        let changed = manifest.replace("9.0.0", "9.0.1");
        assert!(verified(changed.as_bytes(), &signature, &key).is_err());
        let (_, _, other_key) = signed("9.0.0")?;
        assert!(verified(manifest.as_bytes(), &signature, &other_key).is_err());
        assert!(verified(manifest.as_bytes(), "", &key).is_err());
        let (odd, signature, key) = signed("9.0.0/../x")?;
        assert!(verified(odd.as_bytes(), &signature, &key).is_err());
        Ok(())
    }

    #[tokio::test]
    async fn a_newer_release_is_found_and_downloaded_without_telling_anything() -> Result<()> {
        let (updates, requests) = release("9.0.0", INSTALLER)?;
        let update = updates.check("0.6.3").await?.context("No update found")?;
        let folder = tempfile::tempdir()?;
        let path = updates.download(&update, folder.path()).await?;
        assert_eq!(std::fs::read(path)?, INSTALLER);

        let requests = requests
            .lock()
            .map_err(|_| anyhow::anyhow!("Test server stopped"))?;
        assert_eq!(requests.len(), 3);
        for request in requests.iter() {
            let mut headers: Vec<_> = request
                .lines()
                .skip(1)
                .filter_map(|line| Some(line.split_once(':')?.0.to_ascii_lowercase()))
                .collect();
            headers.sort();
            assert_eq!(headers, ["accept", "accept-encoding", "host", "user-agent"]);
            assert!(
                request
                    .to_ascii_lowercase()
                    .contains("user-agent: bohca\r\n")
            );
            assert!(!request.contains("0.6.3") && !request.contains('?'));
        }
        Ok(())
    }

    #[tokio::test]
    async fn the_same_or_an_older_release_is_no_update() -> Result<()> {
        let (updates, _) = release("0.6.3", INSTALLER)?;
        assert_eq!(updates.check("0.6.3").await?, None);
        assert_eq!(updates.check("0.7.0-alpha").await?, None);
        assert!(updates.check("0.6.2").await?.is_some());
        Ok(())
    }

    #[tokio::test]
    async fn no_release_is_fine_but_an_unsigned_one_is_not() -> Result<()> {
        let (manifest, _, key) = signed("9.0.0")?;
        let (address, _) = serve(vec![])?;
        let updates = Updates::from_server(address, key.clone(), false)?;
        assert_eq!(updates.check("0.6.3").await?, None);
        let (address, _) = serve(vec![(
            "/latest/download/update.json".into(),
            manifest.into(),
        )])?;
        let updates = Updates::from_server(address, key, false)?;
        assert!(updates.check("0.6.3").await.is_err());
        Ok(())
    }

    #[tokio::test]
    async fn a_changed_installer_is_not_kept() -> Result<()> {
        for installer in [
            &b"something else entirely"[..],
            b"short",
            b"much longer than what was announced",
        ] {
            let (updates, _) = release("9.0.0", installer)?;
            let update = updates.check("0.6.3").await?.context("No update found")?;
            let folder = tempfile::tempdir()?;
            assert!(updates.download(&update, folder.path()).await.is_err());
            assert_eq!(std::fs::read_dir(folder.path())?.count(), 0);
        }
        Ok(())
    }
}
