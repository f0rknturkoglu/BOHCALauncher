//! butler, itch.io's own tool (MIT licence). BOHCA fetches one known version of it from itch.io
//! when the first itch.io game is installed, and lets it unpack and check games.
//!
//! It works on files that are already here: it gets neither the network nor the account's key.
use anyhow::{Context, Result, bail, ensure};
use bohca_core::t;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

/// Where itch.io hands it out.
pub const SHOP: &str = "https://broth.itch.zone";
pub const PAGE: &str = "/butler/windows-amd64/15.32.0/archive/default";
const VERSION: &str = "15.32.0";
const ARCHIVE: &str = "5902c488b86bb3518ca00bf4e706d7687f229e3f0f28653cd943348ea9ec8878";
/// All three were signed by itch corp. when these sums were taken.
const FILES: [(&str, &str); 3] = [
    (
        "butler.exe",
        "c3358decbf3ac585833ce12b464c084d7049d51928fb57087a22a6fd2911bc98",
    ),
    (
        "7z.dll",
        "285725fd4998b59d4591121c2b9e0ff4d15bc584e20712b215317142b9c6f937",
    ),
    (
        "c7zip.dll",
        "73b7235bfa41907b8770e1fe0f8b4cb35d5b5a89a7cb72f0c5658a53fd5575ad",
    ),
];
/// No console window, and the computer stays usable meanwhile.
#[cfg(windows)]
const QUIETLY: u32 = 0x0800_0000 | 0x0000_4000;

pub struct Butler(PathBuf);

fn is_right(file: &Path, sum: &str) -> bool {
    let read = || -> std::io::Result<String> {
        let mut file = std::fs::File::open(file)?;
        let mut hash = Sha256::new();
        let mut buffer = vec![0; 256 * 1024];
        loop {
            match file.read(&mut buffer)? {
                0 => break,
                read => hash.update(&buffer[..read]),
            }
        }
        Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
    };
    read().is_ok_and(|found| found == sum)
}

fn place(tools: &Path) -> PathBuf {
    tools.join(format!("butler-{VERSION}"))
}

impl Butler {
    /// The one that was fetched before, if nobody has changed it.
    pub fn find(tools: &Path) -> Option<Self> {
        let folder = place(tools);
        (FILES.iter())
            .all(|(name, sum)| is_right(&folder.join(name), sum))
            .then(|| Self(folder.join("butler.exe")))
    }

    /// Unpacks the fetched archive into the folder of BOHCA's tools.
    pub fn settle(archive: &Path, tools: &Path) -> Result<Self> {
        ensure!(is_right(archive, ARCHIVE), t!("itch.wrong_butler"));
        let folder = place(tools);
        std::fs::create_dir_all(&folder)?;
        // Part of Windows since 2018. The archive is exactly the known one.
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let mut unpack = Command::new(Path::new(&system).join(r"System32\tar.exe"));
        unpack
            .arg("-xf")
            .arg(archive)
            .arg("-C")
            .arg(&folder)
            .args(FILES.map(|(name, _)| name));
        let done = quiet(&mut unpack)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .context(t!("itch.unpack"))?;
        ensure!(done.success(), t!("itch.unpack"));
        Self::find(tools).context(t!("itch.wrong_butler"))
    }

    pub fn unpack(&self, archive: &Path, folder: &Path, leave: &AtomicBool) -> Result<()> {
        let mut command = self.command("extract");
        command.arg("--dir").arg(folder).arg(archive);
        run(command, leave).map(drop)
    }

    /// Compares every file with the signature that itch.io made of the game, and repairs what
    /// differs from the archive.
    pub fn check(
        &self,
        signature: &Path,
        folder: &Path,
        archive: &Path,
        leave: &AtomicBool,
    ) -> Result<()> {
        let mut heal = std::ffi::OsString::from("--heal=archive,");
        heal.push(archive);
        for repair in [Some(heal), None] {
            let mut command = self.command("verify");
            command.args(repair).arg(signature).arg(folder);
            run(command, leave)?;
        }
        Ok(())
    }

    /// What can be started in a folder, in butler's words.
    pub fn programs(&self, folder: &Path, leave: &AtomicBool) -> Result<Value> {
        let mut command = self.command("configure");
        command.arg(folder);
        run(command, leave)?.context(t!("itch.unpack"))
    }

    fn command(&self, what: &str) -> Command {
        let mut command = Command::new(&self.0);
        command.args(["--json", what]);
        for name in ["BUTLER_API_KEY", "ITCHIO_API_KEY"] {
            command.env_remove(name);
        }
        command
    }
}

fn quiet(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(QUIETLY);
    }
    command
}

/// Runs it to its end, or stops it when BOHCA is closed. Returns its result, if it has one.
fn run(mut command: Command, leave: &AtomicBool) -> Result<Option<Value>> {
    let mut child = quiet(&mut command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context(t!("itch.unpack"))?;
    let lines = child.stdout.take().context(t!("itch.unpack"))?;
    let reader = std::thread::spawn(move || {
        let (mut result, mut problem) = (None, None);
        // Ends when butler does.
        for line in BufReader::new(lines).lines().map_while(Result::ok) {
            let Ok(mut line) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            match line.get("type").and_then(Value::as_str) {
                Some("result") => result = line.get_mut("value").map(Value::take),
                Some("error") => {
                    problem = (line.get("message").and_then(Value::as_str)).map(str::to_owned);
                }
                _ => {}
            }
        }
        (result, problem)
    });
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if leave.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            bail!(t!("setup.cancelled"));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let (result, problem) = reader.join().unwrap_or_default();
    if let Some(problem) = problem {
        // Only the first line: the others are places in butler's own code.
        let problem = problem.lines().next().unwrap_or_default().to_owned();
        bail!("{}: {problem}", t!("itch.unpack"));
    }
    ensure!(status.success(), t!("itch.unpack"));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_tool_is_not_used() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let there = place(folder.path());
        std::fs::create_dir_all(&there)?;
        for (name, _) in FILES {
            std::fs::write(there.join(name), "something else")?;
        }
        assert!(Butler::find(folder.path()).is_none());
        let archive = folder.path().join("butler.zip");
        std::fs::write(&archive, "something else")?;
        assert!(Butler::settle(&archive, folder.path()).is_err());
        Ok(())
    }
}
