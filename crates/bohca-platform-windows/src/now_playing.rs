//! The song that plays in whatever program plays it. Windows knows it from every program that
//! answers to the media keys, so none of them has to be known here.
use anyhow::Result;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Song {
    pub title: String,
    /// Empty if the program does not tell it.
    pub artist: String,
    pub playing: bool,
    /// What the program lets others do.
    pub can_toggle: bool,
    pub can_go_on: bool,
    pub can_go_back: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// Pauses, or plays on.
    Toggle,
    Next,
    Previous,
}

/// `None` when nothing is played or paused anywhere. Takes a moment.
pub(crate) fn read() -> Result<Option<Song>> {
    system::read()
}

pub(crate) fn ask(wish: Wish) -> Result<()> {
    system::ask(wish)
}

/// Titles come from other programs and from web pages.
fn tidy(text: &str) -> String {
    const MOST: usize = 200;
    (text.split_whitespace().collect::<Vec<_>>().join(" "))
        .chars()
        .filter(|c| !c.is_control())
        .take(MOST)
        .collect()
}

#[cfg(windows)]
mod system {
    use super::{Result, Song, Wish, tidy};
    use anyhow::{Context, ensure};
    use std::time::{Duration, Instant};
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };

    /// The answer comes from another program, which may hang.
    const PATIENCE: Duration = Duration::from_millis(1500);

    /// Waits for what Windows calls an operation, but not for ever.
    macro_rules! answer {
        ($operation:expr) => {{
            let operation = $operation?;
            let asked = Instant::now();
            // 0 means that it is not done yet.
            while operation.Status()?.0 == 0 {
                if asked.elapsed() > PATIENCE {
                    let _ = operation.Cancel();
                    anyhow::bail!("the program that plays music does not answer");
                }
                std::thread::sleep(Duration::from_millis(3));
            }
            operation.GetResults()
        }};
    }

    /// The one that the media keys of the keyboard are for.
    fn session() -> Result<Option<Session>> {
        let manager = answer!(Manager::RequestAsync())?;
        // Windows answers with an error when there is none.
        Ok(manager.GetCurrentSession().ok())
    }

    pub(super) fn read() -> Result<Option<Song>> {
        let Some(session) = session()? else {
            return Ok(None);
        };
        let state = session.GetPlaybackInfo()?;
        let status = state.PlaybackStatus()?;
        if ![Status::Playing, Status::Paused, Status::Changing].contains(&status) {
            return Ok(None);
        }
        let about = answer!(session.TryGetMediaPropertiesAsync())?;
        let title = tidy(&about.Title()?.to_string_lossy());
        if title.is_empty() {
            return Ok(None);
        }
        let may = state.Controls()?;
        let playing = status != Status::Paused;
        Ok(Some(Song {
            title,
            artist: tidy(&about.Artist()?.to_string_lossy()),
            playing,
            can_toggle: may.IsPlayPauseToggleEnabled().unwrap_or(false)
                || if playing {
                    may.IsPauseEnabled().unwrap_or(false)
                } else {
                    may.IsPlayEnabled().unwrap_or(false)
                },
            can_go_on: may.IsNextEnabled().unwrap_or(false),
            can_go_back: may.IsPreviousEnabled().unwrap_or(false),
        }))
    }

    pub(super) fn ask(wish: Wish) -> Result<()> {
        let session = session()?.context("nothing plays")?;
        let done = match wish {
            Wish::Toggle if session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing => {
                answer!(session.TryPauseAsync())?
            }
            Wish::Toggle => answer!(session.TryPlayAsync())?,
            Wish::Next => answer!(session.TrySkipNextAsync())?,
            Wish::Previous => answer!(session.TrySkipPreviousAsync())?,
        };
        ensure!(done, "the program that plays music refused");
        Ok(())
    }
}

#[cfg(not(windows))]
mod system {
    use super::{Result, Song, Wish};
    pub(super) fn read() -> Result<Option<Song>> {
        Ok(None)
    }
    pub(super) fn ask(_: Wish) -> Result<()> {
        anyhow::bail!("not on this system")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_of_other_programs_fit_on_one_line() {
        assert_eq!(tidy("  A\n  song\t\u{7}of  mine "), "A song of mine");
        assert_eq!(tidy(&"x".repeat(5000)).len(), 200);
        assert_eq!(tidy(" \n "), "");
    }

    /// Only reads; what plays is left alone. `cargo test -p bohca-platform-windows -- --ignored
    /// --nocapture what_plays_now`
    #[test]
    #[ignore = "depends on what plays on this PC"]
    fn what_plays_now() -> Result<()> {
        for _ in 0..3 {
            let asked = std::time::Instant::now();
            let song = read()?;
            println!(
                "{:?}: {}",
                asked.elapsed(),
                song.map_or("nothing".into(), |song| format!(
                    "{} letters, playing {}, {} {} {}",
                    song.title.chars().count(),
                    song.playing,
                    song.can_go_back,
                    song.can_toggle,
                    song.can_go_on
                ))
            );
        }
        Ok(())
    }
}
