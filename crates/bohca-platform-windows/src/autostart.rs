//! Starting BOHCA with Windows, for the current user only.
use std::path::Path;

/// What Windows runs at sign-in: this program, straight to the tray.
fn command_line(executable: &Path, data_dir: Option<&Path>) -> String {
    let mut command = format!("\"{}\" --tray", executable.display());
    if let Some(folder) = data_dir {
        command.push_str(&format!(" --data-dir \"{}\"", folder.display()));
    }
    command
}

#[cfg(windows)]
mod native {
    use super::command_line;
    use anyhow::{Context, Result};
    use bohca_core::t;
    use std::{io::ErrorKind, path::Path};
    use winreg::{RegKey, enums::*};

    const CURRENT_VERSION: &str = r"Software\Microsoft\Windows\CurrentVersion";
    const NAME: &str = "BOHCA Launcher";

    /// Whether Windows starts this very program. Another copy of BOHCA does not count.
    pub fn starts_with_windows(data_dir: Option<&Path>) -> Result<bool> {
        let command = command_line(&std::env::current_exe()?, data_dir);
        Ok(is_registered(CURRENT_VERSION, &command))
    }

    pub fn set_start_with_windows(enabled: bool, data_dir: Option<&Path>) -> Result<()> {
        let command = command_line(&std::env::current_exe()?, data_dir);
        register(CURRENT_VERSION, enabled.then_some(command.as_str()))
    }

    pub(super) fn is_registered(root: &str, command: &str) -> bool {
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let registered = user
            .open_subkey(format!(r"{root}\Run"))
            .and_then(|key| key.get_value::<String, _>(NAME))
            .is_ok_and(|value| value.eq_ignore_ascii_case(command));
        // Task Manager keeps its own switch: an odd first byte means turned off there.
        let blocked = user
            .open_subkey(approved(root))
            .and_then(|key| key.get_raw_value(NAME))
            .is_ok_and(|value| value.bytes.first().is_some_and(|b| b % 2 == 1));
        registered && !blocked
    }

    pub(super) fn register(root: &str, command: Option<&str>) -> Result<()> {
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let (run, _) = user
            .create_subkey(format!(r"{root}\Run"))
            .context(t!("windows.open_the_windows_startup_list"))?;
        if let Some(command) = command {
            // Turning it on here also undoes an earlier "off" in Task Manager.
            if let Ok(key) = user.open_subkey_with_flags(approved(root), KEY_SET_VALUE) {
                ignore_missing(key.delete_value(NAME))
                    .context(t!("windows.allow_bohca_in_the_startup_list"))?;
            }
            run.set_value(NAME, &command)
                .context(t!("windows.add_bohca_to_the_windows_startup"))
        } else {
            ignore_missing(run.delete_value(NAME))
                .context(t!("windows.remove_bohca_from_the_windows_startup"))
        }
    }

    fn approved(root: &str) -> String {
        format!(r"{root}\Explorer\StartupApproved\Run")
    }

    fn ignore_missing(result: std::io::Result<()>) -> std::io::Result<()> {
        match result {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Works on a key of its own, never on the real startup list.
        #[test]
        fn starting_with_windows_can_be_turned_on_and_off() -> Result<()> {
            let root = format!(r"Software\BOHCA-test-{}", std::process::id());
            let command = r#""C:\Apps\bohca.exe" --tray"#;
            assert!(!is_registered(&root, command));
            register(&root, None)?;
            register(&root, Some(command))?;
            assert!(is_registered(&root, command));
            assert!(!is_registered(&root, r#""D:\Other\bohca.exe" --tray"#));

            let user = RegKey::predef(HKEY_CURRENT_USER);
            let (switch, _) = user.create_subkey(approved(&root))?;
            let off = winreg::RegValue {
                bytes: vec![3, 0, 0, 0].into(),
                vtype: REG_BINARY,
            };
            switch.set_raw_value(NAME, &off)?;
            assert!(!is_registered(&root, command), "turned off in Task Manager");
            register(&root, Some(command))?;
            assert!(is_registered(&root, command));

            register(&root, None)?;
            assert!(!is_registered(&root, command));
            user.delete_subkey_all(&root)?;
            Ok(())
        }
    }
}

#[cfg(windows)]
pub use native::{set_start_with_windows, starts_with_windows};

#[cfg(not(windows))]
pub fn starts_with_windows(_: Option<&Path>) -> anyhow::Result<bool> {
    Ok(false)
}

#[cfg(not(windows))]
pub fn set_start_with_windows(_: bool, _: Option<&Path>) -> anyhow::Result<()> {
    anyhow::bail!(bohca_core::t!("windows.starting_with_the_system_is_only"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_with_spaces_stay_whole() {
        assert_eq!(
            command_line(Path::new(r"C:\My Apps\bohca.exe"), None),
            r#""C:\My Apps\bohca.exe" --tray"#
        );
        assert_eq!(
            command_line(Path::new("b.exe"), Some(Path::new(r"D:\My Games"))),
            r#""b.exe" --tray --data-dir "D:\My Games""#
        );
    }
}
