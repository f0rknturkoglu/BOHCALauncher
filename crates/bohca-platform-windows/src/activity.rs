//! Tells whether somebody is using the PC, and how long it has been awake.
use crate::gamepad::{controller_in_use, has_silent_controller};
use std::time::{Duration, Instant};

/// Asking for a controller that is not plugged in is slow, so new ones are looked for rarely.
const FIND_CONTROLLERS_EVERY: Duration = Duration::from_secs(10);

/// Notices keyboard, mouse and Xbox-compatible controller input. It never sees which key.
/// Other controllers tell only the program in front what they do, so while one is connected,
/// play is not called idle.
#[derive(Default)]
pub struct InputWatch {
    controllers: [bool; 4],
    silent: bool,
    searched: Option<Instant>,
}

impl InputWatch {
    /// Whether there was input within the last `span`.
    pub fn touched_within(&mut self, span: Duration) -> bool {
        // Always ask the controllers, so that a newly connected one is found.
        let controller = self.controller_touched();
        // The system clock behind this moves in steps of up to 16 ms.
        controller || since_last_input() <= span + Duration::from_millis(50)
    }

    fn controller_touched(&mut self) -> bool {
        let search = self
            .searched
            .is_none_or(|t| t.elapsed() >= FIND_CONTROLLERS_EVERY);
        if search {
            self.searched = Some(Instant::now());
            self.silent = has_silent_controller();
        }
        let mut touched = self.silent;
        for (index, connected) in (0u32..).zip(&mut self.controllers) {
            if *connected || search {
                let state = controller_in_use(index);
                *connected = state.is_some();
                touched |= state == Some(true);
            }
        }
        touched
    }
}

/// Time since the last keyboard or mouse input, in any program.
#[cfg(windows)]
fn since_last_input() -> Duration {
    use windows::Win32::{
        System::SystemInformation::GetTickCount,
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    };
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `info` is live, writable and carries its own size.
    if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        // Unknown is treated as active: play is never called idle by mistake.
        return Duration::ZERO;
    }
    // SAFETY: takes no arguments. Both counters wrap around after 49 days together.
    let now = unsafe { GetTickCount() };
    Duration::from_millis(u64::from(now.wrapping_sub(info.dwTime)))
}

/// Hands freed memory back to Windows, which otherwise keeps it for this program's next use.
pub fn return_unused_memory() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Memory::{GetProcessHeap, HEAP_FLAGS, HeapCompact};
        // SAFETY: the process heap always exists, and compacting moves nothing that is in use.
        unsafe {
            if let Ok(heap) = GetProcessHeap() {
                HeapCompact(heap, HEAP_FLAGS(0));
            }
        }
    }
}

/// Milliseconds this PC has been running since it started, without the time it slept.
#[cfg(windows)]
pub fn awake_ms() -> Option<i64> {
    use windows::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;
    let mut ticks = 0u64;
    // SAFETY: `ticks` is live and writable.
    unsafe { QueryUnbiasedInterruptTime(&mut ticks) }
        .as_bool()
        .then(|| i64::try_from(ticks / 10_000).ok())
        .flatten()
}

#[cfg(not(windows))]
fn since_last_input() -> Duration {
    Duration::ZERO
}

#[cfg(not(windows))]
pub fn awake_ms() -> Option<i64> {
    None
}

#[cfg(test)]
#[cfg(windows)]
mod tests {
    use super::*;

    #[test]
    fn the_awake_clock_moves_with_real_time() {
        let before = awake_ms().unwrap_or_default();
        std::thread::sleep(Duration::from_millis(300));
        let passed = awake_ms().unwrap_or_default() - before;
        assert!(before > 0);
        assert!((250..2_000).contains(&passed), "{passed} ms");
    }

    #[test]
    fn any_input_lies_within_the_time_the_pc_has_been_on() {
        assert!(InputWatch::default().touched_within(Duration::from_secs(u64::from(u32::MAX))));
    }
}
