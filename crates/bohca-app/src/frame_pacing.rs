//! Native frame-start limiter; idle frames remain event-driven and VSync stays enabled.
use bohca_core::FrameRate;
use std::time::Instant;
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
            let wait = rate.interval().saturating_sub(last.elapsed());
            if !wait.is_zero() {
                std::thread::sleep(wait);
            }
            Some(last.elapsed().as_secs_f64() * 1000.)
        } else {
            None
        };
        self.last = Some(Instant::now());
        interval
    }
}
