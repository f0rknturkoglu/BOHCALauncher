//! Ubisoft Connect local installation discovery and safe configuration enrichment.
//!
//! Honest capability boundary:
//! - Installed games are discovered from `SOFTWARE\Ubisoft\Launcher\Installs\<id>`
//!   and `Uninstall\Uplay Install <id>` across 64-bit and 32-bit registry views.
//! - If `%LOCALAPPDATA%\Ubisoft Game Launcher\cache\configuration\configurations`
//!   exists, BOHCA reads it in bounded read-only mode ONLY to enrich already
//!   installed game IDs with human-readable titles and relative executable paths.
//!   The configuration cache is never treated as proof of account ownership.
//! - Live Ubisoft account ownership is not claimed because Ubisoft Connect does
//!   not offer an official public third-party library API or stable public OAuth
//!   flow without extracting private client secrets or reverse-engineered tickets.
use super::*;
use bohca_core::t;
use bohca_platform_windows::UbisoftInstall;
use std::collections::HashMap;

const MAX_CONFIG_BYTES: u64 = 16 * 1024 * 1024;

pub struct Ubisoft {
    pub installs: Option<Vec<UbisoftInstall>>,
    pub configurations: Option<PathBuf>,
}

impl Ubisoft {
    pub fn system() -> Self {
        Self {
            installs: None,
            configurations: bohca_platform_windows::ubisoft_configurations_path(),
        }
    }
}

#[derive(Default, Debug, Clone)]
pub struct UbisoftConfigHint {
    pub title: Option<String>,
    pub relative_exe: Option<String>,
}

impl Connector for Ubisoft {
    fn source(&self) -> Source {
        Source::Ubisoft
    }

    fn capabilities(&self) -> Capabilities {
        capabilities(self.source())
    }

    fn discover(&self, cancel: &AtomicBool) -> Result<Snapshot> {
        check_cancel(cancel)?;
        let installs = match &self.installs {
            Some(list) => list.clone(),
            None => bohca_platform_windows::ubisoft_installs()?,
        };
        let mut snapshot = Snapshot {
            source: Source::Ubisoft,
            scope: SnapshotScope::Local,
            games: vec![],
            complete: true,
            warnings: vec![],
        };
        let hints = self
            .configurations
            .as_deref()
            .filter(|p| p.is_file())
            .and_then(|path| match parse_configurations_file(path, cancel) {
                Ok(map) => Some(map),
                Err(e) => {
                    snapshot.warnings.push(t!(
                        "connectors.ubisoft_configuration_cache_skipped",
                        path = path.display(),
                        e = e
                    ));
                    None
                }
            })
            .unwrap_or_default();

        let mut seen = HashSet::new();
        for item in installs {
            check_cancel(cancel)?;
            let id_trimmed = item.id.trim();
            let Ok(game_id) = id_trimmed.parse::<u32>() else {
                snapshot.complete = false;
                snapshot.warnings.push(t!(
                    "connectors.ubisoft_install_has_non_numeric_id",
                    id = item.id
                ));
                continue;
            };
            if game_id == 0 || seen.contains(&game_id) {
                continue;
            }
            let hint = hints.get(&game_id);
            let title = item
                .title
                .clone()
                .filter(|t| !t.trim().is_empty())
                .or_else(|| hint.and_then(|h| h.title.clone()))
                .or_else(|| folder_title(&item.path))
                .unwrap_or_else(|| t!("connectors.ubisoft_connect_game", game_id = game_id));

            if !item.path.is_dir() {
                snapshot.complete = false;
                snapshot.warnings.push(t!(
                    "connectors.ubisoft_installation_directory",
                    game_id = game_id,
                    path = item.path.display()
                ));
                continue;
            }
            let executable = item
                .executable
                .clone()
                .filter(|p| p.is_file())
                .or_else(|| {
                    hint.and_then(|h| h.relative_exe.as_deref())
                        .and_then(|rel| child_path(&item.path, rel).ok())
                        .filter(|p| p.is_file())
                })
                .or_else(|| find_ubisoft_exe(&item.path));

            if executable.is_none() {
                snapshot.complete = false;
                snapshot.warnings.push(t!(
                    "connectors.ubisoft_installation_directory_has_no",
                    game_id = game_id,
                    path = item.path.display()
                ));
                continue;
            }

            let launch = Some(LaunchTarget::Ubisoft { game_id });
            if let Some(target) = &launch
                && let Err(e) = target.validate()
            {
                snapshot.complete = false;
                snapshot.warnings.push(format!("Ubisoft {game_id}: {e}"));
                continue;
            }
            seen.insert(game_id);
            let mut identities = std::collections::BTreeMap::new();
            identities.insert("product_id".into(), game_id.to_string());
            snapshot.games.push(DiscoveredGame {
                identities,
                source_id: game_id.to_string(),
                title,
                install_path: Some(item.path),
                executable,
                launch,
                owned: false,
                subscription: false,
                imported_playtime_seconds: None,
            });
        }
        snapshot.games.sort_by(|a, b| a.source_id.cmp(&b.source_id));
        Ok(snapshot)
    }
}

fn find_ubisoft_exe(dir: &Path) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten().take(64) {
        let path = entry.path();
        if path.is_file() {
            if is_valid_ubisoft_exe(&path) {
                candidates.push(path);
            }
        } else if path.is_dir()
            && let Ok(sub_entries) = std::fs::read_dir(&path)
        {
            for sub in sub_entries.flatten().take(32) {
                let sp = sub.path();
                if sp.is_file() && is_valid_ubisoft_exe(&sp) {
                    candidates.push(sp);
                }
            }
        }
    }
    candidates.sort();
    candidates.into_iter().next()
}

fn is_valid_ubisoft_exe(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    if !ext.eq_ignore_ascii_case("exe") {
        return false;
    }
    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    let lower = stem.to_ascii_lowercase();
    ![
        "unins",
        "setup",
        "redist",
        "vcredist",
        "dxsetup",
        "crash",
        "uplay",
        "upc",
        "ubisoft",
        "easyanticheat",
        "battleye",
    ]
    .iter()
    .any(|bad| lower.contains(bad))
}

fn folder_title(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?.trim();
    if name.is_empty()
        || name.eq_ignore_ascii_case("games")
        || name.eq_ignore_ascii_case("ubisoft game launcher")
    {
        return None;
    }
    Some(name.to_owned())
}

pub fn parse_configurations_file(
    path: &Path,
    cancel: &AtomicBool,
) -> Result<HashMap<u32, UbisoftConfigHint>> {
    check_cancel(cancel)?;
    let meta = std::fs::symlink_metadata(path)?;
    ensure!(
        meta.is_file() && !meta.file_type().is_symlink() && meta.len() <= MAX_CONFIG_BYTES,
        t!("connectors.ubisoft_configurations_file_exceeds_16")
    );
    let bytes = std::fs::read(path)?;
    Ok(parse_configurations_bytes(&bytes))
}

/// Extract `(uplay_id, UbisoftConfigHint)` from Ubisoft's binary-framed YAML
/// `configurations` cache without executing or trusting arbitrary structures.
pub fn parse_configurations_bytes(bytes: &[u8]) -> HashMap<u32, UbisoftConfigHint> {
    let mut map = HashMap::new();
    let text = String::from_utf8_lossy(bytes);
    for section in text.split("version: 2.0") {
        if section.len() > 262_144 {
            continue;
        }
        let mut game_id: Option<u32> = None;
        let mut root_name: Option<String> = None;
        let mut loc_name: Option<String> = None;
        let mut relative_exe: Option<String> = None;
        let mut localizations = HashMap::new();

        for raw_line in section.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line
                .strip_prefix("uplay_id:")
                .or_else(|| line.strip_prefix("app_id:"))
                .or_else(|| line.strip_prefix("space_id:"))
            {
                if game_id.is_none()
                    && let Ok(id) = clean_yaml_scalar(rest).parse::<u32>()
                    && id > 0
                {
                    game_id = Some(id);
                }
            } else if let Some(rest) = line.strip_prefix("name:") {
                let val = clean_yaml_scalar(rest);
                if !val.is_empty() && root_name.is_none() {
                    root_name = Some(val.to_owned());
                }
            } else if let Some(rest) = line.strip_prefix(" game_identifier:") {
                let val = clean_yaml_scalar(rest);
                if !val.is_empty() && loc_name.is_none() {
                    loc_name = Some(val.to_owned());
                }
            } else if let Some(rest) = line.strip_prefix("relative:") {
                let val = clean_yaml_scalar(rest);
                if val.to_ascii_lowercase().ends_with(".exe") && relative_exe.is_none() {
                    relative_exe = Some(val.replace('/', "\\"));
                }
            } else if let Some((k, v)) = line.split_once(':') {
                let key = k.trim();
                let val = clean_yaml_scalar(v);
                if (key.starts_with('l') || key == "NAME" || key == "GAMENAME")
                    && !val.is_empty()
                    && val.len() <= 256
                    && !val.ends_with(".exe")
                    && !val.ends_with(".ico")
                {
                    localizations.insert(key.to_owned(), val.to_owned());
                }
            }
        }
        let Some(id) = game_id else {
            continue;
        };
        let resolved_title = loc_name
            .or_else(|| {
                root_name.and_then(|n| {
                    localizations
                        .get(&n)
                        .cloned()
                        .or_else(|| (!n.starts_with('l') || n.len() > 4).then_some(n))
                })
            })
            .or_else(|| localizations.get("l1").cloned())
            .filter(|t| !t.trim().is_empty() && !t.chars().any(char::is_control));

        map.entry(id).or_insert(UbisoftConfigHint {
            title: resolved_title,
            relative_exe,
        });
    }
    map
}

fn clean_yaml_scalar(input: &str) -> &str {
    let trimmed = input.trim();
    trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| {
            trimmed
                .strip_prefix('\'')
                .and_then(|s| s.strip_suffix('\''))
        })
        .unwrap_or(trimmed)
        .trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ubisoft_discovers_installed_and_enriches_from_configurations() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let game_dir = temp.path().join("Prince of Persia");
        std::fs::create_dir_all(game_dir.join("bin"))?;
        let exe_path = game_dir.join("bin\\POP.exe");
        std::fs::write(&exe_path, b"MZ")?;

        let config_path = temp.path().join("configurations");
        let yaml = b"\x00\x01version: 2.0\nroot:\n  uplay_id: 6100\n  name: l1\n  start_game:\n    online:\n      executables:\n        - path:\n            relative: bin/POP.exe\nlocalizations:\n  default:\n    l1: \"Prince of Persia: The Lost Crown\"\nversion: 2.0\nroot:\n  uplay_id: 9999\n  name: \"Uninstalled Global Cache Entry\"\n";
        std::fs::write(&config_path, yaml)?;

        let connector = Ubisoft {
            installs: Some(vec![UbisoftInstall {
                id: "6100".into(),
                title: None,
                path: game_dir.clone(),
                executable: None,
            }]),
            configurations: Some(config_path),
        };
        let snapshot = connector.discover(&AtomicBool::new(false))?;
        // Must ONLY include installed game 6100, never uninstalled global cache entry 9999!
        assert_eq!(snapshot.games.len(), 1);
        let g = &snapshot.games[0];
        assert_eq!(g.source_id, "6100");
        assert_eq!(g.title, "Prince of Persia: The Lost Crown");
        assert_eq!(g.install_path.as_deref(), Some(game_dir.as_path()));
        assert_eq!(g.executable.as_deref(), Some(exe_path.as_path()));
        assert_eq!(g.launch, Some(LaunchTarget::Ubisoft { game_id: 6100 }));
        assert!(!g.owned);
        Ok(())
    }

    #[test]
    fn ubisoft_rejects_stale_registry_entries_without_verified_executable() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let missing_dir = temp.path().join("RemovedGame");
        let empty_dir = temp.path().join("EmptyLeftoverDir");
        std::fs::create_dir_all(&empty_dir)?;

        let connector = Ubisoft {
            installs: Some(vec![
                UbisoftInstall {
                    id: "1234".into(),
                    title: Some("Removed Game".into()),
                    path: missing_dir,
                    executable: None,
                },
                UbisoftInstall {
                    id: "5678".into(),
                    title: Some("Empty Leftover".into()),
                    path: empty_dir,
                    executable: None,
                },
            ]),
            configurations: None,
        };
        let snapshot = connector.discover(&AtomicBool::new(false))?;
        assert!(snapshot.games.is_empty());
        assert!(!snapshot.complete);
        Ok(())
    }
}
