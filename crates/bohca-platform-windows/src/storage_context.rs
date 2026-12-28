use crate::DataPaths;
use std::path::PathBuf;
#[derive(Clone, Debug)]
pub struct StorageContext {
    pub logical_database: PathBuf,
    pub actual_database: PathBuf,
    pub virtualized: bool,
    pub resolved: bool,
}
/// Read the final path of the already opened database; never scan other profiles.
pub fn inspect_storage_context(paths: &DataPaths) -> StorageContext {
    let actual = final_path(&paths.database);
    let resolved = actual.is_some();
    let actual_database = actual.unwrap_or_else(|| paths.database.clone());
    let lower = actual_database.to_string_lossy().to_lowercase();
    let virtualized = lower.contains("\\packages\\") && lower.contains("\\localcache\\");
    StorageContext {
        logical_database: paths.database.clone(),
        actual_database,
        virtualized,
        resolved,
    }
}
#[cfg(windows)]
fn final_path(path: &std::path::Path) -> Option<PathBuf> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{FILE_NAME_NORMALIZED, GetFinalPathNameByHandleW},
    };
    let file = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u16; 32768];
    // SAFETY: borrowed handle remains open; buffer is writable and bounded.
    let length = unsafe {
        GetFinalPathNameByHandleW(HANDLE(file.as_raw_handle()), &mut buf, FILE_NAME_NORMALIZED)
    } as usize;
    if length == 0 || length >= buf.len() {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..length])))
}
#[cfg(not(windows))]
fn final_path(path: &std::path::Path) -> Option<PathBuf> {
    path.canonicalize().ok()
}
/// Shows what is in a folder.
pub fn open_folder(folder: &std::path::Path) -> anyhow::Result<()> {
    anyhow::ensure!(
        folder.is_absolute() && folder.is_dir(),
        bohca_core::t!("downloads.the_folder_is_gone")
    );
    std::process::Command::new("explorer.exe")
        .arg(folder)
        .spawn()?;
    Ok(())
}
pub fn open_desktop_library() -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer.exe")
            .arg(std::env::current_exe()?)
            .creation_flags(0x08000000)
            .spawn()?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        anyhow::bail!(bohca_core::t!(
            "windows.desktop_shell_launch_is_available_on"
        ))
    }
}
