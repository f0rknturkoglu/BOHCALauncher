//! Changes the main screen for a game and puts it back in every case: after the game, when BOHCA
//! closes, when it crashes, and at the latest when it is opened again. What the screen was like is
//! written down before anything changes.
use anyhow::{Context, Result, ensure};
use bohca_core::{
    game_screen::{GameScreen, ScreenMode},
    t,
};
use std::path::{Path, PathBuf};

/// The argument with which BOHCA is opened a second time, to wait for the first one.
pub const MIND: &str = "--mind-screen";

/// The name of the note in the data folder.
pub fn note_in(root: &Path) -> PathBuf {
    root.join("screen-before.json")
}

/// Everything that the main screen can show, the largest first.
pub fn modes() -> Vec<ScreenMode> {
    let mut modes = native::modes();
    modes.sort_by(|a, b| b.cmp(a));
    modes.dedup();
    modes
}

/// What the screen is like now. Without HDR on the screen that part is empty.
pub fn now() -> GameScreen {
    GameScreen {
        mode: native::mode(),
        hdr: native::hdr(),
    }
}

/// Changes the screen as the game wants it. Says whether anything changed.
pub fn change(wanted: GameScreen, note: &Path) -> Result<bool> {
    let now = now();
    let changes = wanted.changes(now);
    if changes.is_empty() {
        return Ok(false);
    }
    // A note that is there already knows better what the person had.
    if !note.exists() {
        let text = serde_json::to_vec(&now)?;
        let mut file = std::fs::File::create(note).context(t!("screen.no_note"))?;
        std::io::Write::write_all(&mut file, &text).context(t!("screen.no_note"))?;
        file.sync_all().context(t!("screen.no_note"))?;
    }
    let done = (|| {
        if let Some(mode) = changes.mode {
            native::set_mode(mode)?;
        }
        if let Some(hdr) = changes.hdr {
            native::set_hdr(hdr)?;
        }
        Ok(())
    })();
    if let Err(error) = done {
        put_back(note)?;
        return Err(error);
    }
    Ok(true)
}

/// Makes the screen what the note says. Without a note there is nothing to do.
pub fn put_back(note: &Path) -> Result<bool> {
    let text = match std::fs::read(note) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error).context(t!("screen.no_note")),
    };
    // A note that cannot be read must not come back at every start.
    if let Ok(before) = serde_json::from_slice::<GameScreen>(&text) {
        let changes = before.changes(now());
        if let Some(hdr) = changes.hdr {
            native::set_hdr(hdr)?;
        }
        if let Some(mode) = changes.mode {
            // The usual one of Windows, which is what it was unless another program had a hand in it.
            native::usual_mode();
            if native::mode() != Some(mode) {
                native::set_mode(mode)?;
            }
        }
    }
    std::fs::remove_file(note)?;
    Ok(true)
}

/// Waits beside BOHCA until the note is gone or BOHCA is, and then puts the screen back.
pub fn mind(bohca: u32, note: &Path) -> Result<()> {
    let is_open = native::watch(bohca);
    while note.exists() {
        if !is_open(std::time::Duration::from_millis(500)) {
            // BOHCA puts it back itself when it closes as usual.
            put_back(note)?;
            break;
        }
    }
    Ok(())
}

/// Opens the one that minds the screen.
pub fn have_it_minded(note: &Path) -> Result<()> {
    let mut command = std::process::Command::new(std::env::current_exe()?);
    command
        .arg(MIND)
        .arg(std::process::id().to_string())
        .arg(note);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // without a window
    }
    command.spawn()?;
    Ok(())
}

/// Whether the screen can be like this; nothing changes.
pub fn is_possible(mode: ScreenMode) -> bool {
    native::is_possible(mode)
}

#[cfg(not(windows))]
mod native {
    use super::{Result, ScreenMode};

    pub fn modes() -> Vec<ScreenMode> {
        Vec::new()
    }
    pub fn mode() -> Option<ScreenMode> {
        None
    }
    pub fn hdr() -> Option<bool> {
        None
    }
    pub fn is_possible(_: ScreenMode) -> bool {
        false
    }
    pub fn set_mode(_: ScreenMode) -> Result<()> {
        Ok(())
    }
    pub fn usual_mode() {}
    pub fn set_hdr(_: bool) -> Result<()> {
        Ok(())
    }
    pub fn watch(_: u32) -> impl Fn(std::time::Duration) -> bool {
        |_| false
    }
}

#[cfg(windows)]
mod native {
    use super::{Context, Result, ScreenMode, ensure, t};
    use windows::{
        Win32::{
            Devices::Display::{
                DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
                DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
                DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE,
                DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_MODE_INFO,
                DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE,
                DISPLAYCONFIG_SOURCE_DEVICE_NAME, DisplayConfigGetDeviceInfo,
                DisplayConfigSetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS,
                QueryDisplayConfig,
            },
            Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, WAIT_TIMEOUT},
            Graphics::Gdi::{
                CDS_FULLSCREEN, CDS_TEST, CDS_TYPE, ChangeDisplaySettingsExW, DEVMODEW,
                DISP_CHANGE_SUCCESSFUL, DISPLAY_DEVICE_PRIMARY_DEVICE, DISPLAY_DEVICEW,
                DM_DISPLAYFREQUENCY, DM_PELSHEIGHT, DM_PELSWIDTH, ENUM_CURRENT_SETTINGS,
                ENUM_DISPLAY_SETTINGS_MODE, EnumDisplayDevicesW, EnumDisplaySettingsW,
            },
            System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
        },
        core::PCWSTR,
    };

    fn empty_mode() -> DEVMODEW {
        DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        }
    }

    fn read(name: &[u16; 32], number: ENUM_DISPLAY_SETTINGS_MODE) -> Option<ScreenMode> {
        let mut mode = empty_mode();
        // SAFETY: the name ends with a zero; `mode` is live, writable and says its own size.
        let found = unsafe { EnumDisplaySettingsW(PCWSTR(name.as_ptr()), number, &mut mode) };
        // Zero and one stand for a rate that Windows does not know.
        (found.as_bool() && mode.dmDisplayFrequency > 1).then_some(ScreenMode {
            width: mode.dmPelsWidth,
            height: mode.dmPelsHeight,
            hz: mode.dmDisplayFrequency,
        })
    }

    /// Windows' name of the main screen, such as `\\.\DISPLAY1`.
    fn main_screen() -> Option<[u16; 32]> {
        (0..32).find_map(|number| {
            let mut screen = DISPLAY_DEVICEW {
                cb: size_of::<DISPLAY_DEVICEW>() as u32,
                ..Default::default()
            };
            // SAFETY: `screen` is live, writable and says its own size.
            let found = unsafe { EnumDisplayDevicesW(None, number, &mut screen, 0) };
            (found.as_bool() && screen.StateFlags.contains(DISPLAY_DEVICE_PRIMARY_DEVICE))
                .then_some(screen.DeviceName)
        })
    }

    pub fn modes() -> Vec<ScreenMode> {
        let Some(name) = main_screen() else {
            return Vec::new();
        };
        let all = (0..4_096).map_while(|number| {
            let mut mode = empty_mode();
            // SAFETY: as in `read`.
            let found = unsafe {
                EnumDisplaySettingsW(
                    PCWSTR(name.as_ptr()),
                    ENUM_DISPLAY_SETTINGS_MODE(number),
                    &mut mode,
                )
            };
            found.as_bool().then_some(mode)
        });
        // Modes with few colors are from another time.
        all.filter(|mode| mode.dmBitsPerPel == 32 && mode.dmDisplayFrequency > 1)
            .map(|mode| ScreenMode {
                width: mode.dmPelsWidth,
                height: mode.dmPelsHeight,
                hz: mode.dmDisplayFrequency,
            })
            .collect()
    }

    pub fn mode() -> Option<ScreenMode> {
        read(&main_screen()?, ENUM_CURRENT_SETTINGS)
    }

    fn apply(mode: ScreenMode, how: CDS_TYPE) -> Option<bool> {
        let name = main_screen()?;
        let mut wanted = empty_mode();
        wanted.dmPelsWidth = mode.width;
        wanted.dmPelsHeight = mode.height;
        wanted.dmDisplayFrequency = mode.hz;
        wanted.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
        // SAFETY: the name ends with a zero and `wanted` lives through the call.
        let done = unsafe {
            ChangeDisplaySettingsExW(PCWSTR(name.as_ptr()), Some(&wanted), None, how, None)
        };
        Some(done == DISP_CHANGE_SUCCESSFUL)
    }

    pub fn is_possible(mode: ScreenMode) -> bool {
        apply(mode, CDS_TEST) == Some(true)
    }

    /// For as long as this program lives; Windows does not keep it as the usual one.
    pub fn set_mode(mode: ScreenMode) -> Result<()> {
        ensure!(
            is_possible(mode) && apply(mode, CDS_FULLSCREEN) == Some(true),
            t!("screen.cannot_show", mode = mode.show())
        );
        Ok(())
    }

    pub fn usual_mode() {
        if let Some(name) = main_screen() {
            // SAFETY: the name ends with a zero; no mode means the usual one.
            unsafe {
                ChangeDisplaySettingsExW(
                    PCWSTR(name.as_ptr()),
                    None,
                    None,
                    CDS_TYPE::default(),
                    None,
                );
            }
        }
    }

    /// How Windows calls the wire from the card to the main screen.
    fn main_path() -> Option<DISPLAYCONFIG_PATH_INFO> {
        let name = main_screen()?;
        let (mut paths, mut modes) = (0, 0);
        // SAFETY: two live counters.
        let asked =
            unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) };
        if asked != ERROR_SUCCESS {
            return None;
        }
        let mut all = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
        let mut with = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
        // SAFETY: both lists are as long as the counters say.
        let asked = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut paths,
                all.as_mut_ptr(),
                &mut modes,
                with.as_mut_ptr(),
                None,
            )
        };
        if asked != ERROR_SUCCESS {
            return None;
        }
        all.truncate(paths as usize);
        all.into_iter().find(|path| {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            // SAFETY: the header is the first field of a live struct and says its size.
            let asked = unsafe { DisplayConfigGetDeviceInfo((&raw mut source).cast()) };
            asked == 0 && source.viewGdiDeviceName == name
        })
    }

    pub fn hdr() -> Option<bool> {
        let path = main_path()?;
        let mut color = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
                size: size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32,
                adapterId: path.targetInfo.adapterId,
                id: path.targetInfo.id,
            },
            ..Default::default()
        };
        // SAFETY: the header is the first field of a live struct and says its size.
        let asked = unsafe { DisplayConfigGetDeviceInfo((&raw mut color).cast()) };
        if asked != 0 {
            return None;
        }
        // SAFETY: both views of the union are plain bits.
        let bits = unsafe { color.Anonymous.value };
        // The first bit: the screen can do it; the second: it is on.
        (bits & 1 != 0).then_some(bits & 2 != 0)
    }

    pub fn set_hdr(on: bool) -> Result<()> {
        let path = main_path().context(t!("screen.no_hdr"))?;
        let mut color = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE,
                size: size_of::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>() as u32,
                adapterId: path.targetInfo.adapterId,
                id: path.targetInfo.id,
            },
            ..Default::default()
        };
        color.Anonymous.value = u32::from(on);
        // SAFETY: the header is the first field of a live struct and says its size.
        let done = unsafe { DisplayConfigSetDeviceInfo((&raw const color).cast()) };
        ensure!(done == 0, t!("screen.no_hdr"));
        Ok(())
    }

    struct Program(HANDLE);
    impl Drop for Program {
        fn drop(&mut self) {
            // SAFETY: the handle is this one's own.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    /// Waits a while and says whether the program is still there.
    pub fn watch(program: u32) -> impl Fn(std::time::Duration) -> bool {
        // SAFETY: a plain question; the handle is closed when the answer is dropped.
        let program = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, program) }.map(Program);
        move |time| {
            let Ok(program) = &program else {
                return false;
            };
            // SAFETY: the handle is open.
            let waited = unsafe { WaitForSingleObject(program.0, time.as_millis() as u32) };
            waited == WAIT_TIMEOUT
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_that_is_right_is_left_alone() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let note = note_in(folder.path());
        assert!(!put_back(&note)?);
        assert!(!change(now(), &note)?);
        assert!(!note.exists());
        // A note about the screen as it is changes nothing and is gone afterwards.
        std::fs::write(&note, serde_json::to_vec(&now())?)?;
        assert!(put_back(&note)?);
        assert!(!note.exists());
        std::fs::write(&note, "nonsense")?;
        assert!(put_back(&note)?);
        assert!(!note.exists());
        Ok(())
    }

    #[test]
    fn a_mode_that_no_screen_has_is_refused_and_leaves_no_note() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let note = note_in(folder.path());
        let before = now();
        let wanted = GameScreen {
            mode: Some(ScreenMode {
                width: 123,
                height: 45,
                hz: 7,
            }),
            hdr: None,
        };
        assert!(!is_possible(ScreenMode {
            width: 123,
            height: 45,
            hz: 7
        }));
        assert!(change(wanted, &note).is_err());
        assert!(!note.exists());
        assert_eq!(now(), before);
        Ok(())
    }

    /// Changes nothing; run by hand to see what Windows says about this PC's screen.
    #[test]
    #[ignore = "needs a screen"]
    fn says_what_this_screen_can_do() {
        let modes = modes();
        println!("{:?}\n{} modes, {:?}", now(), modes.len(), modes.first());
        assert!(now().mode.is_some_and(|mode| modes.contains(&mode)));
        assert!(modes.iter().all(|mode| is_possible(*mode)));
    }

    #[test]
    fn the_one_who_minds_goes_when_the_note_is_gone() -> Result<()> {
        let folder = tempfile::tempdir()?;
        mind(std::process::id(), &note_in(folder.path()))?;
        // And it puts everything back when BOHCA is gone.
        let note = note_in(folder.path());
        std::fs::write(&note, serde_json::to_vec(&now())?)?;
        mind(u32::MAX, &note)?;
        assert!(!note.exists());
        Ok(())
    }
}
