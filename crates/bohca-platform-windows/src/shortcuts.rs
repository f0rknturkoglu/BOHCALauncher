//! Ways into a game from Windows itself: shortcuts, and the list on the taskbar icon.
use anyhow::{Context, Result};
use bohca_core::t;
use std::path::{Path, PathBuf};

/// Starts a game through BOHCA.
pub const PLAY: &str = "--play";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Desktop,
    StartMenu,
}

/// One game of the list on the taskbar icon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recent {
    pub id: String,
    pub title: String,
    pub icon: Option<PathBuf>,
}

/// What BOHCA is started with for a game. Ids are BOHCA's own and have no spaces.
fn arguments(game: &str, data_dir: Option<&Path>) -> String {
    match data_dir {
        Some(folder) => format!("--data-dir \"{}\" {PLAY} {game}", folder.display()),
        None => format!("{PLAY} {game}"),
    }
}

/// A name that Windows allows for a file.
fn file_name(title: &str) -> String {
    let clean: String = (title.chars())
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .take(120)
        .collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_end_matches(['.', ' ']);
    if clean.is_empty() {
        "BOHCA".into()
    } else {
        clean.to_owned()
    }
}

/// Puts a shortcut there and returns where it is. One with the same name is replaced only
/// when it is BOHCA's own. May block.
pub fn create(
    place: Place,
    game: &str,
    title: &str,
    icon: Option<&Path>,
    data_dir: Option<&Path>,
) -> Result<PathBuf> {
    let folder = system::folder(place).context(t!("shortcuts.folder_unknown"))?;
    let link = system::free_name(&folder, &file_name(title), game);
    system::write(&link, &arguments(game, data_dir), title, icon)
        .context(t!("shortcuts.not_created"))?;
    Ok(link)
}

/// Shows these games in the menu of the taskbar icon; none empties it. May block.
pub fn show_recent(games: &[Recent], data_dir: Option<&Path>) -> Result<()> {
    system::show_recent(games, data_dir)
}

#[cfg(windows)]
mod system {
    use super::{Path, PathBuf, Place, Recent, Result, arguments, t};
    use windows::{
        Win32::{
            Foundation::{MAX_PATH, PROPERTYKEY},
            System::Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READ,
                StructuredStorage::PROPVARIANT,
            },
            UI::Shell::{
                Common::{IObjectArray, IObjectCollection},
                DestinationList, EnumerableObjectCollection, FOLDERID_Desktop, FOLDERID_Programs,
                ICustomDestinationList, IShellLinkW, KF_FLAG_DEFAULT,
                PropertiesSystem::IPropertyStore,
                SHGetKnownFolderPath, ShellLink,
            },
        },
        core::{GUID, HSTRING, Interface},
    };

    /// The name that is shown in a jump list.
    const TITLE: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0xf29f85e0_4ff9_1068_ab91_08002b27b3d9),
        pid: 2,
    };

    struct Apartment;
    impl Apartment {
        fn new() -> Result<Self> {
            // SAFETY: balanced by the drop on this same thread.
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
            Ok(Self)
        }
    }
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: only exists after a successful `CoInitializeEx` on this thread.
            unsafe { CoUninitialize() }
        }
    }

    pub(super) fn folder(place: Place) -> Result<PathBuf> {
        let which = match place {
            Place::Desktop => FOLDERID_Desktop,
            Place::StartMenu => FOLDERID_Programs,
        };
        // SAFETY: Windows allocates the text, which is copied and then freed once.
        unsafe {
            let text = SHGetKnownFolderPath(&which, KF_FLAG_DEFAULT, None)?;
            let path = text.to_string();
            CoTaskMemFree(Some(text.0.cast()));
            Ok(PathBuf::from(path?))
        }
    }

    pub(super) fn free_name(folder: &Path, name: &str, game: &str) -> PathBuf {
        let mut link = folder.join(format!("{name}.lnk"));
        let mut number = 2;
        while link.exists() && !starts(&link, game) {
            link = folder.join(format!("{name} ({number}).lnk"));
            number += 1;
        }
        link
    }

    /// Whether a shortcut starts this game through BOHCA.
    fn starts(link: &Path, game: &str) -> bool {
        read_arguments(link).is_ok_and(|text| text.ends_with(&format!("{} {game}", super::PLAY)))
    }

    pub(super) fn read_arguments(link: &Path) -> Result<String> {
        let _apartment = Apartment::new()?;
        // SAFETY: plain COM calls on live objects, with a buffer of the size that is told.
        unsafe {
            let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            (shell.cast::<IPersistFile>()?).Load(&HSTRING::from(link), STGM_READ)?;
            let mut text = [0u16; 2048];
            shell.GetArguments(&mut text)?;
            let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
            Ok(String::from_utf16_lossy(&text[..end]))
        }
    }

    /// Needs an apartment on this thread.
    fn link(arguments: &str, about: &str, icon: Option<&Path>) -> Result<IShellLinkW> {
        let program = std::env::current_exe()?;
        // SAFETY: plain COM calls on a live object; all texts outlive their call.
        unsafe {
            let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            shell.SetPath(&HSTRING::from(program.as_path()))?;
            shell.SetArguments(&HSTRING::from(arguments))?;
            // Longer ones make the whole entry disappear.
            let about: String = about.chars().take(MAX_PATH as usize - 1).collect();
            shell.SetDescription(&HSTRING::from(about))?;
            if let Some(folder) = program.parent() {
                shell.SetWorkingDirectory(&HSTRING::from(folder))?;
            }
            let icon = icon.filter(|file| file.is_file()).unwrap_or(&program);
            shell.SetIconLocation(&HSTRING::from(icon), 0)?;
            Ok(shell)
        }
    }

    pub(super) fn write(
        file: &Path,
        arguments: &str,
        about: &str,
        icon: Option<&Path>,
    ) -> Result<()> {
        let _apartment = Apartment::new()?;
        let shell = link(arguments, about, icon)?;
        // SAFETY: as above.
        unsafe { (shell.cast::<IPersistFile>()?).Save(&HSTRING::from(file), true)? };
        Ok(())
    }

    pub(super) fn show_recent(games: &[Recent], data_dir: Option<&Path>) -> Result<()> {
        let _apartment = Apartment::new()?;
        // SAFETY: plain COM calls; every object is released before the apartment ends.
        unsafe {
            let list: ICustomDestinationList =
                CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
            if games.is_empty() {
                list.DeleteList(None)?;
                return Ok(());
            }
            let mut slots = 0;
            let removed: IObjectArray = list.BeginList(&mut slots)?;
            // Windows refuses a list with something that the person just took out of it.
            let mut gone = Vec::new();
            for index in 0..removed.GetCount()? {
                if let Ok(shell) = removed.GetAt::<IShellLinkW>(index) {
                    let mut text = [0u16; 2048];
                    shell.GetArguments(&mut text)?;
                    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
                    gone.push(String::from_utf16_lossy(&text[..end]));
                }
            }
            let entries: IObjectCollection =
                CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
            let mut count = 0;
            for game in games {
                let arguments = arguments(&game.id, data_dir);
                if gone.contains(&arguments) {
                    continue;
                }
                let shell = link(&arguments, &game.title, game.icon.as_deref())?;
                let store: IPropertyStore = shell.cast()?;
                store.SetValue(&TITLE, &PROPVARIANT::from(game.title.as_str()))?;
                store.Commit()?;
                entries.AddObject(&shell)?;
                count += 1;
            }
            if count > 0 {
                list.AppendCategory(
                    &HSTRING::from(t!("shortcuts.recent_games")),
                    &entries.cast::<IObjectArray>()?,
                )?;
            }
            list.CommitList()?;
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod system {
    use super::{Path, PathBuf, Place, Recent, Result};
    pub(super) fn folder(_: Place) -> Result<PathBuf> {
        anyhow::bail!("not on this system")
    }
    pub(super) fn free_name(folder: &Path, name: &str, _: &str) -> PathBuf {
        folder.join(name)
    }
    pub(super) fn write(_: &Path, _: &str, _: &str, _: Option<&Path>) -> Result<()> {
        anyhow::bail!("not on this system")
    }
    pub(super) fn show_recent(_: &[Recent], _: Option<&Path>) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_becomes_a_name_for_a_file() {
        assert_eq!(
            file_name("Half-Life 2: Episode One"),
            "Half-Life 2 Episode One"
        );
        assert_eq!(file_name("What?..."), "What");
        assert_eq!(file_name("???"), "BOHCA");
    }

    #[test]
    fn the_library_is_named_only_when_it_is_elsewhere() {
        assert_eq!(arguments("7", None), "--play 7");
        let folder = Path::new(r"D:\My Library");
        let named = arguments("7", Some(folder));
        assert_eq!(named, "--data-dir \"D:\\My Library\" --play 7");
    }

    #[cfg(windows)]
    #[test]
    fn a_shortcut_takes_the_place_of_its_own_earlier_one_only() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let first = system::free_name(folder.path(), "Boxes", "a");
        system::write(&first, &arguments("a", None), "Boxes", None)?;
        assert_eq!(system::read_arguments(&first)?, "--play a");
        assert_eq!(system::free_name(folder.path(), "Boxes", "a"), first);
        let other = system::free_name(folder.path(), "Boxes", "b");
        assert_eq!(other, folder.path().join("Boxes (2).lnk"));
        Ok(())
    }
}
