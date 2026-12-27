use std::{
    sync::LazyLock,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use gpui::FrameRequestSource;
use gpui_util::ResultExt;
use parking_lot::{Condvar, Mutex};
use windows::Win32::{
    Foundation::HWND,
    Graphics::Dwm::{DWM_TIMING_INFO, DwmFlush, DwmGetCompositionTimingInfo},
    System::Performance::QueryPerformanceFrequency,
};

static QPC_TICKS_PER_SECOND: LazyLock<u64> = LazyLock::new(|| {
    let mut frequency = 0;
    // On systems that run Windows XP or later, the function will always succeed and
    // will thus never return zero.
    unsafe { QueryPerformanceFrequency(&mut frequency).unwrap() };
    frequency as u64
});

const VSYNC_INTERVAL_THRESHOLD: Duration = Duration::from_millis(1);
const DEFAULT_VSYNC_INTERVAL: Duration = Duration::from_micros(16_666); // ~60Hz

/// BOHCA: tells the vsync thread whether any window wants a frame. Without demand it
/// sleeps, instead of waking the app at the display's refresh rate forever.
///
/// GPUI announces demand through `PlatformWindow::frame_waker` and `schedule_frame`.
pub(crate) struct FrameDemand {
    wanted_until: Mutex<Option<Instant>>,
    wanted: Condvar,
}

/// Shared by all windows: one thread serves them all.
pub(crate) static FRAME_DEMAND: FrameDemand = FrameDemand {
    wanted_until: Mutex::new(None),
    wanted: Condvar::new(),
};

/// Frames go on for this long after the last demand, so that a pause between two mouse
/// movements does not put the thread to sleep.
const FRAME_DEMAND_HOLD: Duration = Duration::from_millis(500);
/// While idle, windows and the GPU are still checked this often.
const IDLE_CHECK_INTERVAL: Duration = Duration::from_secs(1);

impl FrameDemand {
    pub(crate) fn wake(&self) {
        self.wake_for(FRAME_DEMAND_HOLD);
    }

    pub(crate) fn wake_for(&self, hold: Duration) {
        let until = Instant::now() + hold;
        let mut wanted_until = self.wanted_until.lock();
        if wanted_until.is_none_or(|current| current < until) {
            *wanted_until = Some(until);
        }
        self.wanted.notify_one();
    }

    /// Returns at once while frames are wanted, and otherwise when they are or when it is
    /// time for an idle check.
    pub(crate) fn wait(&self, idle_check: Duration) {
        let mut wanted_until = self.wanted_until.lock();
        if wanted_until.is_none_or(|until| until <= Instant::now()) {
            *wanted_until = None;
            self.wanted.wait_for(&mut wanted_until, idle_check);
        }
    }

    pub(crate) fn wait_for_frame(&self) {
        self.wait(IDLE_CHECK_INTERVAL);
    }
}

pub(crate) struct VSyncProvider {
    interval: Duration,
    f: Box<dyn Fn() -> bool>,
}

impl VSyncProvider {
    pub(crate) fn new() -> Self {
        let interval = get_dwm_interval()
            .context("Failed to get DWM interval")
            .log_err()
            .unwrap_or(DEFAULT_VSYNC_INTERVAL);
        let f = Box::new(|| unsafe { DwmFlush().is_ok() });
        Self { interval, f }
    }

    pub(crate) fn wait_for_vsync(&self) -> FrameRequestSource {
        let vsync_start = Instant::now();
        let wait_succeeded = (self.f)();
        let elapsed = vsync_start.elapsed();
        // DwmFlush and DCompositionWaitForCompositorClock returns very early
        // instead of waiting until vblank when the monitor goes to sleep or is
        // unplugged (nothing to present due to desktop occlusion). We use 1ms as
        // a threshold for the duration of the wait functions and fallback to
        // Sleep() if it returns before that. This could happen during normal
        // operation for the first call after the vsync thread becomes non-idle,
        // but it shouldn't happen often.
        if !wait_succeeded || elapsed < VSYNC_INTERVAL_THRESHOLD {
            log::trace!("VSyncProvider::wait_for_vsync() took less time than expected");
            std::thread::sleep(self.interval);
            FrameRequestSource::LocalSchedule
        } else {
            FrameRequestSource::NativeCallback
        }
    }
}

fn get_dwm_interval() -> Result<Duration> {
    let mut timing_info = DWM_TIMING_INFO {
        cbSize: std::mem::size_of::<DWM_TIMING_INFO>() as u32,
        ..Default::default()
    };
    unsafe { DwmGetCompositionTimingInfo(HWND::default(), &mut timing_info) }?;
    let interval = retrieve_duration(timing_info.qpcRefreshPeriod, *QPC_TICKS_PER_SECOND);
    // Check for interval values that are impossibly low. A 29 microsecond
    // interval was seen (from a qpcRefreshPeriod of 60).
    if interval < VSYNC_INTERVAL_THRESHOLD {
        Ok(retrieve_duration(
            timing_info.rateRefresh.uiDenominator as u64,
            timing_info.rateRefresh.uiNumerator as u64,
        ))
    } else {
        Ok(interval)
    }
}

#[inline]
fn retrieve_duration(counts: u64, ticks_per_second: u64) -> Duration {
    let ticks_per_microsecond = ticks_per_second / 1_000_000;
    Duration::from_micros(counts / ticks_per_microsecond)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_stop_without_demand_and_resume_at_once() {
        const NEVER: Duration = Duration::from_secs(30);
        let demand = std::sync::Arc::new(FrameDemand {
            wanted_until: Mutex::new(None),
            wanted: Condvar::new(),
        });
        let started = Instant::now();
        demand.wait(Duration::from_millis(50));
        assert!(started.elapsed() >= Duration::from_millis(45));

        demand.wake_for(Duration::from_millis(200));
        let started = Instant::now();
        demand.wait(NEVER);
        // A shorter wish does not cut a longer one short.
        demand.wake_for(Duration::ZERO);
        demand.wait(NEVER);
        assert!(started.elapsed() < Duration::from_millis(100));

        std::thread::sleep(Duration::from_millis(250));
        let waker = demand.clone();
        let started = Instant::now();
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            waker.wake();
        });
        demand.wait(NEVER);
        assert!(started.elapsed() < Duration::from_secs(5));
        thread.join().unwrap();
    }

    #[test]
    fn successful_compositor_wait_reports_native_callback() {
        let provider = VSyncProvider {
            interval: Duration::ZERO,
            f: Box::new(|| {
                std::thread::sleep(VSYNC_INTERVAL_THRESHOLD * 2);
                true
            }),
        };

        assert_eq!(
            provider.wait_for_vsync(),
            FrameRequestSource::NativeCallback
        );
    }

    #[test]
    fn failed_compositor_wait_reports_local_schedule_even_after_threshold() {
        let provider = VSyncProvider {
            interval: Duration::ZERO,
            f: Box::new(|| {
                std::thread::sleep(VSYNC_INTERVAL_THRESHOLD * 2);
                false
            }),
        };

        assert_eq!(provider.wait_for_vsync(), FrameRequestSource::LocalSchedule);
    }
}
