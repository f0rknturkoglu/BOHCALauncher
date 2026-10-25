#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod frame_pacing;
mod ui;
mod worker;
use anyhow::{Context, Result};
use bohca_platform_windows::DataPaths;
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;

fn main() {
    if let Err(error) = start() {
        eprintln!("BOHCA could not start: {error:#}");
        std::process::exit(1);
    }
}
fn start() -> Result<()> {
    let launch_started = std::time::Instant::now();
    let mut data_dir = None;
    let mut smoke = false;
    let mut smoke_scroll = false;
    let mut smoke_review = false;
    let mut diagnose = false;
    let mut scan_local = false;
    let mut fps_override = None;
    let mut frame_latency = None;
    let mut present_mode = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data-dir" => {
                data_dir = Some(PathBuf::from(
                    args.next().context("--data-dir needs an absolute path")?,
                ))
            }
            "--smoke-ui" => smoke = true,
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
            "--fps" => {
                fps_override = Some(bohca_core::FrameRate::parse(
                    &args.next().context("--fps needs 60, 120, 144 or 240")?,
                )?)
            }
            "--frame-latency" => {
                let value: u32 = args
                    .next()
                    .context("--frame-latency needs 1, 2 or 3")?
                    .parse()
                    .context("Invalid frame latency")?;
                anyhow::ensure!((1..=3).contains(&value), "Frame latency must be 1–3");
                frame_latency = Some(value);
            }
            "--present-mode" => {
                present_mode = Some(match args.next().as_deref() {
                    Some("vsync") => eframe::wgpu::PresentMode::AutoVsync,
                    Some("immediate") => eframe::wgpu::PresentMode::AutoNoVsync,
                    _ => anyhow::bail!("--present-mode needs vsync or immediate"),
                });
            }
            "--help" | "-h" => {
                println!(
                    "BOHCA Launcher\n  --data-dir <absolute path>  Isolated library directory\n  --diagnose                  Validate/open storage without launching a window\n  --scan-local                Import Steam/Epic/GOG/Amazon local records, without launching games\n  --smoke-ui                  Close an idle native window after 8 seconds\n  --smoke-scroll              Close after an 8-second native scrolling measurement\n  --smoke-review              Review saved library surfaces offline, close after 8 seconds\n  --fps <60|120|144|240>       Temporary UI frame cap\n  --frame-latency <1|2|3>      Temporary swapchain latency override\n  --present-mode <vsync|immediate>  Temporary presentation diagnostic"
                );
                return Ok(());
            }
            _ => anyhow::bail!("Unknown argument: {arg}"),
        }
    }
    let paths = DataPaths::resolve(data_dir)?;
    paths.create()?;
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
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "BOHCA starting");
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
                match bohca_connectors::scan(source, &settings, &cancel) {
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
                tracing::info!("BOHCA is already running. Existing window activated.");
                println!("BOHCA is already running. Existing window activated.");
                return Ok(());
            }
            bohca_platform_windows::SingleInstanceStatus::Acquired(guard) => Some(guard),
        }
    } else {
        None
    };
    let mut options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        multisampling: 4,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280., 820.])
            .with_min_inner_size([880., 600.])
            .with_app_id("org.bohca.launcher"),
        ..Default::default()
    };
    #[cfg(windows)]
    {
        // Use the same project ICO as the executable and all sign-in HWNDs.
        let icon = image::load_from_memory(include_bytes!(concat!(env!("OUT_DIR"), "/bohca.ico")))
            .context("Decode BOHCA window icon")?
            .to_rgba8();
        options.viewport = options.viewport.with_icon(eframe::egui::IconData {
            width: icon.width(),
            height: icon.height(),
            rgba: icon.into_raw(),
        });
    }
    if let Some(latency) = frame_latency {
        options.wgpu_options.surface.desired_maximum_frame_latency = Some(latency);
    }
    if let Some(mode) = present_mode {
        options.wgpu_options.surface.present_mode = mode;
    }
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        // Windows measurements favor DX12; retain wgpu's explicit environment override.
        setup.instance_descriptor.backends =
            eframe::wgpu::Backends::from_env().unwrap_or(eframe::wgpu::Backends::DX12);
        // This renders the launcher, not the launched games. On hybrid laptops,
        // preferring the discrete GPU can stall Present across adapters (30 FPS
        // on the measured GTX 1050 Ti / HD 630 system). Prefer the integrated
        // adapter for the UI; retain wgpu's explicit diagnostic/user override.
        setup.power_preference = eframe::wgpu::PowerPreference::from_env()
            .unwrap_or(eframe::wgpu::PowerPreference::LowPower);
        let descriptor = setup.device_descriptor.clone();
        setup.device_descriptor = std::sync::Arc::new(move |adapter| {
            let mut d = descriptor(adapter);
            d.memory_hints = eframe::wgpu::MemoryHints::MemoryUsage;
            d
        });
    }
    eframe::run_native(
        "BOHCA Launcher",
        options,
        Box::new(move |cc| {
            Ok(Box::new(ui::App::new(
                cc,
                paths,
                ui::SmokeOptions {
                    enabled: smoke,
                    scroll: smoke_scroll,
                    review: smoke_review,
                },
                launch_started,
                fps_override,
            )?))
        }),
    )
    .map_err(|error| anyhow::anyhow!("Native window/renderer initialization failed: {error}"))?;
    Ok(())
}
