//! Riot, HoYoPlay and the Minecraft Launcher: what is installed, from what they wrote down on
//! this PC. Each of their games is started through its own program.
use super::*;
use bohca_platform_windows::other_launchers::{OtherInstall, Start, other_installs};

pub struct Others {
    pub installs: Option<Vec<OtherInstall>>,
}

impl Others {
    pub fn system() -> Self {
        Self { installs: None }
    }
}

impl Connector for Others {
    fn source(&self) -> Source {
        Source::Others
    }

    fn capabilities(&self) -> Capabilities {
        capabilities(self.source())
    }

    fn discover(&self, cancel: &AtomicBool) -> Result<Snapshot> {
        check_cancel(cancel)?;
        let installs = self.installs.clone().unwrap_or_else(other_installs);
        let games = installs.into_iter().map(|game| DiscoveredGame {
            identities: Default::default(),
            source_id: game.id,
            title: game.title,
            launch: Some(match game.start {
                Start::Program(path, args) => LaunchTarget::Executable {
                    working_dir: path.parent().map(Into::into),
                    path,
                    args,
                    env: vec![],
                },
                Start::App(aumid) => LaunchTarget::WindowsApp { aumid },
            }),
            install_path: Some(game.path),
            executable: game.executable,
            owned: false,
            subscription: false,
            imported_playtime_seconds: None,
        });
        Ok(Snapshot {
            source: Source::Others,
            scope: SnapshotScope::Local,
            games: games.collect(),
            complete: true,
            warnings: vec![],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_are_started_through_their_own_programs() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let client = temp.path().join("RiotClientServices.exe");
        let game = |id: &str, start| OtherInstall {
            id: id.into(),
            title: id.into(),
            path: temp.path().into(),
            executable: None,
            start,
        };
        let others = Others {
            installs: Some(vec![
                game(
                    "riot:valorant.live",
                    Start::Program(client, vec!["--launch-product=valorant".into()]),
                ),
                game("minecraft:java", Start::App("A_b!Minecraft".into())),
            ]),
        };
        let found = others.discover(&AtomicBool::new(false))?;
        assert!(found.complete && found.games.iter().all(|game| !game.owned));
        for game in &found.games {
            game.launch.as_ref().context("no start")?.validate()?;
        }
        Ok(())
    }
}
