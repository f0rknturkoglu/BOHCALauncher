use crate::{
    News, Running,
    file::{Clip, write},
    picture::{Camera, Look, screen_card},
    ring::SECOND,
    sound::Ear,
};
use anyhow::{Context, Error, Result, anyhow};
use bohca_core::{captures::clip_filename, t};
use bohca_platform_windows::{
    overlay::{ForegroundTarget, active_anticheat, inspect_foreground, local_datetime},
    process_monitor::is_program_of,
};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread::JoinHandle,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HWND,
    Media::MediaFoundation::{MF_VERSION, MFSTARTUP_LITE, MFShutdown, MFStartup},
    System::{
        Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
        Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
    },
    UI::WindowsAndMessaging::IsWindow,
};

/// How often the window in front is looked at.
const LOOK: Duration = Duration::from_secs(1);
/// After something went wrong.
const PAUSE: Duration = Duration::from_secs(10);
/// A smaller window is a starter or a message.
const SMALLEST: (i32, i32) = (640, 360);

/// COM on this thread for as long as it lives.
pub struct Com(bool);
impl Com {
    pub fn start() -> Self {
        // SAFETY: balanced by the drop below, which only does it when this succeeded.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: `start` succeeded on this thread.
            unsafe { CoUninitialize() }
        }
    }
}

/// Media Foundation, on top of COM.
pub struct Media(#[allow(dead_code)] Com);
impl Media {
    pub fn start() -> Result<Self> {
        let com = Com::start();
        // SAFETY: balanced by the drop below.
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE)? };
        Ok(Self(com))
    }
}
impl Drop for Media {
    fn drop(&mut self) {
        // SAFETY: matches the successful start on this thread.
        let _ = unsafe { MFShutdown() };
    }
}

/// Now, on the clock of the pictures and the sound.
fn now() -> i64 {
    let (mut count, mut rate) = (0, 0);
    // SAFETY: writes to locals; these never fail on the Windows versions BOHCA runs on.
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut rate);
    }
    (i128::from(count) * i128::from(SECOND) / i128::from(rate.max(1))) as i64
}

/// Whether this PC can record without slowing games down much.
pub fn possible() -> Result<()> {
    screen_card(None).map(drop)
}

enum Wish {
    Games(Vec<Running>),
    Clip,
}

/// Records whichever of the running games is in front. Stops when it is dropped.
pub struct Recorder {
    wishes: Option<mpsc::Sender<Wish>>,
    thread: Option<JoinHandle<()>>,
}

impl Recorder {
    /// Clips of so many seconds go into `folder`; `tell` is called from other threads.
    pub fn start(
        folder: PathBuf,
        seconds: u32,
        tell: impl Fn(News) + Send + Sync + 'static,
    ) -> Result<Self> {
        let (wishes, asked) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("bohca-clips".into())
            .spawn(move || {
                let mut work = Work {
                    folder,
                    length: i64::from(seconds.clamp(5, 600)) * SECOND,
                    tell: Arc::new(tell),
                    games: Vec::new(),
                    film: None,
                    trouble: None,
                    writers: Vec::new(),
                };
                match Media::start() {
                    Ok(_media) => {
                        work.run(&asked);
                        // Everything of Media Foundation goes before it does.
                        work.film = None;
                        for writer in work.writers {
                            let _ = writer.join();
                        }
                    }
                    Err(error) => (work.tell)(News::Failed(error)),
                }
            })?;
        Ok(Self {
            wishes: Some(wishes),
            thread: Some(thread),
        })
    }

    /// The games that run now.
    pub fn games(&self, games: Vec<Running>) {
        self.wish(Wish::Games(games));
    }

    pub fn save(&self) {
        self.wish(Wish::Clip);
    }

    fn wish(&self, wish: Wish) {
        if let Some(wishes) = &self.wishes {
            let _ = wishes.send(wish);
        }
    }

    /// Ends the recording. A clip that is being written is finished by the thread, which the
    /// caller may wait for.
    pub fn end(mut self) -> Option<JoinHandle<()>> {
        self.wishes = None;
        self.thread.take()
    }
}

struct Film {
    window: isize,
    title: String,
    camera: Camera,
    ear: Option<Ear>,
}

struct Work {
    folder: PathBuf,
    length: i64,
    tell: Arc<dyn Fn(News) + Send + Sync>,
    games: Vec<Running>,
    film: Option<Film>,
    /// Why nothing is recorded, and when that was found out.
    trouble: Option<(Instant, Error)>,
    writers: Vec<JoinHandle<()>>,
}

impl Work {
    fn run(&mut self, asked: &mpsc::Receiver<Wish>) {
        let mut looked: Option<Instant> = None;
        loop {
            let wait = if self.film.is_some() {
                Duration::ZERO
            } else {
                Duration::from_millis(250)
            };
            match asked.recv_timeout(wait) {
                Ok(Wish::Games(games)) => {
                    let goes_on = |film: &Film| games.iter().any(|g| g.title == film.title);
                    self.film.take_if(|film| !goes_on(film));
                    self.games = games;
                    self.trouble = None;
                }
                Ok(Wish::Clip) => self.clip(),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
            if looked.is_none_or(|at| at.elapsed() >= LOOK) {
                looked = Some(Instant::now());
                self.look_around();
            }
            let Some(film) = &mut self.film else { continue };
            match film.camera.look() {
                Ok(Look::Fine) => {}
                // The next look around begins anew with the new size.
                Ok(Look::Changed) => self.film = None,
                Err(error) => {
                    self.film = None;
                    self.failed(error);
                }
            }
        }
    }

    fn failed(&mut self, error: Error) {
        let text = format!("{error:#}");
        if (self.trouble.as_ref()).is_none_or(|(_, before)| format!("{before:#}") != text) {
            tracing::warn!(error = %text, "The game is not being recorded");
        }
        self.trouble = Some((Instant::now(), error));
    }

    /// Begins with the game in front, or goes over to it.
    fn look_around(&mut self) {
        self.writers.retain(|writer| !writer.is_finished());
        // SAFETY: only asks whether the window still exists.
        let gone = |film: &Film| !unsafe { IsWindow(Some(HWND(film.window as _))) }.as_bool();
        self.film.take_if(|film| gone(film));
        if self.games.is_empty()
            || (self.trouble.as_ref()).is_some_and(|(at, _)| at.elapsed() < PAUSE)
        {
            return;
        }
        let front = inspect_foreground();
        if (self.film.as_ref()).is_some_and(|film| film.window == front.hwnd) {
            return;
        }
        let (_, _, width, height) = front.window_rect;
        if width < SMALLEST.0 || height < SMALLEST.1 {
            return;
        }
        let Some(game) = (self.games.iter()).find(|g| is_program_of(front.pid, &g.folders)) else {
            return;
        };
        let game = game.clone();
        // The old one first: two encoders at once would only take time from the game.
        self.film = None;
        match begin(&front, game, self.length, &self.folder) {
            Ok(film) => {
                tracing::info!(size = ?film.camera.size(), "Recording the game for clips");
                self.trouble = None;
                self.film = Some(film);
            }
            Err(error) => self.failed(error),
        }
    }

    fn clip(&mut self) {
        let Some(film) = &self.film else {
            let error = match self.trouble.take() {
                Some((at, error)) => {
                    let text = format!("{error:#}");
                    self.trouble = Some((at, error));
                    anyhow!(text)
                }
                None => anyhow!(t!("clips.nothing_yet")),
            };
            (self.tell)(News::Failed(error));
            return;
        };
        let clip = Clip {
            size: film.camera.size(),
            header: film.camera.header(),
            pictures: film.camera.pictures.clip(),
            sounds: film.ear.as_ref().map(Ear::clip).unwrap_or_default(),
            ends: now(),
            length: self.length,
        };
        let title = film.title.clone();
        let path = self.folder.join(clip_filename(&title, local_datetime()));
        let tell = self.tell.clone();
        // The recording goes on meanwhile.
        let writer = std::thread::Builder::new()
            .name("bohca-clip-file".into())
            .spawn(move || {
                let written = Media::start().and_then(|_media| write(&clip, &path));
                tell(match written {
                    Ok(()) => News::Saved { path, title },
                    Err(error) => News::Failed(error),
                });
            });
        match writer {
            Ok(writer) => self.writers.push(writer),
            Err(error) => (self.tell)(News::Failed(error.into())),
        }
    }
}

fn begin(front: &ForegroundTarget, game: Running, length: i64, folder: &Path) -> Result<Film> {
    if front.exclusive_fullscreen {
        return Err(anyhow!(t!("clips.full_screen")));
    }
    if let Some(name) = active_anticheat(&game.folders) {
        return Err(anyhow!(t!("clips.anticheat", name = name)));
    }
    let camera = Camera::new(HWND(front.hwnd as _), length, folder).context("camera")?;
    let ear = Ear::new(front.pid, length)
        .inspect_err(|error| tracing::warn!(%error, "A clip will have no sound"))
        .ok();
    Ok(Film {
        window: front.hwnd,
        title: game.title,
        camera,
        ear,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `BOHCA_CLIP_GAME` names the folder of a running game, `BOHCA_CLIP_FOLDER` where its
    /// clips go. The game has to be in front for as long as this takes.
    #[test]
    #[ignore = "records a game that runs in front"]
    fn a_running_game_gives_clips() -> Result<()> {
        let (game, folder) = (
            std::env::var("BOHCA_CLIP_GAME")?,
            std::env::var("BOHCA_CLIP_FOLDER")?,
        );
        let seconds = std::env::var("BOHCA_CLIP_SECONDS")?.parse()?;
        let (tell, told) = mpsc::channel();
        let recorder = Recorder::start(folder.into(), 30, move |news| {
            let _ = tell.send(news);
        })?;
        recorder.save();
        assert!(matches!(
            told.recv_timeout(Duration::from_secs(5))?,
            News::Failed(_)
        ));
        recorder.games(vec![Running {
            title: "Some Game".into(),
            folders: vec![game.into()],
        }]);
        std::thread::sleep(Duration::from_secs(seconds));
        recorder.save();
        let asked = Instant::now();
        // It ends at once, and the clip is written all the same.
        if let Some(thread) = recorder.end() {
            assert!(thread.join().is_ok());
        }
        match told.recv_timeout(Duration::from_secs(5))? {
            News::Saved { path, title } => {
                println!("{} after {:?}", path.display(), asked.elapsed());
                assert_eq!(title, "Some Game");
                assert!(std::fs::metadata(path)?.len() > 100_000);
                Ok(())
            }
            News::Failed(error) => Err(error),
        }
    }
}
