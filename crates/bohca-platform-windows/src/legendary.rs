//! Optional upstream process bridge. Never reads or writes Legendary credential files.
use anyhow::{Context, Result, ensure};
use bohca_core::AccountFailure;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

pub const VERSION: &str = "0.21.1";
pub const RELEASE_URL: &str = "https://github.com/legendary-gl/legendary/releases/tag/0.21.1";
// Official GitHub release asset digest, not an OAuth credential.
pub const SHA256: &str = "6BE77857DC0A6DD33EA7442CE8B5291944EC6DA53757F81CA95B57CE794BAF5B";
pub struct VerifiedHelper {
    path: PathBuf,
    _locked_file: File,
}
impl VerifiedHelper {
    pub fn open(path: &Path) -> Result<Self> {
        ensure!(
            path.is_absolute() && !path.to_string_lossy().starts_with("\\\\"),
            "Choose a local absolute Legendary executable path"
        );
        let path = std::fs::canonicalize(path).map_err(|_| AccountFailure::HelperMissing)?;
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1);
        }
        let mut file = options
            .open(&path)
            .map_err(|_| AccountFailure::HelperMissing)?;
        ensure!(
            file.metadata()?.len() == 17_654_404,
            "Unsupported Legendary binary: expected the official 0.21.1 Windows x64 release; no helper executed"
        );
        let mut hash = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let count = file.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            hash.update(&buffer[..count]);
        }
        ensure!(
            format!("{:X}", hash.finalize()) == SHA256,
            "Legendary origin/hash mismatch; no helper executed. Select the official 0.21.1 Windows x64 executable"
        );
        Ok(Self {
            path,
            _locked_file: file,
        })
    }
    pub fn run(
        &self,
        args: &[&str],
        interactive: bool,
        timeout: Duration,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>> {
        ensure!(!cancel.load(Ordering::Relaxed), AccountFailure::Cancelled);
        let mut command = Command::new(&self.path);
        command.args(args);
        if !interactive {
            command
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(if interactive {
                0x0000_0010 | 0x0000_0200
            } else {
                0x0800_0000
            });
        }
        let mut child = command
            .spawn()
            .context("Start verified Legendary executable")?;
        #[cfg(windows)]
        let _job = match process_job(&child) {
            Ok(job) => job,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
        };
        let (sender, receiver) = mpsc::sync_channel(1);
        let reader = child.stdout.take().map(|mut stdout| {
            std::thread::spawn(move || {
                let mut bytes = Vec::new();
                let result = (|| -> Result<Vec<u8>> {
                    stdout
                        .by_ref()
                        .take(32 * 1024 * 1024 + 1)
                        .read_to_end(&mut bytes)?;
                    ensure!(
                        bytes.len() <= 32 * 1024 * 1024,
                        "Legendary output exceeds 32 MiB"
                    );
                    Ok(bytes)
                })();
                let _ = sender.send(result);
            })
        });
        let start = Instant::now();
        let outcome: Result<()> =
            loop {
                if cancel.load(Ordering::Relaxed) {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err(AccountFailure::Cancelled.into());
                }
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err(anyhow::Error::new(AccountFailure::Unavailable)
                        .context("Legendary command exceeded its time limit"));
                }
                match child.try_wait()? {
                    Some(status) if !status.success() => {
                        break Err(anyhow::Error::new(AccountFailure::Unavailable).context(
                            format!("Legendary exited with {status}; retry or sign in again"),
                        ));
                    }
                    Some(_) => break Ok(()),
                    None => std::thread::sleep(Duration::from_millis(50)),
                }
            };
        // Closing the job stops helper-owned browser children, never an unrelated browser session.
        #[cfg(windows)]
        drop(_job);
        if let Some(reader) = reader {
            reader
                .join()
                .map_err(|_| anyhow::anyhow!("Legendary output reader stopped"))?;
        }
        outcome?;
        if interactive {
            Ok(vec![])
        } else {
            receiver.recv().context("Legendary returned no output")?
        }
    }
}
pub fn discover() -> Option<PathBuf> {
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .flat_map(|root| {
            [
                root.join("legendary.exe"),
                root.join("legendary_windows_x64.exe"),
            ]
        })
        .find(|path| path.is_file())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    fn system_helper(name: &str) -> Result<VerifiedHelper> {
        let path = PathBuf::from(std::env::var_os("SystemRoot").context("Windows required")?)
            .join("System32")
            .join(name);
        // Private test construction exercises the process runner against known OS tools.
        // Production construction always requires the exact upstream digest above.
        Ok(VerifiedHelper {
            _locked_file: File::open(&path)?,
            path,
        })
    }
    #[test]
    fn missing_or_unverified_executables_are_rejected_before_execution() -> Result<()> {
        assert!(VerifiedHelper::open(Path::new("relative.exe")).is_err());
        let dir = tempfile::tempdir()?;
        let fake = dir.path().join("legendary.exe");
        assert!(VerifiedHelper::open(&fake).is_err());
        std::fs::write(&fake, b"not a verified executable")?;
        assert!(VerifiedHelper::open(&fake).is_err());
        Ok(())
    }
    #[test]
    fn runner_rejects_nonzero_and_stops_children_on_timeout_or_cancellation() -> Result<()> {
        let cancelled = AtomicBool::new(false);
        assert!(
            system_helper("where.exe")?
                .run(
                    &["/q", "BOHCA-nonexistent-fixture-041.exe"],
                    false,
                    Duration::from_secs(5),
                    &cancelled
                )
                .is_err()
        );
        let helper = system_helper("ping.exe")?;
        let start = Instant::now();
        assert!(
            helper
                .run(
                    &["-n", "20", "127.0.0.1"],
                    false,
                    Duration::from_millis(100),
                    &cancelled
                )
                .is_err()
        );
        assert!(start.elapsed() < Duration::from_secs(5));
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let signal = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            flag.store(true, Ordering::Relaxed);
        });
        let start = Instant::now();
        assert!(
            helper
                .run(
                    &["-n", "20", "127.0.0.1"],
                    false,
                    Duration::from_secs(10),
                    &cancel
                )
                .is_err()
        );
        assert!(start.elapsed() < Duration::from_secs(5));
        signal
            .join()
            .map_err(|_| anyhow::anyhow!("Test cancellation thread stopped"))?;
        Ok(())
    }
}

#[cfg(windows)]
struct ProcessJob(windows::Win32::Foundation::HANDLE);
#[cfg(windows)]
impl Drop for ProcessJob {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}
#[cfg(windows)]
fn process_job(child: &std::process::Child) -> Result<ProcessJob> {
    use std::{mem::size_of, os::windows::io::AsRawHandle};
    use windows::Win32::{Foundation::HANDLE, System::JobObjects::*};
    // SAFETY: handles are owned for this call/lifetime; structure and byte length match the API.
    unsafe {
        let job = ProcessJob(CreateJobObjectW(None, None)?);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )?;
        AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle()))?;
        Ok(job)
    }
}
