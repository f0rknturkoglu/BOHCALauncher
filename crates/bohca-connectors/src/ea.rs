//! EA App and Origin local installation discovery.
//!
//! Honest capability boundary:
//! - Discovers locally installed games from Windows registry:
//!   `HKLM\SOFTWARE\Electronic Arts\EA Games` / `SOFTWARE\EA Games` and
//!   `SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall` entries.
//! - Launch target is `LaunchTarget::Ea { content_id }` started with `origin2://game/launch?offerIds=...`,
//!   or the program of the game where its number is not known.
//! - EA is not asked what the person owns: its terms allow that to no other program. Owned games
//!   come from GOG Galaxy's database, see `galaxy_library`.
use super::*;
use bohca_core::t;
use bohca_platform_windows::EaInstall;
use std::collections::BTreeMap;

pub struct Ea {
    pub installs: Option<Vec<EaInstall>>,
}

impl Ea {
    pub fn system() -> Self {
        Self { installs: None }
    }
}

impl Connector for Ea {
    fn source(&self) -> Source {
        Source::Ea
    }

    fn capabilities(&self) -> Capabilities {
        capabilities(self.source())
    }

    fn discover(&self, cancel: &AtomicBool) -> Result<Snapshot> {
        check_cancel(cancel)?;
        let installs = match &self.installs {
            Some(list) => list.clone(),
            None => bohca_platform_windows::ea_installs()?,
        };
        let mut snapshot = Snapshot {
            source: Source::Ea,
            scope: SnapshotScope::Local,
            games: vec![],
            complete: true,
            warnings: vec![],
        };

        let mut seen = HashSet::new();
        for item in installs {
            check_cancel(cancel)?;
            let id = item.id.trim().to_owned();
            if id.is_empty() || !seen.insert(id.clone()) {
                continue;
            }
            let title = item
                .title
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| t!("connectors.ea_app_game", id = id));

            if !item.path.is_dir() {
                snapshot.complete = false;
                snapshot.warnings.push(t!(
                    "connectors.ea_install_folder_missing_for",
                    id = id,
                    path = item.path.display()
                ));
                continue;
            }

            // Without its number the EA app cannot be asked for the game. Its program starts the
            // app by itself.
            let launch = if item.known {
                Some(LaunchTarget::Ea {
                    content_id: id.clone(),
                })
            } else {
                item.executable
                    .clone()
                    .map(|path| LaunchTarget::Executable {
                        path,
                        args: vec![],
                        working_dir: Some(item.path.clone()),
                        env: vec![],
                    })
            };
            if let Some(target) = &launch
                && let Err(e) = target.validate()
            {
                snapshot.complete = false;
                snapshot.warnings.push(format!("EA {id}: {e}"));
                continue;
            }

            let mut identities = BTreeMap::new();
            identities.insert("product_id".into(), id.clone());

            snapshot.games.push(DiscoveredGame {
                identities,
                source_id: id,
                title,
                install_path: Some(item.path),
                executable: item.executable,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ea_discovers_installed_games() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let game_dir = temp.path().join("ApexLegends");
        std::fs::create_dir_all(&game_dir)?;
        let exe = game_dir.join("r5apex.exe");
        std::fs::write(&exe, b"MZ")?;

        let connector = Ea {
            installs: Some(vec![EaInstall {
                id: "Origin.OFR.50.0002694".into(),
                known: true,
                title: Some("Apex Legends".into()),
                path: game_dir.clone(),
                executable: Some(exe.clone()),
            }]),
        };
        let snapshot = connector.discover(&AtomicBool::new(false))?;
        assert_eq!(snapshot.games.len(), 1);
        let g = &snapshot.games[0];
        assert_eq!(g.source_id, "Origin.OFR.50.0002694");
        assert_eq!(g.title, "Apex Legends");
        assert_eq!(g.install_path.as_deref(), Some(game_dir.as_path()));
        assert_eq!(g.executable.as_deref(), Some(exe.as_path()));
        assert_eq!(
            g.launch,
            Some(LaunchTarget::Ea {
                content_id: "Origin.OFR.50.0002694".into()
            })
        );
        assert!(!g.owned);
        Ok(())
    }

    #[test]
    fn ea_skips_missing_dir() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let missing = temp.path().join("MissingGame");

        let connector = Ea {
            installs: Some(vec![EaInstall {
                id: "Origin.OFR.50.0001234".into(),
                known: true,
                title: Some("Missing Game".into()),
                path: missing,
                executable: None,
            }]),
        };
        let snapshot = connector.discover(&AtomicBool::new(false))?;
        assert!(snapshot.games.is_empty());
        assert!(!snapshot.complete);
        Ok(())
    }
}
