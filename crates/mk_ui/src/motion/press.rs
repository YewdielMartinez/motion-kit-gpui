//! Lote 1b: `press_squash`, the web `press()` (`buttonClickAnimation`): the control squashes to
//! `scaleX .95 / scaleY .90` in 100 ms (`power2.out`) and springs back in 500 ms with `CLICK`
//! (which overshoots, so it stretches a hair past its size before settling).
//!
//! gpui has no general transform, so the squash is a **size** change: a fixed outer box (the size
//! the control has at rest) with an inner box inset by `dx = w * (1 - sx) / 2`,
//! `dy = h * (1 - sy) / 2` (`docs/teoria-de-diseno.md` §8.3). Text and icons stay centred in the
//! shrinking box (they are not scaled; at -5 % it is not visible).
//!
//! Also home of the small helpers the other lote 1b files share (`pub(crate)`): the GSAP easings
//! the web uses by name, [`run_progress`], [`drive_frames`] and [`scaled_box`].

use std::time::{Duration, Instant};

use gpui::{Div, IntoElement, ParentElement, Pixels, Size, Styled, canvas, div, px};
use mk_theme::motion::ease;

use super::{progress, request_frame};

/// Scale on x at the bottom of the press (`scaleX: .95`).
pub const PRESS_SQUASH_X: f32 = 0.95;
/// Scale on y at the bottom of the press (`scaleY: .9`).
pub const PRESS_SQUASH_Y: f32 = 0.90;
/// Time to reach the bottom of the press (100 ms, `power2.out`).
pub const PRESS_DOWN: Duration = Duration::from_millis(100);
/// Time to come back (500 ms, `CLICK`).
pub const PRESS_UP: Duration = Duration::from_millis(500);
/// The whole gesture: [`PRESS_DOWN`] + [`PRESS_UP`] (600 ms).
pub const PRESS_TOTAL: Duration = Duration::from_millis(600);

/// GSAP `power2.out` (a cubic ease-out): `1 - (1 - t)^3`.
pub(crate) fn power2_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// GSAP `power2.in` (a cubic ease-in): `t^3`.
pub(crate) fn power2_in(t: f32) -> f32 {
    t.clamp(0.0, 1.0).powi(3)
}

/// GSAP `power1.inOut` (a quadratic ease-in-out).
pub(crate) fn power1_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        2.0 * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
    }
}

/// Linear progress of an event-started effect that is **still running** at `at`: `None` when it
/// was never started, has finished, or reduced motion is on (final state at once).
pub(crate) fn run_progress(start: Option<Instant>, total: Duration, at: Instant) -> Option<f32> {
    let p = progress(start?, total, at);
    (p < 1.0).then_some(p)
}

/// A zero-size child that asks for the next frame while it is painted: add it to an element only
/// while its effect runs, so a view at rest asks for nothing.
pub(crate) fn drive_frames(running: bool) -> Option<impl IntoElement> {
    running.then(|| {
        canvas(|_, _, _| (), |_, (), window, _| request_frame(window))
            .absolute()
            .w(px(0.0))
            .h(px(0.0))
    })
}

/// A box of fixed `size` whose content is shrunk (or grown, for an overshoot) to `sx` / `sy` of it,
/// centred: the inner box is inset by `size * (1 - s) / 2`. `el` must fill its box
/// (`size_full()`), or it keeps its own size and only the box around it changes.
pub(crate) fn scaled_box(el: impl IntoElement, size: Size<Pixels>, sx: f32, sy: f32) -> Div {
    let dx = size.width * ((1.0 - sx) / 2.0);
    let dy = size.height * ((1.0 - sy) / 2.0);
    div()
        .relative()
        .flex_none()
        .w(size.width)
        .h(size.height)
        .child(
            div()
                .absolute()
                .left(dx)
                .right(dx)
                .top(dy)
                .bottom(dy)
                .flex()
                .child(el),
        )
}

/// How much a control is squashed: `1.0` is its normal size. `x` and `y` can pass `1.0` briefly
/// while it springs back (the `CLICK` overshoot).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Squash {
    pub x: f32,
    pub y: f32,
}

impl Squash {
    /// No squash.
    pub const REST: Self = Self { x: 1.0, y: 1.0 };

    /// Whether this is the resting size exactly (nothing to draw, no frames needed).
    pub fn is_rest(self) -> bool {
        self == Self::REST
    }

    /// The per-side insets that give a control of `size` this squash:
    /// `(w * (1 - x) / 2, h * (1 - y) / 2)`. Negative while it overshoots.
    ///
    /// ```
    /// use gpui::{px, size};
    /// use mk_ui::motion::Squash;
    /// let (dx, dy) = Squash { x: 0.95, y: 0.90 }.inset(size(px(100.), px(40.)));
    /// assert!((f32::from(dx) - 2.5).abs() < 1e-4 && (f32::from(dy) - 2.0).abs() < 1e-4);
    /// ```
    pub fn inset(self, size: Size<Pixels>) -> (Pixels, Pixels) {
        (
            size.width * ((1.0 - self.x) / 2.0),
            size.height * ((1.0 - self.y) / 2.0),
        )
    }
}

/// The squash `at` an instant, for a press that started at `pressed_at` (`None`: no press yet).
/// [`Squash::REST`] before the press, after [`PRESS_TOTAL`], and always under reduced motion.
///
/// A press during a running one restarts the gesture from rest (the web kills the tween and goes
/// down from the current scale; the difference is at most 5 % / 10 % for 100 ms).
///
/// ```
/// use std::time::{Duration, Instant};
/// use mk_ui::motion::{Squash, squash_at};
/// let t0 = Instant::now();
/// let bottom = squash_at(Some(t0), t0 + Duration::from_millis(100));
/// // (at the bottom of the press, unless the system asks for reduced motion)
/// assert!(bottom == Squash::REST || (bottom.x - 0.95).abs() < 1e-3);
/// assert_eq!(squash_at(None, t0), Squash::REST);
/// ```
pub fn squash_at(pressed_at: Option<Instant>, at: Instant) -> Squash {
    let Some(p) = run_progress(pressed_at, PRESS_TOTAL, at) else {
        return Squash::REST;
    };
    let secs = p * PRESS_TOTAL.as_secs_f32();
    let down = PRESS_DOWN.as_secs_f32();
    let k = if secs < down {
        // 1 -> squashed, power2.out.
        power2_out(secs / down)
    } else {
        // squashed -> 1 with `CLICK` (may pass 1.0 before it settles).
        let t = (secs - down) / PRESS_UP.as_secs_f32();
        1.0 - ease::CLICK.solve(t)
    };
    Squash {
        x: 1.0 - (1.0 - PRESS_SQUASH_X) * k,
        y: 1.0 - (1.0 - PRESS_SQUASH_Y) * k,
    }
}

/// Whether the press that started at `pressed_at` is still running at `at` (needs frames).
pub fn squash_running(pressed_at: Option<Instant>, at: Instant) -> bool {
    run_progress(pressed_at, PRESS_TOTAL, at).is_some()
}

/// Wraps `el` in the squash of the web `press()`: a box of fixed `size` (the control's size at
/// rest) whose content is squashed to 95 % x 90 % in 100 ms and springs back in 500 ms with
/// `CLICK`. Keep `pressed_at` (an `Option<Instant>` from [`now`](super::now)) in the control's
/// state and set it on mouse down; the effect asks for frames only while it runs, so a settled
/// control costs nothing. Under reduced motion it never squashes.
///
/// `el` must fill the box (`size_full()`): the squash is the box shrinking around it, with text
/// and icon staying centred.
///
/// ```
/// use std::time::Instant;
/// use gpui::{div, px, size, Styled, ParentElement};
/// use mk_ui::motion::{now, press_squash};
///
/// // In the entity: `pressed_at: Option<Instant>`; on mouse down: `self.pressed_at = Some(now());`.
/// let pressed_at: Option<Instant> = Some(now());
/// let button = press_squash(
///     div().size_full().flex().items_center().justify_center().child("Save"),
///     size(px(96.), px(36.)),
///     pressed_at,
/// );
/// # let _ = button;
/// ```
pub fn press_squash(el: impl IntoElement, size: Size<Pixels>, pressed_at: Option<Instant>) -> Div {
    let at = super::now();
    let s = squash_at(pressed_at, at);
    scaled_box(el, size, s.x, s.y).children(drive_frames(squash_running(pressed_at, at)))
}

#[cfg(test)]
mod tests {
    use gpui::{Context, IntoElement, ParentElement, Render, Styled, TestAppContext, Window};
    use gpui::{div, px, size};

    use super::super::testing::{self, FrameProbe, freeze_clock, reduced_motion_override};
    use super::*;
    use crate::motion::now;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn squashes_to_95_by_90_in_100_ms() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        assert_eq!(squash_at(Some(t0), t0), Squash::REST);
        let bottom = squash_at(Some(t0), t0 + PRESS_DOWN);
        assert!(close(bottom.x, 0.95) && close(bottom.y, 0.90), "{bottom:?}");
        // power2.out goes down fast: halfway in time is more than halfway in depth.
        let half = squash_at(Some(t0), t0 + ms(50));
        assert!(half.y < 0.95, "{half:?}");
        // Never squashes by more than the target on the way down.
        for t in (0..=100).step_by(10) {
            let s = squash_at(Some(t0), t0 + ms(t));
            assert!(s.x >= 0.95 - 1e-4 && s.y >= 0.90 - 1e-4, "{s:?}");
        }
    }

    #[test]
    fn springs_back_with_click_overshoot_and_ends_at_rest() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        // CLICK (.37,1.42,.37,1) passes 1.0: the control stretches a hair past its size.
        let overshoot = (100..600)
            .step_by(5)
            .map(|t| squash_at(Some(t0), t0 + ms(t)))
            .any(|s| s.x > 1.0 && s.y > 1.0);
        assert!(overshoot, "CLICK must overshoot the resting size");
        assert_eq!(squash_at(Some(t0), t0 + PRESS_TOTAL), Squash::REST);
        assert_eq!(squash_at(Some(t0), t0 + ms(5000)), Squash::REST);
        assert!(squash_running(Some(t0), t0 + ms(599)));
        assert!(!squash_running(Some(t0), t0 + PRESS_TOTAL));
        assert!(!squash_running(None, t0));
    }

    #[test]
    fn inset_centres_the_squashed_box() {
        let (dx, dy) = Squash { x: 0.95, y: 0.90 }.inset(size(px(100.), px(40.)));
        assert!((f32::from(dx) - 2.5).abs() < 1e-4 && (f32::from(dy) - 2.0).abs() < 1e-4);
        let (dx, _) = Squash { x: 1.1, y: 1.0 }.inset(size(px(100.), px(40.)));
        assert!(dx < px(0.0), "overshoot grows the box");
    }

    #[test]
    fn reduced_motion_never_squashes() {
        let _r = reduced_motion_override(true);
        let t0 = now();
        assert_eq!(squash_at(Some(t0), t0 + ms(100)), Squash::REST);
        assert!(!squash_running(Some(t0), t0));
    }

    struct Pressable {
        pressed_at: Option<Instant>,
    }

    impl Render for Pressable {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(press_squash(
                div().size_full().child("Save"),
                size(px(96.), px(36.)),
                self.pressed_at,
            ))
        }
    }

    #[gpui::test]
    fn a_pressed_control_asks_for_frames_only_while_it_runs(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Pressable { pressed_at: None });
        testing::assert_idle(vcx);

        view.update(vcx, |v, _| v.pressed_at = Some(now()));
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert!(probe.requested() > 0, "a running press asks for frames");

        testing::settle(vcx);
        // `pressed_at` is still `Some(old)`: a finished effect must not ask for anything.
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_press_is_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Pressable { pressed_at: None });
        view.update(vcx, |v, _| v.pressed_at = Some(now()));
        testing::assert_idle(vcx);
    }
}
