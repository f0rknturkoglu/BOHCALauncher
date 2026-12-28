//! Handing over to BOHCA's own installer.
use anyhow::{Context, Result};
use bohca_core::t;
use std::{
    path::Path,
    process::{Child, Command},
};

/// Whether this copy came from Setup, which leaves its uninstaller beside the program.
pub fn is_installed_by_setup() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|program| Some(program.parent()?.join("unins000.exe").is_file()))
        .unwrap_or(false)
}

/// Starts a downloaded installer for the folder of this program. It shows its progress, asks
/// this BOHCA to quit and starts the new one, with the same library.
pub fn start_setup(installer: &Path, custom_library: Option<&Path>) -> Result<Child> {
    let program = std::env::current_exe()?;
    let folder = program
        .parent()
        .context(t!("windows.bohcas_folder_is_unknown"))?;
    let mut command = Command::new(installer);
    command
        .args(["/SILENT", "/NORESTART", "/STARTBOHCA=1"])
        .arg(format!("/DIR={}", folder.display()));
    if let Some(library) = custom_library {
        command.arg(format!("/LIBRARY={}", library.display()));
    }
    command.spawn().context(t!("windows.start_the_installer"))
}
