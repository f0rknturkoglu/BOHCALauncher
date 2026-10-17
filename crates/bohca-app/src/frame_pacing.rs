//! Native frame-start limiter; idle frames remain event-driven and VSync stays enabled.
use bohca_core::FrameRate;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct FramePacer {
    last: Option<Instant>,
    frame: Option<u64>,
}

impl FramePacer {
    pub fn begin(&mut self, frame: u64, rate: FrameRate) -> Option<f64> {
        // An egui layout discard may run multiple passes in one native frame.
        if self.frame == Some(frame) {
            return None;
        }
        self.frame = Some(frame);
        let interval = if let Some(last) = self.last {
            let target = rate.interval();
            let elapsed = last.elapsed();
            let wait = target.saturating_sub(elapsed);
            // Avoid coarse 15.6ms Windows timer oversleep when `wait` is within
            // 2ms of the target frame boundary; VSync (PresentMode::Fifo) paces
            // the swapchain presentation for high-refresh targets.
            if wait > Duration::from_millis(2) {
                std::thread::sleep(wait.saturating_sub(Duration::from_millis(1)));
            }
            Some(last.elapsed().as_secs_f64() * 1000.)
        } else {
            None
        };
        self.last = Some(Instant::now());
        interval
    }
}
