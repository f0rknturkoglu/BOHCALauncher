//! Rockstar Games Launcher local installation discovery.
//!
//! Honest capability boundary:
//! - Discovers locally installed games from Windows registry:
//!   `HKLM\SOFTWARE\Rockstar Games` and `SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall` entries.
//! - Launch target is `LaunchTarget::Rockstar { title_id }` started with Rockstar's launcher,
//!   which is told the folder of the game.
//! - Live Rockstar account ownership is not claimed; discovery is local installation only.
use super::*;
use bohca_core::t;
use bohca_platform_windows::RockstarInstall;
use std::collections::BTreeMap;

pub struct Rockstar {
    pub installs: Option<Vec<RockstarInstall>>,
}

impl Rockstar {
    pub fn system() -> Self {
        Self { installs: None }
    }
}

impl Connector for Rockstar {
    fn source(&self) -> Source {
        Source::Rockstar
    }

    fn capabilities(&self) -> Capabilities {
        capabilities(self.source())
    }

    fn discover(&self, cancel: &AtomicBool) -> Result<Snapshot> {
        check_cancel(cancel)?;
        let installs = match &self.installs {
            Some(list) => list.clone(),
            None => bohca_platform_windows::rockstar_installs()?,
        };
        let mut snapshot = Snapshot {
            source: Source::Rockstar,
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
                .unwrap_or_else(|| t!("connectors.rockstar_game", id = id));

            if !item.path.is_dir() {
                snapshot.complete = false;
                snapshot.warnings.push(t!(
                    "connectors.rockstar_install_folder_missing_for",
                    id = id,
                    path = item.path.display()
                ));
                continue;
            }

            let launch = Some(LaunchTarget::Rockstar {
                title_id: id.clone(),
            });
            if let Some(target) = &launch
                && let Err(e) = target.validate()
            {
                snapshot.complete = false;
                snapshot.warnings.push(format!("Rockstar {id}: {e}"));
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
    fn rockstar_discovers_installed_games() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let game_dir = temp.path().join("Grand Theft Auto V");
        std::fs::create_dir_all(&game_dir)?;
        let exe = game_dir.join("GTA5.exe");
        std::fs::write(&exe, b"MZ")?;

        let connector = Rockstar {
            installs: Some(vec![RockstarInstall {
                id: "GTAV".into(),
                title: Some("Grand Theft Auto V".into()),
                path: game_dir.clone(),
                executable: Some(exe.clone()),
            }]),
        };
        let snapshot = connector.discover(&AtomicBool::new(false))?;
        assert_eq!(snapshot.games.len(), 1);
        let g = &snapshot.games[0];
        assert_eq!(g.source_id, "GTAV");
        assert_eq!(g.title, "Grand Theft Auto V");
        assert_eq!(g.install_path.as_deref(), Some(game_dir.as_path()));
        assert_eq!(g.executable.as_deref(), Some(exe.as_path()));
        assert_eq!(
            g.launch,
            Some(LaunchTarget::Rockstar {
                title_id: "GTAV".into()
            })
        );
        assert!(!g.owned);
        Ok(())
    }

    #[test]
    fn rockstar_skips_missing_dir() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let missing = temp.path().join("MissingGame");

        let connector = Rockstar {
            installs: Some(vec![RockstarInstall {
                id: "RDR2".into(),
                title: Some("Red Dead Redemption 2".into()),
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
