#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod ui;
mod worker;

use anyhow::{Context, Result};
use bohca_core::t;
use bohca_platform_windows::DataPaths;
use gpui::{AppContext, Bounds, TaskExt, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::Notify;
use tracing_subscriber::EnvFilter;

fn main() {
    bohca_core::i18n::start_in(bohca_platform_windows::system_language());
    if let Err(error) = start() {
        eprintln!("{}: {error:#}", t!("start.bohca_could_not_start"));
        // Started with a double click, nobody would see the line above.
        if std::env::args().len() == 1 {
            bohca_platform_windows::show_error(
                t!("start.bohca_could_not_start"),
                &format!("{error:#}"),
            );
        }
        std::process::exit(1);
    }
}

/// Keeps what a crash said. The program has no console, and the log is written by a thread
/// that a crash does not wait for.
fn keep_crashes(file: PathBuf) {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        use std::io::Write;
        let trace = std::backtrace::Backtrace::force_capture();
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file)
        {
            let version = env!("CARGO_PKG_VERSION");
            let _ = writeln!(file, "{seconds} BOHCA {version}: {panic}\n{trace}\n");
        }
        usual(panic);
    }));
}

/// Logs how far the start has come. Read with `RUST_LOG=bohca=debug`.
fn startup_step(started: std::time::Instant, step: &str) {
    tracing::debug!(
        elapsed_ms = started.elapsed().as_millis() as u64,
        step,
        "Startup"
    );
}

fn start() -> Result<()> {
    let launch_started = std::time::Instant::now();
    let mut data_dir = None;
    let mut smoke = false;
    let mut smoke_scroll = false;
    let mut smoke_review = false;
    let mut smoke_seconds = 5;
    let mut diagnose = false;
    let mut scan_local = false;
    let mut start_in_tray = false;
    let mut start_in_couch = false;
    let mut play = None;
    let mut fps_override = None;
    let mut _frame_latency = None;
    let mut _present_mode = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data-dir" => {
                data_dir = Some(PathBuf::from(
                    args.next()
                        .context(t!("start.data_dir_needs_an_absolute_path"))?,
                ))
            }
            "--smoke-ui" => smoke = true,
            "--smoke-seconds" => {
                smoke = true;
                smoke_seconds = args
                    .next()
                    .context(t!("start.smoke_seconds_needs_a_number_of"))?
                    .parse()
                    .context(t!("start.invalid_smoke_duration"))?;
                anyhow::ensure!(
                    (1..=600).contains(&smoke_seconds),
                    t!("start.smoke_duration_must_be_1_600")
                );
            }
            "--smoke-review" => {
                smoke = true;
                smoke_scroll = true;
                smoke_review = true;
            }
            "--smoke-scroll" => {
                smoke = true;
                smoke_scroll = true;
            }
            "--diagnose" => diagnose = true,
            "--scan-local" => scan_local = true,
            "--tray" => start_in_tray = true,
            "--couch" => start_in_couch = true,
            bohca_platform_windows::shortcuts::PLAY => {
                play = Some(args.next().context(t!("start.play_needs_a_game"))?);
            }
            bohca_platform_windows::screen_mode::MIND => {
                let bohca = args.next().and_then(|id| id.parse().ok());
                if let (Some(bohca), Some(note)) = (bohca, args.next()) {
                    bohca_platform_windows::screen_mode::mind(bohca, &PathBuf::from(note))?;
                }
                return Ok(());
            }
            "--quit" => {
                anyhow::ensure!(
                    bohca_platform_windows::quit_running_copies(Duration::from_secs(15))?,
                    t!("common.bohca_is_still_running")
                );
                return Ok(());
            }
            "--fps" => {
                fps_override = Some(bohca_core::FrameRate::parse(
                    &args.next().context(t!("start.fps_needs_60_120_144_or"))?,
                )?)
            }
            "--frame-latency" => {
                let value: u32 = args
                    .next()
                    .context(t!("start.frame_latency_needs_1_2_or"))?
                    .parse()
                    .context(t!("start.invalid_frame_latency"))?;
                anyhow::ensure!(
                    (1..=3).contains(&value),
                    t!("start.frame_latency_must_be_1_3")
                );
                _frame_latency = Some(value);
            }
            "--present-mode" => {
                _present_mode = Some(match args.next().as_deref() {
                    Some("vsync") => "vsync",
                    Some("immediate") => "immediate",
                    _ => anyhow::bail!(t!("start.present_mode_needs_vsync_or_immediate")),
                });
            }
            "--help" | "-h" => {
                println!(
                    "BOHCA Launcher\n  --data-dir <absolute path>  Isolated library directory\n  --diagnose                  Validate/open storage without launching a window\n  --scan-local                Import Steam/Epic/GOG/Amazon local records, without launching games\n  --tray                      Start hidden, with only the tray icon\n  --couch                     Start in couch mode, on the whole screen\n  --play <game id>            Start a game of the library, as its shortcuts do\n  --quit                      Ask the running BOHCA of this folder to quit, and wait for it\n  --smoke-ui                  Close an idle native window after 5 seconds\n  --smoke-seconds <1-600>     Like --smoke-ui, but stay open this long\n  --smoke-scroll              Close after an 8-second native scrolling measurement\n  --smoke-review              Review saved library surfaces offline, close after 8 seconds\n  --fps <60|120|144|240>       Temporary UI frame cap\n  --frame-latency <1|2|3>      Temporary swapchain latency override\n  --present-mode <vsync|immediate>  Temporary presentation diagnostic"
                );
                return Ok(());
            }
            _ => anyhow::bail!(t!("start.unknown_argument", arg = arg)),
        }
    }

    let paths = DataPaths::resolve(data_dir)?;
    paths.create()?;
    keep_crashes(paths.logs.join("crash.log"));
    let log = tracing_appender::rolling::daily(&paths.logs, "bohca.log");
    let (writer, _guard) = tracing_appender::non_blocking(log);
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("bohca=info,wgpu=warn")),
        )
        .with_ansi(false)
        .with_writer(writer)
        .init();
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "BOHCA starting (GPUI)");

    if diagnose || scan_local {
        let mut db = bohca_database::Database::open(&paths.database)?;
        if scan_local {
            let settings = db.settings()?;
            let cancel = std::sync::atomic::AtomicBool::new(false);
            for source in [
                bohca_core::Source::Steam,
                bohca_core::Source::Epic,
                bohca_core::Source::Gog,
                bohca_core::Source::Amazon,
            ] {
                let run = db.begin_sync(source, bohca_core::SnapshotScope::Local)?;
                match bohca_connectors::scan(source, &settings, &[], &cancel) {
                    Ok(snapshot) => {
                        db.apply_snapshot(run, &snapshot)?;
                        println!(
                            "{}: {} local records, complete={}",
                            source.name(),
                            snapshot.games.len(),
                            snapshot.complete
                        );
                    }
                    Err(e) => {
                        db.fail_sync(run, source, &e.to_string())?;
                        println!("{}: {e}", source.name());
                    }
                }
            }
        }
        println!(
            "BOHCA storage OK: {} games, {} queued jobs\n{}",
            db.library()?.len(),
            db.jobs()?.len(),
            paths.database.display()
        );
        return Ok(());
    }

    let _instance_guard = if !smoke && !diagnose && !scan_local {
        match bohca_platform_windows::acquire_single_instance(
            "Local\\BOHCALauncher_SingleInstance_Mutex",
        )? {
            bohca_platform_windows::SingleInstanceStatus::AlreadyRunning => {
                use bohca_platform_windows::TrayEvent;
                let wanted = match play {
                    Some(game) => TrayEvent::Play(game),
                    None if start_in_couch => TrayEvent::Couch,
                    None => TrayEvent::Open,
                };
                if !bohca_platform_windows::tell_running(&wanted) {
                    bohca_platform_windows::activate_existing_window("BOHCA Launcher");
                }
                tracing::info!("BOHCA is already running and was told what is wanted");
                println!("BOHCA is already running.");
                return Ok(());
            }
            bohca_platform_windows::SingleInstanceStatus::Acquired(guard) => Some(guard),
        }
    } else {
        None
    };

    // A shortcut is there for the game, not for BOHCA.
    let start_in_tray = start_in_tray || play.is_some();
    bohca_platform_windows::wake_graphics();
    // Most starts are quicker than this and never show it.
    let launch_screen = (!start_in_tray)
        .then(|| bohca_platform_windows::LaunchScreen::show_after(Duration::from_millis(120)));

    let wakeup = Arc::new(Notify::new());
    let wakeup_cb = {
        let notify = wakeup.clone();
        Arc::new(move || notify.notify_one())
    };
    startup_step(launch_started, "ready to start the worker");
    let worker = worker::Worker::start(paths.clone(), wakeup_cb)?;
    startup_step(launch_started, "worker started");
    let smoke_options = ui::SmokeOptions {
        enabled: smoke,
        scroll: smoke_scroll,
        review: smoke_review,
        seconds: smoke_seconds,
    };

    gpui_platform::application()
        .with_assets(ui::BohcaAssets)
        .run(move |cx: &mut gpui::App| {
            startup_step(launch_started, "GPUI ready");
            ui::bind_keys(cx);
            cx.on_window_closed(|cx, _window_id| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let bounds = Bounds::centered(None, size(px(1280.0), px(820.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("BOHCA Launcher".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                focus: !start_in_tray,
                show: !start_in_tray,
                app_id: Some("org.bohca.launcher".into()),
                window_min_size: Some(size(px(880.0), px(600.0))),
                ..Default::default()
            };

            cx.open_window(options, move |window, cx| {
                startup_step(launch_started, "window created");
                cx.new(move |cx| {
                    ui::BohcaApp::new(
                        ui::AppLaunchConfig {
                            worker,
                            wakeup,
                            paths,
                            smoke: smoke_options,
                            launch_started,
                            fps_override,
                            start_in_tray,
                            start_in_couch,
                            play,
                            launch_screen,
                        },
                        window,
                        cx,
                    )
                })
            })
            .detach_and_log_err(cx);
            if !start_in_tray {
                cx.activate(true);
            }
        });

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_leaves_its_reason_in_a_file() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("crash.log");
        keep_crashes(file.clone());
        let ended = std::thread::spawn(|| std::panic::panic_any("the reason")).join();
        drop(std::panic::take_hook());
        assert!(ended.is_err());
        let kept = std::fs::read_to_string(&file)?;
        assert!(kept.contains("the reason"), "{kept}");
        assert!(kept.contains("main.rs"), "{kept}");
        Ok(())
    }
}
