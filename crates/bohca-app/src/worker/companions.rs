//! Opens the programs that go with a game and asks them to close after it.
use super::{HashMap, JoinSet, Settings, Task};
use bohca_core::{companions::Companion, t};
use bohca_platform_windows::beside::{Beside, open};
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Companions {
    playing: BTreeSet<String>,
    /// Those that BOHCA opened itself, by their ids. Others are not touched.
    opened: HashMap<String, Beside>,
}

/// What became of opening one. Nothing was opened if it ran already.
pub(super) struct Opened {
    id: String,
    name: String,
    result: anyhow::Result<Option<Beside>>,
}

impl Companions {
    /// `playing` is what ran before BOHCA was opened: whoever closed a program meanwhile does not
    /// want it again.
    pub(super) fn new(playing: impl IntoIterator<Item = String>) -> Self {
        Self {
            playing: playing.into_iter().collect(),
            opened: HashMap::new(),
        }
    }

    /// Follows which games run.
    pub(super) fn follow(
        &mut self,
        settings: &Settings,
        playing: &[String],
        tasks: &mut JoinSet<Task>,
    ) {
        let now: BTreeSet<String> = playing.iter().cloned().collect();
        let new: Vec<&String> = now.difference(&self.playing).collect();
        for companion in wanted(settings, new.into_iter()) {
            if self.opened.contains_key(&companion.id) {
                continue;
            }
            let Companion {
                id,
                name,
                program,
                arguments,
                ..
            } = companion.clone();
            tasks.spawn_blocking(move || {
                Task::Companion(Opened {
                    id,
                    name,
                    result: open(&program, &arguments),
                })
            });
        }
        self.playing = now;
        self.close_unwanted(settings);
    }

    pub(super) fn opened(&mut self, opened: Opened, settings: &Settings) -> anyhow::Result<()> {
        let Opened { id, name, result } = opened;
        match result {
            Ok(Some(beside)) => {
                self.opened.insert(id, beside);
                // The game may be over already.
                self.close_unwanted(settings);
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(error) => anyhow::bail!(t!(
                "companions.did_not_open",
                name = name,
                error = format!("{error:#}")
            )),
        }
    }

    fn close_unwanted(&mut self, settings: &Settings) {
        let wanted: BTreeSet<&str> = wanted(settings, self.playing.iter())
            .map(|companion| companion.id.as_str())
            .collect();
        let over: Vec<String> = (self.opened.keys())
            .filter(|id| !wanted.contains(id.as_str()))
            .cloned()
            .collect();
        for id in over {
            let closes = (settings.companions.iter()).any(|c| c.id == id && c.close_after);
            if let Some(beside) = self.opened.remove(&id).filter(|_| closes) {
                tokio::task::spawn_blocking(move || beside.ask_to_close());
            }
        }
    }
}

/// Those that go with one of the games.
fn wanted<'a>(
    settings: &'a Settings,
    games: impl Iterator<Item = &'a String> + Clone,
) -> impl Iterator<Item = &'a Companion> {
    (settings.companions.iter())
        .filter(move |companion| games.clone().any(|game| companion.goes_with(game)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::{Context, Result};
    use std::path::Path;

    fn companion(id: &str, program: &Path, game: &str) -> Companion {
        Companion {
            id: id.into(),
            name: id.into(),
            program: program.into(),
            arguments: "-n 2 127.0.0.1".into(),
            close_after: true,
            every_game: false,
            games: [game.to_owned()].into(),
        }
    }

    #[tokio::test]
    async fn a_program_comes_with_its_game_and_is_let_go_after_it() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let program = folder.path().join("beside.exe");
        let windows = std::env::var("SystemRoot")?;
        std::fs::copy(format!(r"{windows}\System32\ping.exe"), &program)?;
        let settings = Settings {
            companions: vec![
                companion("with-a", &program, "a"),
                companion("with-b", &folder.path().join("gone.exe"), "b"),
            ],
            ..Settings::default()
        };
        let mut tasks = JoinSet::new();
        let games = |names: &[&str]| names.iter().map(|&n| n.to_owned()).collect::<Vec<_>>();
        // It ran before BOHCA did.
        let mut companions = Companions::new(["old".to_owned()]);
        companions.follow(&settings, &games(&["old"]), &mut tasks);
        assert!(tasks.is_empty());
        companions.follow(&settings, &games(&["old", "a"]), &mut tasks);
        assert_eq!(tasks.len(), 1);
        let Task::Companion(opened) = tasks.join_next().await.context("No task")?? else {
            anyhow::bail!("Another task came back");
        };
        companions.opened(opened, &settings)?;
        assert!(companions.opened.contains_key("with-a"));
        // Another game does not open it again, and the end of that one does not close it.
        companions.follow(&settings, &games(&["a"]), &mut tasks);
        assert!(tasks.is_empty() && companions.opened.len() == 1);
        companions.follow(&settings, &[], &mut tasks);
        assert!(companions.opened.is_empty());
        companions.follow(&settings, &games(&["b"]), &mut tasks);
        let Task::Companion(opened) = tasks.join_next().await.context("No task")?? else {
            anyhow::bail!("Another task came back");
        };
        assert!(companions.opened(opened, &settings).is_err());
        Ok(())
    }
}
