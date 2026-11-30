//! Test helpers of the motion layer (feature `test-support`): the "0 frames at rest" probe, a
//! frozen clock and a per-thread reduced-motion override. Everything here is per thread, so tests
//! running in parallel do not see each other.
//!
//! ```ignore
//! #[gpui::test]
//! fn the_switch_is_idle_once_settled(cx: &mut TestAppContext) {
//!     let _clock = mk_ui::motion::testing::freeze_clock();
//!     let (view, vcx) = mk_ui::testing::open_window(cx, |_, _| MyView::default());
//!     mk_ui::testing::click_id(vcx, "switch");            // starts a 450 ms tween
//!     mk_ui::motion::testing::settle(vcx);                // advances time, renders until quiet
//!     mk_ui::motion::testing::assert_idle(vcx);           // re-renders: 0 frames requested
//! }
//! ```
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::cell::Cell;
use std::time::{Duration, Instant};

use gpui::VisualTestContext;

use super::frames_requested;

thread_local! {
    static FROZEN: Cell<Option<Instant>> = const { Cell::new(None) };
    static FORCED_REDUCED: Cell<Option<bool>> = const { Cell::new(None) };
}

pub(crate) fn frozen_now() -> Option<Instant> {
    FROZEN.with(Cell::get)
}

pub(crate) fn forced_reduced_motion() -> Option<bool> {
    FORCED_REDUCED.with(Cell::get)
}

/// Counts the frames requested through [`request_frame`](super::request_frame) since it was made.
///
/// ```
/// let probe = mk_ui::motion::testing::FrameProbe::start();
/// assert_eq!(probe.requested(), 0);
/// ```
#[derive(Clone, Copy, Debug)]
pub struct FrameProbe {
    base: u64,
}

impl FrameProbe {
    pub fn start() -> Self {
        Self {
            base: frames_requested(),
        }
    }

    /// Frame requests since [`FrameProbe::start`].
    pub fn requested(&self) -> u64 {
        frames_requested().wrapping_sub(self.base)
    }

    /// Panics when any frame was requested since [`FrameProbe::start`].
    #[track_caller]
    pub fn assert_none(&self, what: &str) {
        let n = self.requested();
        assert_eq!(n, 0, "{what}: {n} animation frame(s) requested at rest");
    }
}

/// Renders the window once more, like a frame of the real frame clock (the test platform never
/// runs the frame callbacks, so a view that asked for a frame is not re-rendered by itself).
pub fn render_frame(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// Renders the window a few times and panics if any render asked for an animation frame: the
/// "0 frames at rest" acceptance check (`docs/plan-de-port.md`).
#[track_caller]
pub fn assert_idle(cx: &mut VisualTestContext) {
    let probe = FrameProbe::start();
    for _ in 0..3 {
        render_frame(cx);
    }
    probe.assert_none("assert_idle");
}

/// Lets every animation finish: advances the frozen clock (if frozen) by 100 ms per frame and
/// renders until a frame asks for no other. Panics if it is still asking after 10 s of frames.
#[track_caller]
pub fn settle(cx: &mut VisualTestContext) {
    for _ in 0..100 {
        if frozen_now().is_some() {
            advance(Duration::from_millis(100));
        }
        let probe = FrameProbe::start();
        render_frame(cx);
        if probe.requested() == 0 {
            return;
        }
    }
    panic!("settle: still requesting animation frames after 100 frames");
}

/// Freezes [`now`](super::now) on this thread at the current instant until the guard drops.
#[must_use = "the clock unfreezes when the guard is dropped"]
pub fn freeze_clock() -> ClockGuard {
    let previous = FROZEN.with(|f| f.replace(Some(Instant::now())));
    ClockGuard { previous }
}

/// Moves the frozen clock forward (freezes it first if needed, for the rest of the thread).
pub fn advance(by: Duration) {
    FROZEN.with(|f| f.set(Some(f.get().unwrap_or_else(Instant::now) + by)));
}

/// Restores the previous clock on drop (see [`freeze_clock`]).
#[derive(Debug)]
pub struct ClockGuard {
    previous: Option<Instant>,
}

impl Drop for ClockGuard {
    fn drop(&mut self) {
        FROZEN.with(|f| f.set(self.previous));
    }
}

/// Forces [`reduced_motion`](super::reduced_motion) on this thread until the guard drops (the
/// process-wide preference and the system setting are left alone).
#[must_use = "the override ends when the guard is dropped"]
pub fn reduced_motion_override(reduced: bool) -> ReducedMotionGuard {
    let previous = FORCED_REDUCED.with(|f| f.replace(Some(reduced)));
    ReducedMotionGuard { previous }
}

/// Restores the previous override on drop (see [`reduced_motion_override`]).
#[derive(Debug)]
pub struct ReducedMotionGuard {
    previous: Option<bool>,
}

impl Drop for ReducedMotionGuard {
    fn drop(&mut self) {
        FORCED_REDUCED.with(|f| f.set(self.previous));
    }
}
