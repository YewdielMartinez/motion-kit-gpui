//! The "activity loop" exception to "0 frames at rest": spinners, skeleton sheens, indeterminate
//! progress and status pulses run **while they are painted**, because what they show (something
//! is still working) has no end the component could wait for. They share one epoch, so every
//! loop of the same period is in phase (two skeletons breathe together, like the web's CSS
//! `animation` on a shared timeline).
//!
//! Rules for an activity loop:
//!
//! - read the phase with [`loop_phase`] (or [`loop_frame`], which also asks for the next frame)
//!   from inside a paint callback, so frames are asked only while the loop is on screen;
//! - under [`reduced_motion`](super::reduced_motion) do not call it at all: paint the still state
//!   and ask for nothing (the view is then idle, `testing::assert_idle` holds);
//! - stop painting the loop when the activity ends (the component then asks for nothing).

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui::Window;

use super::{now, request_frame};

static EPOCH: OnceLock<Instant> = OnceLock::new();

/// Phase `0..1` of a loop of `period` at `at`, counted from the shared `epoch`. `0.0` for a zero
/// period or an instant before the epoch.
pub fn loop_phase_at(period: Duration, epoch: Instant, at: Instant) -> f32 {
    let period = period.as_secs_f64();
    if period <= 0.0 {
        return 0.0;
    }
    let elapsed = at.saturating_duration_since(epoch).as_secs_f64();
    ((elapsed % period) / period) as f32
}

/// Phase `0..1` of an activity loop of `period` now ([`now`]), on the epoch every loop shares.
/// Does not ask for frames: use [`loop_frame`] from a paint callback for that.
pub fn loop_phase(period: Duration) -> f32 {
    let at = now();
    let epoch = *EPOCH.get_or_init(|| at);
    loop_phase_at(period, epoch, at)
}

/// [`loop_phase`] plus a counted [`request_frame`]: call it from the paint callback of a running
/// activity loop (never under reduced motion), so the loop advances only while it is painted.
pub fn loop_frame(window: &Window, period: Duration) -> f32 {
    request_frame(window);
    loop_phase(period)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_wraps_every_period() {
        let epoch = Instant::now();
        let p = Duration::from_millis(1000);
        assert_eq!(loop_phase_at(p, epoch, epoch), 0.0);
        let at = |ms| epoch + Duration::from_millis(ms);
        assert!((loop_phase_at(p, epoch, at(250)) - 0.25).abs() < 1e-5);
        assert!((loop_phase_at(p, epoch, at(1250)) - 0.25).abs() < 1e-5);
        assert!(loop_phase_at(p, epoch, at(999)) < 1.0);
        assert_eq!(loop_phase_at(Duration::ZERO, epoch, at(10)), 0.0);
    }

    #[test]
    fn loops_share_one_epoch() {
        let a = loop_phase(Duration::from_secs(3600));
        let b = loop_phase(Duration::from_secs(3600));
        assert!(b >= a);
    }
}
