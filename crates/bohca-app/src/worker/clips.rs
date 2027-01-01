//! Lets the last half minute of a running game be recorded, if the person wants that.
use super::{Database, Event, Result, Wakeup, emit, noticing, sessions::Sessions};
use bohca_clips::{News, Recorder, Running};
use bohca_core::{
    Settings,
    notices::{NewNotice, NoticeKind},
    t,
};
use bohca_platform_windows::{DataPaths, overlay::tone};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender, SyncSender},
};

pub(super) struct Clips {
    folder: PathBuf,
    recorder: Option<Recorder>,
    /// How long a clip of that recorder is.
    seconds: u32,
    tell: Sender<News>,
    told: Receiver<News>,
}

impl Clips {
    pub(super) fn new(paths: &DataPaths, events: &SyncSender<Event>, ctx: &Wakeup) -> Self {
        let (tell, told) = mpsc::channel();
        // Asks the graphics cards, which may take a moment.
        let (events, ctx) = (events.clone(), ctx.clone());
        let asked = std::thread::Builder::new()
            .name("bohca-clip-cards".into())
            .spawn(move || {
                emit(
                    &events,
                    &ctx,
                    Event::ClipsPossible(bohca_clips::possible().is_ok()),
                );
            });
        if let Err(error) = asked {
            tracing::warn!(%error, "It is unknown whether clips are possible");
        }
        Self {
            folder: paths.captures.clone(),
            recorder: None,
            seconds: 0,
            tell,
            told,
        }
    }

    /// Follows what runs now and what the settings say.
    pub(super) fn follow(&mut self, settings: &Settings, sessions: &Sessions, db: &Database) {
        if let Err(error) = self.try_to_follow(settings, sessions, db) {
            tracing::warn!(error = %format!("{error:#}"), "Clips cannot be recorded");
        }
    }

    fn try_to_follow(
        &mut self,
        settings: &Settings,
        sessions: &Sessions,
        db: &Database,
    ) -> Result<()> {
        if !settings.game_clips || !sessions.any() {
            // A clip that is being written is finished on its own.
            drop(self.recorder.take().and_then(Recorder::end));
            return Ok(());
        }
        let mut games = Vec::new();
        for (game, folders) in sessions.running() {
            if let Some(game) = db.game(&game)? {
                let title = game.title;
                games.push(Running { title, folders });
            }
        }
        if self.seconds != settings.clip_seconds {
            drop(self.recorder.take().and_then(Recorder::end));
            self.seconds = settings.clip_seconds;
        }
        if self.recorder.is_none() {
            let tell = self.tell.clone();
            let recorder = Recorder::start(self.folder.clone(), self.seconds, move |news| {
                // Heard at once, while the game covers everything else.
                tone(matches!(news, News::Saved { .. }));
                let _ = tell.send(news);
            })?;
            self.recorder = Some(recorder);
        }
        if let Some(recorder) = &self.recorder {
            recorder.games(games);
        }
        Ok(())
    }

    pub(super) fn save(&self) {
        if let Some(recorder) = &self.recorder {
            recorder.save();
        }
    }

    /// What came of the clips that were asked for.
    pub(super) fn tell(&self, db: &mut Database, events: &SyncSender<Event>, ctx: &Wakeup) {
        while let Ok(news) = self.told.try_recv() {
            let notice = match news {
                News::Saved { path, title } => {
                    tracing::info!(path = %path.display(), "A clip was saved");
                    emit(events, ctx, Event::ClipSaved);
                    NewNotice::new(NoticeKind::Clip, t!("clips.saved", title = title))
                }
                News::Failed(error) => {
                    let error = format!("{error:#}");
                    tracing::warn!(%error, "No clip was saved");
                    NewNotice::problem(t!("clips.failed", error = error))
                }
            };
            noticing::keep(db, &notice, events, ctx);
        }
    }

    /// BOHCA closes. A clip that is being written is waited for.
    pub(super) async fn end(&mut self) {
        if let Some(thread) = self.recorder.take().and_then(Recorder::end) {
            let _ = tokio::task::spawn_blocking(move || thread.join()).await;
        }
    }
}
