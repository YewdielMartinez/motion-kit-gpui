//! [`Tween`]: an interruptible eased value.

use std::time::{Duration, Instant};

use gpui::Window;
use mk_theme::motion::Ease;

use super::{Lerp, now, progress, reduced_motion, request_frame};

/// A value that eases from where it is toward a target over a duration (the web kit's GSAP tween,
/// e.g. `slideIndicator`, the switch thumb, a colour change). Keep it in the entity that renders it.
///
/// - [`Tween::to`] **retargets from the value at this instant**, so interrupting a running tween
///   never jumps; calling it again with the same target is a no-op (safe to call from `render`).
/// - The curve may overshoot (`SWATCH`, `CLICK`, `POP`): [`Tween::value`] applies the full
///   `solve(t)`, and [`Lerp`] extrapolates past the target.
/// - [`Tween::tick`] (in `render`) returns the value and asks for the next frame only while running.
/// - Under [`reduced_motion`](super::reduced_motion) it jumps straight to the target.
///
/// ```
/// use gpui::{Bounds, point, px, size};
/// use mk_ui::motion::{Tween, duration, ease};
///
/// let first = Bounds::new(point(px(0.), px(0.)), size(px(60.), px(28.)));
/// let second = Bounds::new(point(px(64.), px(0.)), size(px(80.), px(28.)));
/// let mut pill = Tween::new(first);
/// pill.to(second, duration::BASE, ease::SWATCH);
/// assert_eq!(pill.target(), second);
/// // in render: `let rect = pill.tick(window);`
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Tween<T> {
    from: T,
    to: T,
    start: Instant,
    dur: Duration,
    ease: Ease,
}

impl<T: Lerp + PartialEq> Tween<T> {
    /// A tween at rest on `value`.
    pub fn new(value: T) -> Self {
        Self {
            from: value,
            to: value,
            start: now(),
            dur: Duration::ZERO,
            ease: mk_theme::motion::ease::SWATCH,
        }
    }

    /// Animates toward `target` over `dur` with `ease`, starting from the value painted now.
    /// A no-op when `target` is already the target (running or not).
    pub fn to(&mut self, target: T, dur: Duration, ease: Ease) {
        self.to_at(target, dur, ease, now());
    }

    /// [`Tween::to`] at an explicit instant (tests, or several tweens started together).
    pub fn to_at(&mut self, target: T, dur: Duration, ease: Ease, at: Instant) {
        if target == self.to {
            return;
        }
        if reduced_motion() || dur.is_zero() {
            self.set(target);
            return;
        }
        self.from = self.value_at(at);
        self.to = target;
        self.start = at;
        self.dur = dur;
        self.ease = ease;
    }

    /// Jumps to `value` with no animation (initial layout, reduced motion, a reset).
    pub fn set(&mut self, value: T) {
        self.from = value;
        self.to = value;
        self.dur = Duration::ZERO;
    }

    /// The value now (with the curve's overshoot).
    pub fn value(&self) -> T {
        self.value_at(now())
    }

    /// The value at `at`.
    pub fn value_at(&self, at: Instant) -> T {
        let t = self.progress_at(at);
        if t >= 1.0 {
            return self.to;
        }
        T::lerp(self.from, self.to, self.ease.solve(t))
    }

    /// Linear progress `0..=1` of the current run (`1.0` at rest).
    pub fn progress_at(&self, at: Instant) -> f32 {
        if self.dur.is_zero() {
            return 1.0;
        }
        progress(self.start, self.dur, at)
    }

    /// Where it is going (equals the value at rest).
    pub fn target(&self) -> T {
        self.to
    }

    /// Whether it is still moving now.
    pub fn is_running(&self) -> bool {
        self.is_running_at(now())
    }

    /// Whether it is still moving at `at`.
    pub fn is_running_at(&self, at: Instant) -> bool {
        self.progress_at(at) < 1.0
    }

    /// For `render`: the value now, plus a frame request while it is still running. At rest it asks
    /// for nothing.
    pub fn tick(&self, window: &Window) -> T {
        let at = now();
        if self.is_running_at(at) {
            request_frame(window);
        }
        self.value_at(at)
    }
}

impl<T: Lerp + PartialEq + Default> Default for Tween<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}
