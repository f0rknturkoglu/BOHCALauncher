//! Universal process tracker for games launched via protocol or external launchers.
use anyhow::Result;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

/// Polls for up to `wait_timeout` to detect a process whose executable lives inside one of `install_dirs`.
/// Once detected, waits for the process to exit and returns the total active play duration in seconds.
pub async fn observe_game_installations(
    install_dirs: Vec<PathBuf>,
    wait_timeout: Duration,
) -> Result<i64> {
    if install_dirs.is_empty() {
        return Ok(0);
    }

    #[cfg(windows)]
    {
        let start_wait = Instant::now();
        let mut detected_pid = None;

        while start_wait.elapsed() < wait_timeout {
            if let Some(pid) = find_running_in_dirs(&install_dirs) {
                detected_pid = Some(pid);
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }

        let pid = match detected_pid {
            Some(pid) => pid,
            None => return Ok(0), // No game process observed within the wait window
        };

        let session_start = Instant::now();
        // Wait for process to exit
        loop {
            if !is_process_alive(pid) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }

        let elapsed = session_start.elapsed().as_secs() as i64;
        Ok(elapsed.max(1))
    }

    #[cfg(not(windows))]
    {
        let _ = (install_dirs, wait_timeout);
        Ok(0)
    }
}

#[cfg(windows)]
fn find_running_in_dirs(install_dirs: &[PathBuf]) -> Option<u32> {
    use windows::Win32::{
        Foundation::CloseHandle,
        System::{
            ProcessStatus::EnumProcesses,
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
    };

    let mut process_ids = [0u32; 1024];
    let mut bytes_returned = 0u32;

    let success = unsafe {
        EnumProcesses(
            process_ids.as_mut_ptr(),
            std::mem::size_of_val(&process_ids) as u32,
            &mut bytes_returned,
        )
    };

    if success.is_err() {
        return None;
    }

    let count = (bytes_returned as usize) / std::mem::size_of::<u32>();
    let clean_dirs: Vec<PathBuf> = install_dirs
        .iter()
        .filter_map(|p| p.canonicalize().ok().or_else(|| Some(p.clone())))
        .collect();

    for &pid in &process_ids[..count] {
        if pid <= 4 {
            continue;
        }

        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) };
        if let Ok(handle) = handle {
            let mut buffer = [0u16; 1024];
            let mut size = buffer.len() as u32;

            let query_res = unsafe {
                QueryFullProcessImageNameW(
                    handle,
                    PROCESS_NAME_WIN32,
                    windows::core::PWSTR(buffer.as_mut_ptr()),
                    &mut size,
                )
            };

            unsafe {
                let _ = CloseHandle(handle);
            }

            if query_res.is_ok() && size > 0 {
                let path_str = String::from_utf16_lossy(&buffer[..size as usize]);
                let proc_path = PathBuf::from(&path_str);
                let clean_proc = proc_path.canonicalize().unwrap_or(proc_path);

                // Check if executable is inside any of the installation directories
                for dir in &clean_dirs {
                    if clean_proc.starts_with(dir) {
                        let file_name = clean_proc
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("")
                            .to_ascii_lowercase();

                        // Filter out common launcher helpers / crash reporters
                        if !file_name.contains("crash")
                            && !file_name.contains("report")
                            && !file_name.contains("redist")
                            && !file_name.contains("installer")
                            && file_name.ends_with(".exe")
                        {
                            return Some(pid);
                        }
                    }
                }
            }
        }
    }

    None
}

#[cfg(windows)]
fn is_process_alive(pid: u32) -> bool {
    use windows::Win32::{
        Foundation::CloseHandle,
        System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    };

    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) };
    match handle {
        Ok(h) => {
            let mut exit_code = 0u32;
            let res = unsafe { GetExitCodeProcess(h, &mut exit_code) };
            unsafe {
                let _ = CloseHandle(h);
            }
            // STILL_ACTIVE is 259
            res.is_ok() && exit_code == 259
        }
        Err(_) => false,
    }
}
