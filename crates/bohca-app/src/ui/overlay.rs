//! BOHCA's own floating window over windowed and borderless games.
//!
//! Only exists while open: when closed, no hidden window, no timer and no audio handle remain.
use crate::{
    ui::{
        BohcaApp, DismissOverlay, FocusNext, FocusPrev,
        assets::Icon,
        cards::format_playtime,
        components::{
            btn_compact, btn_danger, btn_icon, btn_primary_md, btn_standard, icon_svg, pill,
            progress_bar, segment, segmented, surface_elevated, text_input::TextInput,
        },
        reach::{Reach, ring_around},
        state::format_relative_time,
        theme::{
            RADIUS_CONTROL, RADIUS_MD, RADIUS_SM, RADIUS_SURFACE, SPACE_1, SPACE_2, SPACE_3,
            SPACE_4, TEXT_BASE, TEXT_MD, TEXT_SM, TEXT_XS, ThemeTokens, font_family,
        },
    },
    worker::{Command, OverlayPrepared},
};
use bohca_core::{
    OverlayHotkey,
    achievements::{Achievement, AchievementSet},
    edits::{Change, Edit},
    frames::GameRate,
    i18n::{decimal, text},
    panel::{PadAct, PadKey, PanelPart},
    t,
};
use bohca_platform_windows::{
    GamepadAction, NavDirection,
    couch::{Console, Reply, Request, Sounding, Volume, local_time},
    now_playing::{Song, Wish},
};
use gpui::{
    AnyElement, App, Bounds, Context, Entity, FocusHandle, Focusable, FontWeight, KeyDownEvent,
    KeyUpEvent, Keystroke, MouseButton, PlatformInput, Role, ScrollHandle, SharedString, Task,
    WeakEntity, Window, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div,
    prelude::*, px, size,
};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{atomic::Ordering, mpsc},
    time::{Duration, Instant},
};

/// How long answers of other programs are looked for more often than once a second.
const HURRY: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum OverlayTab {
    #[default]
    Achievements,
    Notes,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum AchievementFilter {
    #[default]
    All,
    Unlocked,
    Locked,
}

pub(super) struct OverlayInit {
    pub main: WeakEntity<BohcaApp>,
    pub game_id: String,
    pub title: String,
    pub source_name: String,
    pub preview: bool,
    pub total_before_session: i64,
    pub session_base: i64,
    /// The time is not counted for now.
    pub paused: bool,
    pub idle_seconds: i64,
    pub sets: Vec<AchievementSet>,
    pub notes: String,
    pub hotkey: OverlayHotkey,
    pub game_hwnd: isize,
    /// The file of the program in front, as the volume mixer knows it.
    pub program: Option<String>,
    pub rate: Option<GameRate>,
    pub heat: Option<f32>,
    pub capture_rect: (i32, i32, i32, i32),
    pub reduce_motion: bool,
    pub hides: Vec<PanelPart>,
}

pub(super) struct GameOverlay {
    focus_handle: FocusHandle,
    main: WeakEntity<BohcaApp>,
    overlay_hwnd: isize,
    game_hwnd: isize,
    capture_rect: (i32, i32, i32, i32),
    game_id: String,
    title: String,
    source_name: String,
    preview: bool,
    hotkey: OverlayHotkey,
    total_before_session: i64,
    rate: Option<GameRate>,
    heat: Option<f32>,
    session_base: i64,
    paused: bool,
    idle_seconds: i64,
    opened_at: Instant,
    clock: (u16, u16),
    reduce_motion: bool,
    tab: OverlayTab,
    sets: Vec<AchievementSet>,
    copy: usize,
    filter: AchievementFilter,
    revealed: HashSet<String>,
    achievements_scroll: ScrollHandle,
    notes_input: Entity<TextInput>,
    notes_saved_text: String,
    notes_status: Option<String>,
    console: Option<Console>,
    replies: mpsc::Receiver<Reply>,
    volume: Option<Volume>,
    program: Option<String>,
    /// What else plays sound; nothing while its list is closed.
    mixer: Option<Vec<Sounding>>,
    hides: Vec<PanelPart>,
    song: Option<Song>,
    /// An answer about the song is on its way.
    song_asked: bool,
    /// When the person last wanted something.
    wished: Instant,
    /// Scroll to what the keyboard is on, at most this many times.
    follow: u8,
    capturing: bool,
    shot_status: Option<(bool, String)>,
    returning_to_bohca: bool,
    closing: bool,
    _tick: Task<()>,
}

impl Drop for GameOverlay {
    fn drop(&mut self) {
        self.console = None;
    }
}

impl Focusable for GameOverlay {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

fn format_session(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let secs = seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

fn achievement_when(achievement: &Achievement) -> SharedString {
    match (achievement.unlocked, achievement.unlocked_at) {
        (true, Some(at)) => format_relative_time(at).into(),
        (true, None) => t!("achievements.unlocked").into(),
        (false, _) => t!("achievements.locked").into(),
    }
}

impl GameOverlay {
    fn new(init: OverlayInit, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let overlay_hwnd = match raw_window_handle::HasWindowHandle::window_handle(window)
            .map(|handle| handle.as_raw())
        {
            Ok(raw_window_handle::RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
            _ => 0,
        };
        let (tx, rx) = mpsc::channel();
        let console = Console::open(move |reply| {
            let _ = tx.send(reply);
        })
        .ok();
        if let Some(console) = &console {
            console.ask(Request::ReadVolume);
        }

        let initial_notes = init.notes.trim().to_owned();
        let notes_input = cx.new(|cx| {
            TextInput::new(cx, "overlay.notes_placeholder")
                .multiline(true, 10)
                .with_text(init.notes)
        });
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let weak_close = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            let _ = weak_close.update(cx, |this, cx| {
                this.finish_closing(true, true, cx);
            });
            true
        });

        let tick = cx.spawn(async move |this, cx| {
            loop {
                let Ok(hurry) = this.update(cx, |overlay, cx| {
                    overlay.clock = local_time();
                    overlay.drain_replies();
                    overlay.read_mixer();
                    overlay.read_song();
                    cx.notify();
                    overlay.wished.elapsed() < HURRY
                }) else {
                    break;
                };
                let pause = if hurry { 150 } else { 1000 };
                cx.background_executor()
                    .timer(Duration::from_millis(pause))
                    .await;
            }
        });

        Self {
            focus_handle,
            main: init.main,
            overlay_hwnd,
            game_hwnd: init.game_hwnd,
            capture_rect: init.capture_rect,
            game_id: init.game_id,
            title: init.title,
            source_name: init.source_name,
            preview: init.preview,
            hotkey: init.hotkey,
            total_before_session: init.total_before_session,
            rate: init.rate,
            heat: init.heat,
            session_base: init.session_base,
            paused: init.paused,
            idle_seconds: init.idle_seconds,
            opened_at: Instant::now(),
            clock: local_time(),
            reduce_motion: init.reduce_motion,
            tab: if init.hides.contains(&PanelPart::Achievements) {
                OverlayTab::Notes
            } else {
                OverlayTab::Achievements
            },
            hides: init.hides,
            song: None,
            song_asked: false,
            wished: Instant::now(),
            follow: 0,
            sets: init.sets,
            copy: 0,
            filter: AchievementFilter::All,
            revealed: HashSet::new(),
            achievements_scroll: ScrollHandle::new(),
            notes_input,
            notes_saved_text: initial_notes,
            notes_status: None,
            console,
            replies: rx,
            volume: None,
            program: init.program,
            mixer: None,
            capturing: false,
            shot_status: None,
            returning_to_bohca: false,
            closing: false,
            _tick: tick,
        }
    }

    pub(super) fn hwnd(&self) -> isize {
        self.overlay_hwnd
    }

    fn drain_replies(&mut self) {
        while let Ok(reply) = self.replies.try_recv() {
            match reply {
                Reply::Volume(volume) => self.volume = volume,
                Reply::Programs(mut programs) => {
                    // The game comes first.
                    programs.sort_by_key(|program| Some(&program.path) != self.program.as_ref());
                    if self.mixer.is_some() {
                        self.mixer = Some(programs);
                    }
                }
                Reply::Song(song) => {
                    self.song = song;
                    self.song_asked = false;
                }
                Reply::Around(_) => {}
                Reply::Failed(error) => {
                    tracing::warn!(error = %error, "A request of the in-game panel failed");
                }
            }
        }
    }

    fn live_session_seconds(&self) -> i64 {
        if self.preview || self.paused {
            self.session_base
        } else {
            self.session_base + self.opened_at.elapsed().as_secs() as i64
        }
    }

    fn take_dirty_notes(
        &mut self,
        force: bool,
        cx: &mut Context<Self>,
    ) -> Option<(String, String)> {
        let text = self.notes_input.read(cx).text().trim().to_owned();
        if !force && text == self.notes_saved_text {
            return None;
        }
        self.notes_saved_text = text.clone();
        Some((self.game_id.clone(), text))
    }

    fn save_notes(&mut self, force: bool, cx: &mut Context<Self>) {
        let Some((game_id, text)) = self.take_dirty_notes(force, cx) else {
            return;
        };
        let _ = self.main.update(cx, |app, cx| {
            app.send(Command::Edit {
                changes: vec![Change {
                    games: vec![game_id],
                    edit: Edit::Notes(text),
                }],
                step: crate::worker::EditStep::New,
            });
            cx.notify();
        });
        self.notes_status = Some(t!("overlay.notes_saved").into());
        cx.notify();
    }

    fn set_volume(&mut self, volume: Volume, cx: &mut Context<Self>) {
        self.volume = Some(volume);
        if let Some(console) = &self.console {
            console.ask(Request::SetVolume(volume));
        }
        cx.notify();
    }

    /// A program may start or stop playing sound at any time.
    fn read_mixer(&self) {
        if self.mixer.is_some()
            && let Some(console) = &self.console
        {
            console.ask(Request::ReadPrograms);
        }
    }

    fn shows(&self, part: PanelPart) -> bool {
        !self.hides.contains(&part)
    }

    fn read_song(&mut self) {
        if self.shows(PanelPart::Song)
            && !self.song_asked
            && let Some(console) = &self.console
        {
            console.ask(Request::ReadSong);
            self.song_asked = true;
        }
    }

    fn wish(&mut self, wish: Wish, cx: &mut Context<Self>) {
        if let Some(console) = &self.console {
            console.ask(Request::Song(wish));
        }
        if let Some(song) = self.song.as_mut().filter(|_| wish == Wish::Toggle) {
            song.playing = !song.playing;
        }
        self.wished = Instant::now();
        cx.notify();
    }

    fn show_tab(&mut self, tab: OverlayTab, cx: &mut Context<Self>) {
        let part = match tab {
            OverlayTab::Achievements => PanelPart::Achievements,
            OverlayTab::Notes => PanelPart::Notes,
        };
        if self.tab == tab || !self.shows(part) {
            return;
        }
        self.save_notes(false, cx);
        self.notes_status = None;
        self.tab = tab;
        cx.notify();
    }

    /// The controller uses the panel as the keyboard does: a direction goes from one button to
    /// the next, and the lower one presses it.
    pub(super) fn on_pad(
        &mut self,
        action: GamepadAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Otherwise it is meant for the game beside it.
        if !window.is_window_active() || self.capturing {
            return;
        }
        let key = match action {
            GamepadAction::Navigate(NavDirection::Down | NavDirection::Right) => "tab",
            GamepadAction::Navigate(NavDirection::Up | NavDirection::Left) => "shift-tab",
            GamepadAction::Select => "enter",
            GamepadAction::Back => return self.close_panel(window, cx),
            GamepadAction::PrevTab => return self.show_tab(OverlayTab::Achievements, cx),
            GamepadAction::NextTab => return self.show_tab(OverlayTab::Notes, cx),
            GamepadAction::PrevPage | GamepadAction::NextPage => {
                let down = action == GamepadAction::NextPage;
                let by = self.achievements_scroll.bounds().size.height * 0.8;
                let mut to = self.achievements_scroll.offset();
                let most = self.achievements_scroll.max_offset().y;
                to.y = (to.y + if down { -by } else { by }).clamp(-most, px(0.0));
                self.achievements_scroll.set_offset(to);
                return cx.notify();
            }
            _ => return,
        };
        let Ok(keystroke) = Keystroke::parse(key) else {
            return;
        };
        // The answer to the key changes this panel, which is in use until then.
        window.defer(cx, move |window, cx| {
            let down = KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            };
            window.dispatch_event(PlatformInput::KeyDown(down), cx);
            window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
        });
    }

    fn set_program_volume(&mut self, path: &str, volume: Volume, cx: &mut Context<Self>) {
        for program in self.mixer.iter_mut().flatten() {
            if program.path == path {
                program.volume = volume;
            }
        }
        if let Some(console) = &self.console {
            console.ask(Request::SetProgram(path.to_owned(), volume));
        }
        cx.notify();
    }

    pub(super) fn set_paused(&mut self, paused: bool, cx: &mut Context<Self>) {
        if self.paused != paused {
            self.session_base = self.live_session_seconds();
            self.opened_at = Instant::now();
            self.paused = paused;
            cx.notify();
        }
    }

    fn close_the_game(&mut self, cx: &mut Context<Self>) {
        let game = self.game_id.clone();
        let _ = (self.main).update(cx, |app, cx| app.close_running_game(&game, cx));
        cx.notify();
    }

    pub(super) fn take_screenshot(&mut self, cx: &mut Context<Self>) {
        if self.capturing {
            return;
        }
        self.capturing = true;
        self.shot_status = None;
        let hwnd = self.overlay_hwnd;
        bohca_platform_windows::hide_window(hwnd);
        let title = self.title.clone();
        let rect = self.capture_rect;
        cx.notify();

        cx.spawn(async move |this, cx| {
            // Let DWM finish removing the panel before capturing the game behind it.
            cx.background_executor()
                .timer(Duration::from_millis(160))
                .await;
            let _ = this.update(cx, |overlay, cx| {
                let _ = overlay.main.update(cx, |app, _| {
                    app.send(Command::TakeOverlayScreenshot { title, rect });
                });
            });
        })
        .detach();
    }

    pub(super) fn on_screenshot_done(
        &mut self,
        result: Result<PathBuf, String>,
        cx: &mut Context<Self>,
    ) {
        self.capturing = false;
        bohca_platform_windows::show_window(self.overlay_hwnd);
        self.shot_status = Some(match result {
            Ok(path) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                (false, t!("overlay.screenshot_saved", name = name))
            }
            Err(error) => (true, t!("overlay.screenshot_failed", error = error)),
        });
        cx.notify();
    }

    fn finish_closing(
        &mut self,
        notify_main: bool,
        restore_game_focus: bool,
        cx: &mut Context<Self>,
    ) -> Option<(String, String)> {
        if self.closing {
            return None;
        }
        self.closing = true;
        let dirty = self.take_dirty_notes(false, cx);
        self.console = None;
        let game_hwnd = self.game_hwnd;
        let return_focus = restore_game_focus && !self.preview && !self.returning_to_bohca;
        if notify_main {
            let dirty_for_main = dirty.clone();
            let _ = self.main.update(cx, |app, cx| {
                if let Some((game_id, text)) = dirty_for_main {
                    app.send(Command::Edit {
                        changes: vec![Change {
                            games: vec![game_id],
                            edit: Edit::Notes(text),
                        }],
                        step: crate::worker::EditStep::New,
                    });
                }
                app.clear_overlay_state(cx);
            });
        }
        if return_focus {
            bohca_platform_windows::overlay::restore_focus(game_hwnd);
        }
        dirty
    }

    fn close_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_closing(true, true, cx);
        window.remove_window();
    }

    fn return_to_bohca(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.returning_to_bohca = true;
        let game_id = self.game_id.clone();
        self.finish_closing(true, false, cx);
        let _ = self.main.update(cx, |app, cx| {
            app.return_from_overlay(game_id, cx);
        });
        window.remove_window();
    }

    fn render_header(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> impl IntoElement {
        let clock = format!("{:02}:{:02}", self.clock.0, self.clock.1);
        div()
            .flex()
            .flex_row()
            .items_start()
            .justify_between()
            .gap(SPACE_3)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(SPACE_2)
                            .min_w_0()
                            .when(!self.preview, |d| {
                                d.child(
                                    div()
                                        .size(px(8.0))
                                        .flex_shrink_0()
                                        .rounded_full()
                                        .bg(theme.installed_green)
                                        .when(self.reduce_motion, |dot| dot.opacity(0.9)),
                                )
                            })
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(18.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.text)
                                    .child(self.title.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap(SPACE_2)
                            .when(!self.source_name.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_size(TEXT_SM)
                                        .text_color(theme.text_muted)
                                        .child(self.source_name.clone()),
                                )
                            })
                            .when(self.preview, |d| {
                                d.child(pill(
                                    t!("overlay.preview_badge"),
                                    theme.accent_text,
                                    theme.selection_bg,
                                ))
                            })
                            .child(
                                div()
                                    .text_size(TEXT_SM)
                                    .text_color(theme.text_muted)
                                    .child(clock),
                            )
                            .child(pill(self.hotkey.label(), theme.text_muted, theme.glass)),
                    ),
            )
            .child(
                btn_icon("overlay-close", theme, Icon::Close, 32.0, false)
                    .named(t!("overlay.close"))
                    .on_click(cx.listener(|this, _, window, cx| this.close_panel(window, cx))),
            )
    }

    /// What plays in another program. Nothing when it is silent.
    fn render_song(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Option<AnyElement> {
        let song = (self.song.as_ref()).filter(|_| self.shows(PanelPart::Song))?;
        let mut buttons = div().flex().flex_row().flex_shrink_0().gap(px(2.0));
        let (toggle, name) = if song.playing {
            (Icon::Pause, t!("song.pause"))
        } else {
            (Icon::Play, t!("song.play"))
        };
        for (id, icon, name, may, wish) in [
            (
                "overlay-song-back",
                Icon::SkipBack,
                t!("song.previous"),
                song.can_go_back,
                Wish::Previous,
            ),
            (
                "overlay-song-toggle",
                toggle,
                name,
                song.can_toggle,
                Wish::Toggle,
            ),
            (
                "overlay-song-next",
                Icon::SkipForward,
                t!("song.next"),
                song.can_go_on,
                Wish::Next,
            ),
        ] {
            if may {
                buttons = buttons.child(
                    btn_icon(id, theme, icon, 30.0, false)
                        .named(name)
                        .on_click(cx.listener(move |this, _, _, cx| this.wish(wish, cx))),
                );
            }
        }
        Some(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(SPACE_2)
                .px(SPACE_3)
                .py(px(8.0))
                .rounded(RADIUS_MD)
                .bg(theme.faint_bg)
                .border_1()
                .border_color(theme.border_subtle)
                .child(icon_svg(Icon::Song, 16.0, theme.text_muted))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .text_size(TEXT_BASE)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text)
                                .child(song.title.clone()),
                        )
                        .when(!song.artist.is_empty(), |d| {
                            d.child(
                                div()
                                    .truncate()
                                    .text_size(TEXT_XS)
                                    .text_color(theme.text_muted)
                                    .child(song.artist.clone()),
                            )
                        }),
                )
                .child(buttons)
                .into_any_element(),
        )
    }

    fn render_playtime(&self, theme: &ThemeTokens) -> Option<AnyElement> {
        let session_secs = self.live_session_seconds();
        let total_mins = (self.total_before_session + session_secs) / 60;
        let total_text =
            format_playtime(total_mins).unwrap_or_else(|| format_session(session_secs));
        let idle_note = (self.idle_seconds >= 60)
            .then(|| format_playtime(self.idle_seconds / 60).unwrap_or_default());
        let tile = |label: &'static str, value: String, note: Option<String>| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.0))
                .px(SPACE_3)
                .py(px(10.0))
                .rounded(RADIUS_MD)
                .bg(theme.faint_bg)
                .border_1()
                .border_color(theme.border_subtle)
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(theme.text_muted)
                        .child(label),
                )
                .child(
                    div()
                        .text_size(TEXT_MD)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child(value),
                )
                .when_some(note.filter(|n| !n.is_empty()), |d, note| {
                    d.child(
                        div()
                            .text_size(TEXT_XS)
                            .text_color(theme.text_muted)
                            .child(note),
                    )
                })
        };
        let row = || div().flex().flex_row().gap(SPACE_2);
        let smoothness = self.shows(PanelPart::Smoothness);
        let rate = self.rate.filter(|_| smoothness).map(|rate| {
            let low = t!("frames.slowest", rate = format!("{:.0}", rate.low));
            let value = t!("frames.per_second", rate = format!("{:.0}", rate.average));
            tile(t!("frames.title"), value, Some(low))
        });
        let heat = (self.heat.filter(|_| smoothness))
            .map(|heat| tile(t!("frames.card"), format!("{heat:.0} °C"), None));
        let measured = rate.is_some() || heat.is_some();
        let time = self.shows(PanelPart::Time);
        (time || measured).then(|| {
            div()
                .flex()
                .flex_col()
                .gap(SPACE_2)
                .when(time, |d| {
                    d.child(
                        row()
                            .child(tile(
                                t!("overlay.this_session"),
                                format_session(session_secs),
                                idle_note,
                            ))
                            .child(tile(t!("overlay.total_playtime"), total_text, None)),
                    )
                })
                .when(measured, |d| d.child(row().children(rate).children(heat)))
                .into_any_element()
        })
    }

    fn render_volume(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Option<AnyElement> {
        let volume = self.volume.filter(|_| self.shows(PanelPart::Volume))?;
        let display_percent = if volume.muted { 0 } else { volume.percent };
        let bar_fraction = f32::from(display_percent) / 100.0;
        let muted = volume.muted;
        Some(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(SPACE_2)
                .px(SPACE_3)
                .py(px(8.0))
                .rounded(RADIUS_MD)
                .bg(theme.faint_bg)
                .border_1()
                .border_color(theme.border_subtle)
                .child(
                    btn_icon("overlay-mute", theme, Icon::Volume, 28.0, muted)
                        .named(if muted {
                            t!("overlay.unmute")
                        } else {
                            t!("overlay.mute")
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_volume(
                                Volume {
                                    percent: volume.percent,
                                    muted: !volume.muted,
                                },
                                cx,
                            );
                        })),
                )
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(theme.text_muted)
                        .child(t!("overlay.volume")),
                )
                .child(
                    btn_compact("overlay-vol-down", theme, "−", None, false)
                        .named(t!("overlay.volume_down"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_volume(volume.stepped(false), cx);
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(progress_bar(theme, bar_fraction, 6.0)),
                )
                .child(
                    btn_compact("overlay-vol-up", theme, "+", None, false)
                        .named(t!("overlay.volume_up"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_volume(volume.stepped(true), cx);
                        })),
                )
                .child(
                    div()
                        .w(px(36.0))
                        .text_right()
                        .text_size(TEXT_SM)
                        .text_color(theme.text_muted)
                        .child(if muted {
                            "0%".to_owned()
                        } else {
                            format!("{}%", volume.percent)
                        }),
                )
                .child(
                    btn_icon(
                        "overlay-mixer",
                        theme,
                        if self.mixer.is_some() {
                            Icon::ChevronDown
                        } else {
                            Icon::ChevronRight
                        },
                        28.0,
                        self.mixer.is_some(),
                    )
                    .named(t!("overlay.programs"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.mixer = match this.mixer {
                            Some(_) => None,
                            None => Some(Vec::new()),
                        };
                        this.read_mixer();
                        cx.notify();
                    })),
                )
                .into_any_element(),
        )
    }

    /// The volume of each program, as in Windows' own mixer.
    fn render_mixer(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Option<AnyElement> {
        let programs = (self.mixer.as_ref()).filter(|_| self.shows(PanelPart::Volume))?;
        let mut list = div()
            .id("overlay-mixer-list")
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(4.0))
            .max_h(px(168.0))
            .overflow_y_scroll();
        if programs.is_empty() {
            list = list.child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(theme.text_muted)
                    .child(t!("overlay.no_program_plays_sound")),
            );
        }
        for (at, program) in programs.iter().enumerate() {
            let volume = program.volume;
            let is_game = Some(&program.path) == self.program.as_ref();
            let name = if is_game {
                self.title.clone()
            } else {
                program.name.clone()
            };
            let set = |change: fn(Volume) -> Volume| {
                let path = program.path.clone();
                cx.listener(move |this: &mut Self, _, _, cx| {
                    this.set_program_volume(&path, change(volume), cx);
                })
            };
            list = list.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_2)
                    .pl(SPACE_3)
                    .child(
                        btn_icon(
                            ("overlay-program-mute", at),
                            theme,
                            Icon::Volume,
                            26.0,
                            volume.muted,
                        )
                        .named(if volume.muted {
                            t!("overlay.unmute")
                        } else {
                            t!("overlay.mute")
                        })
                        .on_click(set(|v| Volume {
                            muted: !v.muted,
                            ..v
                        })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(TEXT_SM)
                            .text_color(theme.text)
                            .child(name),
                    )
                    .child(
                        btn_compact(("overlay-program-down", at), theme, "−", None, false)
                            .named(t!("overlay.volume_down"))
                            .on_click(set(|v| v.stepped(false))),
                    )
                    .child(
                        div()
                            .w(px(40.0))
                            .text_center()
                            .text_size(TEXT_SM)
                            .text_color(theme.text_muted)
                            .child(format!(
                                "{}%",
                                if volume.muted { 0 } else { volume.percent }
                            )),
                    )
                    .child(
                        btn_compact(("overlay-program-up", at), theme, "+", None, false)
                            .named(t!("overlay.volume_up"))
                            .on_click(set(|v| v.stepped(true))),
                    ),
            );
        }
        Some(list.into_any_element())
    }

    /// Only for a game that runs; a preview has none to close.
    fn close_game_label(&self, cx: &App) -> Option<&'static str> {
        let main = self.main.upgrade()?;
        let app = main.read(cx);
        (app.playing.contains(&self.game_id)).then(|| app.close_label(&self.game_id))
    }

    fn render_actions(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> impl IntoElement {
        let shot_label = if self.capturing {
            t!("overlay.capturing")
        } else {
            t!("overlay.screenshot")
        };
        div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(SPACE_2)
                    .child(
                        btn_standard(
                            "overlay-screenshot",
                            theme,
                            shot_label,
                            Some(Icon::Picture),
                            false,
                        )
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| this.take_screenshot(cx))),
                    )
                    .child(
                        btn_primary_md(
                            "overlay-return",
                            theme,
                            t!("overlay.back_to_bohca"),
                            Some(Icon::Home),
                        )
                        .flex_1()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.return_to_bohca(window, cx);
                        })),
                    ),
            )
            .when_some(self.close_game_label(cx), |d, label| {
                let (pause, icon) = if self.paused {
                    (t!("running.count_again"), Icon::Play)
                } else {
                    (t!("running.pause_count"), Icon::Pause)
                };
                d.child(
                    btn_standard("overlay-pause", theme, pause, Some(icon), self.paused).on_click(
                        cx.listener(|this, _, _, cx| {
                            let game = this.game_id.clone();
                            // The answer comes back to this panel, which is in use until then.
                            let main = this.main.clone();
                            cx.defer(move |cx| {
                                let _ = main.update(cx, |app, _| app.pause_count(&game));
                            });
                        }),
                    ),
                )
                .child(
                    btn_danger("overlay-close-game", theme, label)
                        .on_click(cx.listener(|this, _, _, cx| this.close_the_game(cx))),
                )
            })
            .when_some(self.shot_status.as_ref(), |d, (is_error, msg)| {
                d.child(
                    div()
                        .px(SPACE_3)
                        .py(px(6.0))
                        .rounded(RADIUS_SM)
                        .bg(if *is_error {
                            theme.error_bg
                        } else {
                            theme.selection_bg
                        })
                        .text_size(TEXT_SM)
                        .text_color(if *is_error {
                            theme.error_text
                        } else {
                            theme.text
                        })
                        .child(msg.clone()),
                )
            })
    }

    fn render_achievements(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> AnyElement {
        let Some(set) = self.sets.get(self.copy).or(self.sets.first()) else {
            return div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .p(SPACE_4)
                .text_size(TEXT_BASE)
                .text_color(theme.text_muted)
                .child(t!("overlay.no_achievements"))
                .into_any_element();
        };
        let progress = set.progress();
        let fraction = if progress.total > 0 {
            progress.unlocked as f32 / progress.total as f32
        } else {
            0.0
        };
        let mut head = div().flex().flex_col().gap(SPACE_2);
        if self.sets.len() > 1 {
            let mut copies = segmented(theme);
            for (idx, copy) in self.sets.iter().enumerate() {
                copies = copies.child(
                    segment(
                        ("overlay-ach-copy", idx),
                        theme,
                        copy.source.name(),
                        None,
                        idx == self.copy,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.copy = idx;
                        cx.notify();
                    })),
                );
            }
            head = head.child(copies);
        }
        let mut filter_bar = segmented(theme);
        for (filter, key) in [
            (AchievementFilter::All, "common.all"),
            (AchievementFilter::Unlocked, "achievements.unlocked"),
            (AchievementFilter::Locked, "achievements.locked"),
        ] {
            filter_bar = filter_bar.child(
                segment(
                    ("overlay-ach-filter", filter as usize),
                    theme,
                    text(key),
                    None,
                    self.filter == filter,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.filter = filter;
                    cx.notify();
                })),
            );
        }
        head = head
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(t!(
                                "achievements.unlocked_of_total",
                                unlocked = progress.unlocked,
                                total = progress.total
                            )),
                    )
                    .child(filter_bar),
            )
            .child(progress_bar(theme, fraction, 6.0));

        let mut list = div()
            .id("overlay-ach-scroll")
            .track_scroll(&self.achievements_scroll)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(SPACE_2)
            .overflow_y_scroll()
            .pr(SPACE_1);

        let visible: Vec<&Achievement> = set
            .items
            .iter()
            .filter(|a| match self.filter {
                AchievementFilter::All => true,
                AchievementFilter::Unlocked => a.unlocked,
                AchievementFilter::Locked => !a.unlocked,
            })
            .collect();
        for (idx, item) in visible.iter().enumerate() {
            let secret = item.is_secret() && !self.revealed.contains(&item.key);
            let title = if secret {
                t!("achievements.secret").to_owned()
            } else {
                item.name.clone()
            };
            let description = if secret {
                t!("achievements.click_to_reveal").to_owned()
            } else {
                item.description.clone()
            };
            let rarity = item.rarity.map(|share| {
                let places = usize::from(share < 10.0);
                t!(
                    "achievements.share_of_players",
                    percent = decimal(f64::from(share), places)
                )
            });
            let key = item.key.clone();
            let row = div()
                .id(("overlay-ach-row", idx))
                .flex()
                .flex_row()
                .items_start()
                .gap(SPACE_2)
                .p(px(10.0))
                .rounded(RADIUS_MD)
                .bg(if item.unlocked {
                    theme.selection_bg.opacity(0.45)
                } else {
                    theme.faint_bg
                })
                .border_1()
                .border_color(theme.border_subtle)
                .when(secret, |d| {
                    d.reach(Role::Button, t!("achievements.click_to_reveal"))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.revealed.insert(key.clone());
                            cx.notify();
                        }))
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .size(px(32.0))
                        .rounded(RADIUS_SM)
                        .bg(theme.glass)
                        .child(icon_svg(
                            if item.unlocked {
                                Icon::Trophy
                            } else {
                                Icon::Lock
                            },
                            15.0,
                            if item.unlocked {
                                theme.accent_text
                            } else {
                                theme.text_muted
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(TEXT_BASE)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if item.unlocked {
                                    theme.text
                                } else {
                                    theme.text_muted
                                })
                                .child(title),
                        )
                        .when(!description.is_empty(), |d| {
                            d.child(
                                div()
                                    .text_size(TEXT_XS)
                                    .text_color(theme.text_muted)
                                    .child(description),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(SPACE_2)
                                .text_size(TEXT_XS)
                                .text_color(theme.text_muted)
                                .child(achievement_when(item))
                                .when_some(rarity, |d, r| d.child(r)),
                        ),
                );
            list = list.child(row);
        }

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(SPACE_3)
            .child(head)
            .child(list)
            .into_any_element()
    }

    fn render_notes(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(SPACE_3)
            .child(div().w_full().child(self.notes_input.clone()))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(SPACE_2)
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(theme.text_muted)
                            .child(self.notes_status.clone().unwrap_or_default()),
                    )
                    .child(
                        btn_standard(
                            "overlay-save-notes",
                            theme,
                            t!("overlay.save_notes"),
                            Some(Icon::Save),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.save_notes(true, cx))),
                    ),
            )
            .into_any_element()
    }
}

impl Render for GameOverlay {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.try_global::<ThemeTokens>().copied().unwrap_or_else(|| {
            ThemeTokens::resolve_with_system(
                bohca_core::ThemeMode::Dark,
                bohca_core::ThemePalette::Default,
                gpui::WindowAppearance::Dark,
                &bohca_platform_windows::query_system_theme(),
            )
        });
        let bg = if theme.contrast {
            theme.panel_fill
        } else {
            theme.elevated_bg.opacity(0.96)
        };
        let (achievements, notes) = (
            self.shows(PanelPart::Achievements),
            self.shows(PanelPart::Notes),
        );
        // One of them alone needs nothing to choose from.
        let tabs = (achievements && notes).then(|| {
            segmented(&theme)
                .child(
                    segment(
                        "overlay-tab-ach",
                        &theme,
                        t!("overlay.tab_achievements"),
                        Some(Icon::Trophy),
                        self.tab == OverlayTab::Achievements,
                    )
                    .flex_1()
                    .on_click(
                        cx.listener(|this, _, _, cx| this.show_tab(OverlayTab::Achievements, cx)),
                    ),
                )
                .child(
                    segment(
                        "overlay-tab-notes",
                        &theme,
                        t!("overlay.tab_notes"),
                        Some(Icon::Edit),
                        self.tab == OverlayTab::Notes,
                    )
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| this.show_tab(OverlayTab::Notes, cx))),
                )
        });
        let tall = achievements || notes;
        let body = tall.then(|| match self.tab {
            OverlayTab::Achievements => self.render_achievements(&theme, cx),
            OverlayTab::Notes => self.render_notes(&theme, cx),
        });
        let panel = surface_elevated(&theme)
            .id("bohca-overlay-root")
            .key_context("BohcaApp")
            .track_focus(&self.focus_handle(cx))
            .on_action(cx.listener(|this, _: &DismissOverlay, window, cx| {
                this.close_panel(window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| {
                window.focus_next(cx);
                this.follow = 3;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &FocusPrev, window, cx| {
                window.focus_prev(cx);
                this.follow = 3;
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Right, |_, _, _| {})
            .w_full()
            // Without its long lists it is only as high as what it shows.
            .when(tall || theme.contrast, |d| d.h_full())
            .flex()
            .flex_col()
            .p(SPACE_4)
            .gap(SPACE_3)
            .rounded(RADIUS_SURFACE)
            .bg(bg)
            .border_1()
            .border_color(if theme.contrast {
                theme.border
            } else {
                theme.glass_border
            })
            .font_family(font_family())
            .text_color(theme.text)
            .overflow_hidden()
            .child(self.render_header(&theme, cx))
            .children(self.render_playtime(&theme))
            .children(self.render_song(&theme, cx))
            .children(self.render_volume(&theme, cx))
            .children(self.render_mixer(&theme, cx))
            .child(self.render_actions(&theme, cx))
            .children(tabs.map(|tabs| div().w_full().rounded(RADIUS_CONTROL).child(tabs)))
            .children(body);
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .justify_center()
            .child(panel)
            .child(ring_around(theme.focus_ring, cx, |this: &mut Self| {
                &mut this.follow
            }))
    }
}

impl BohcaApp {
    /// Arms the global hotkeys and the buttons of the controller only when enabled and a game is
    /// actually running.
    pub(super) fn sync_overlay_hotkey(&mut self) {
        let playing = !self.playing.is_empty() && !self.smoke.enabled;
        (self.pad_wants.keys).store(
            playing && !self.settings.pad_keys.is_empty(),
            Ordering::Relaxed,
        );
        let (panel, clip) = (
            (self.settings.game_overlay && playing).then_some(self.settings.overlay_hotkey),
            (self.settings.game_clips && playing).then_some(self.settings.clip_hotkey),
        );
        for (hotkey, wanted) in [
            (&mut self.overlay_hotkey, panel),
            (&mut self.clip_hotkey, clip),
        ] {
            if let Err(error) = hotkey.arm(wanted) {
                tracing::warn!(error = %error, "A hotkey is unavailable");
                self.error = Some(format!("{error:#}"));
            }
        }
    }

    pub(super) fn disarm_hotkeys(&mut self) {
        for hotkey in [&mut self.overlay_hotkey, &mut self.clip_hotkey] {
            let _ = hotkey.arm(None);
        }
    }

    /// A second button was pressed while View was held, in the game or in the panel above it.
    pub(super) fn on_pad_key(&mut self, key: PadKey, cx: &mut Context<Self>) {
        if self.playing.is_empty() || self.smoke.enabled {
            return;
        }
        match self.settings.pad_keys.act(key) {
            Some(PadAct::Panel) => self.toggle_overlay_from_hotkey(cx),
            Some(PadAct::Clip) if self.settings.game_clips => self.send(Command::SaveClip),
            Some(PadAct::Picture) => match self.overlay_window {
                // It hides itself first.
                Some(panel) => {
                    let _ = panel.update(cx, |panel, _, cx| panel.take_screenshot(cx));
                }
                None => self.send(Command::PictureOfGame),
            },
            Some(PadAct::Clip) | None => {}
        }
    }

    /// Hands what a controller did to the panel. True if there is one.
    pub(super) fn pad_to_panel(&self, action: GamepadAction, cx: &mut Context<Self>) -> bool {
        let Some(panel) = self.overlay_window else {
            return false;
        };
        cx.defer(move |cx| {
            let _ = panel.update(cx, |panel, window, cx| panel.on_pad(action, window, cx));
        });
        true
    }

    pub(super) fn toggle_overlay_from_hotkey(&mut self, cx: &mut Context<Self>) {
        if self.overlay_window.is_some() {
            self.close_overlay(true, cx);
        } else if let Some(game) = self.playing.first().cloned() {
            self.send(Command::PrepareOverlay {
                game,
                preview: false,
            });
        }
    }

    pub(super) fn toggle_overlay_from_ui(&mut self, cx: &mut Context<Self>) {
        if self.overlay_window.is_some() {
            self.close_overlay(true, cx);
        } else if let Some(game) = self.playing.first().cloned() {
            self.send(Command::PrepareOverlay {
                game,
                preview: false,
            });
        } else {
            self.preview_overlay(cx);
        }
    }

    pub(super) fn preview_overlay(&mut self, cx: &mut Context<Self>) {
        let game = self
            .playing
            .first()
            .cloned()
            .or_else(|| self.selected.clone())
            .or_else(|| {
                self.home
                    .all
                    .first()
                    .and_then(|&i| self.data.games.get(i).map(|g| g.id.clone()))
            })
            .or_else(|| self.data.games.first().map(|g| g.id.clone()));
        let Some(game) = game else {
            self.status = t!("overlay.no_game_to_preview").into();
            cx.notify();
            return;
        };
        self.send(Command::PrepareOverlay {
            game,
            preview: true,
        });
    }

    pub(super) fn open_overlay_window(
        &mut self,
        prepared: OverlayPrepared,
        cx: &mut Context<Self>,
    ) {
        self.close_overlay(false, cx);
        let Some(game) = self.data.games.iter().find(|g| g.id == prepared.game) else {
            return;
        };
        let total_before_session = game.playtime_seconds();
        let source_name = game
            .records
            .first()
            .map(|r| r.source.name().to_owned())
            .unwrap_or_default();
        let high_contrast = self
            .settings
            .high_contrast
            .resolve(self.system_theme.high_contrast);
        let reduce_motion = self
            .settings
            .reduce_motion
            .resolve(self.system_theme.reduce_motion);
        let (x, y, width, height) = bohca_platform_windows::overlay::compute_panel_rect(
            prepared.target.monitor_rect,
            prepared.target.dpi,
        );
        let scale = (prepared.target.dpi.max(96) as f32) / 96.0;
        let logical_size = size(px(width as f32 / scale), px(height as f32 / scale));
        let bounds = Bounds::centered(None, logical_size, cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            kind: WindowKind::PopUp,
            window_background: if high_contrast {
                WindowBackgroundAppearance::Opaque
            } else {
                WindowBackgroundAppearance::Transparent
            },
            titlebar: None,
            focus: true,
            show: true,
            is_resizable: false,
            is_minimizable: false,
            app_id: Some("org.bohca.launcher.overlay".into()),
            ..Default::default()
        };
        let init = OverlayInit {
            main: cx.entity().downgrade(),
            game_id: game.id.clone(),
            title: game.title.clone(),
            source_name,
            preview: prepared.preview,
            total_before_session,
            session_base: prepared.session_seconds,
            paused: self.paused.contains(&game.id),
            idle_seconds: prepared.idle_seconds,
            sets: prepared.achievements,
            notes: game.notes.clone(),
            hotkey: self.settings.overlay_hotkey,
            game_hwnd: prepared.target.hwnd,
            program: prepared.program,
            rate: prepared.rate,
            heat: prepared.heat,
            capture_rect: prepared.target.window_rect,
            reduce_motion,
            hides: self.settings.panel_hides.clone(),
        };
        let game_id = prepared.game;
        let preview = prepared.preview;
        let open_task = cx.open_window(options, move |window, cx| {
            cx.new(|cx| GameOverlay::new(init, window, cx))
        });
        cx.spawn(async move |this, cx| match open_task.await {
            Ok(handle) => {
                let _ = this.update(cx, |app, cx| {
                    if let Ok(hwnd) = handle.read_with(cx, |overlay, _| overlay.hwnd()) {
                        bohca_platform_windows::overlay::position_overlay_window(
                            hwnd, x, y, width, height,
                        );
                    }
                    app.overlay_game_id = Some(game_id);
                    app.overlay_preview = preview;
                    app.overlay_window = Some(handle);
                    app.pad_wants.panel.store(true, Ordering::Relaxed);
                });
            }
            Err(error) => {
                tracing::warn!(error = %error, "Could not open in-game panel window");
                let _ = this.update(cx, |app, cx| {
                    app.error = Some(format!("{error:#}"));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn on_overlay_screenshot(
        &mut self,
        result: Result<PathBuf, String>,
        cx: &mut Context<Self>,
    ) {
        if result.is_ok() {
            self.gallery.outdated = true;
        }
        if let Some(handle) = self.overlay_window {
            let _ = handle.update(cx, |overlay, _, cx| {
                overlay.on_screenshot_done(result, cx);
            });
        }
    }

    pub(super) fn close_overlay(&mut self, restore_game_focus: bool, cx: &mut Context<Self>) {
        if let Some(handle) = self.overlay_window.take() {
            self.pad_wants.panel.store(false, Ordering::Relaxed);
            self.overlay_game_id = None;
            self.overlay_preview = false;
            let dirty = handle
                .update(cx, |overlay, window, cx| {
                    let dirty = overlay.finish_closing(false, restore_game_focus, cx);
                    window.remove_window();
                    dirty
                })
                .ok()
                .flatten();
            if let Some((game_id, text)) = dirty {
                self.send(Command::Edit {
                    changes: vec![Change {
                        games: vec![game_id],
                        edit: Edit::Notes(text),
                    }],
                    step: crate::worker::EditStep::New,
                });
            }
        }
    }

    pub(super) fn close_overlay_if_ended(&mut self, cx: &mut Context<Self>) {
        if self.overlay_window.is_some()
            && !self.overlay_preview
            && self
                .overlay_game_id
                .as_deref()
                .is_some_and(|id| !self.playing.iter().any(|p| p == id))
        {
            self.close_overlay(false, cx);
        }
    }

    pub(super) fn clear_overlay_state(&mut self, cx: &mut Context<Self>) {
        self.overlay_window = None;
        self.pad_wants.panel.store(false, Ordering::Relaxed);
        self.overlay_game_id = None;
        self.overlay_preview = false;
        cx.notify();
    }

    pub(super) fn return_from_overlay(&mut self, game_id: String, cx: &mut Context<Self>) {
        self.in_tray = false;
        self.hiding = false;
        bohca_platform_windows::bring_to_front(self.native_window);
        self.open_game_details(game_id, cx);
    }
}
