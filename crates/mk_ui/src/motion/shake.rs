//! Lote 1b: `shake`, the web error shake (`shake(el, 4)`): `x: [0, -4, 4, -4, 0]` in 500 ms with
//! the `SHAKE` curve. For form fields the kit uses +-5 px in 300 ms ([`SHAKE_FIELD_AMPLITUDE`],
//! [`SHAKE_FIELD_DURATION`]).
//!
//! GSAP keyframes: the tween's `ease` (`SHAKE`) maps the whole run, and `easeEach`
//! (`power1.inOut`) eases each of the four legs. [`keyframes`] reproduces that so the same numbers
//! come out here.

use std::time::{Duration, Instant};

use gpui::{Div, IntoElement, ParentElement, Styled, div, px};
use mk_theme::motion::ease;

use super::now;
use super::press::{drive_frames, power1_in_out, run_progress};

/// Distance of the web `shake()` (px).
pub const SHAKE_AMPLITUDE: f32 = 4.0;
/// Length of the web `shake()` (500 ms).
pub const SHAKE_DURATION: Duration = Duration::from_millis(500);
/// Distance of the shake of an invalid form field (px).
pub const SHAKE_FIELD_AMPLITUDE: f32 = 5.0;
/// Length of the shake of an invalid form field (300 ms).
pub const SHAKE_FIELD_DURATION: Duration = Duration::from_millis(300);

/// GSAP `keyframes: [v0, v1, ..]` at overall progress `p` (`0..=1`): the values are evenly spaced
/// in time and each leg eases with `power1.inOut`.
pub(crate) fn keyframes(values: &[f32], p: f32) -> f32 {
    let legs = values.len().saturating_sub(1);
    let Some(&last) = values.last() else {
        return 0.0;
    };
    if legs == 0 || p >= 1.0 {
        return last;
    }
    let pos = p.clamp(0.0, 1.0) * legs as f32;
    let i = (pos.floor() as usize).min(legs - 1);
    let local = power1_in_out(pos - i as f32);
    values[i] + (values[i + 1] - values[i]) * local
}

/// Horizontal offset (px) of a shake of `amplitude` and `duration` that started at `started`, at
/// `at`: `0` before it, after it, and under reduced motion.
///
/// ```
/// use std::time::{Duration, Instant};
/// use mk_ui::motion::shake_offset_at;
/// let t0 = Instant::now();
/// let d = Duration::from_millis(500);
/// assert_eq!(shake_offset_at(None, 4.0, d, t0), 0.0);
/// assert_eq!(shake_offset_at(Some(t0), 4.0, d, t0 + d), 0.0);
/// // (mid-shake the offset stays within +-amplitude)
/// assert!(shake_offset_at(Some(t0), 4.0, d, t0 + d / 3).abs() <= 4.0);
/// ```
pub fn shake_offset_at(
    started: Option<Instant>,
    amplitude: f32,
    duration: Duration,
    at: Instant,
) -> f32 {
    let Some(t) = run_progress(started, duration, at) else {
        return 0.0;
    };
    // The curve overshoots past 1 near the end; the last keyframe (0) is where it rests.
    let p = ease::SHAKE.solve(t).clamp(0.0, 1.0);
    keyframes(&[0.0, -amplitude, amplitude, -amplitude, 0.0], p)
}

/// Wraps `el` in the error shake of the web kit: 4 px left, right, left and back in 500 ms with
/// `SHAKE`. Keep `started` (an `Option<Instant>` from [`now`](super::now)) in the control's state
/// and set it when the input turns invalid; the model and callbacks are not affected, the shake only
/// decorates. It asks for frames while it runs and nothing at rest; under reduced motion it never
/// moves (show the invalid state with colour and text instead).
///
/// The result is a `div` the offset is applied to with `relative().left(..)`, so the layout of its
/// siblings does not move.
///
/// ```
/// use std::time::Instant;
/// use gpui::{div, ParentElement};
/// use mk_ui::motion::{now, shake};
///
/// // On validation failure: `self.shaken_at = Some(now());`
/// let shaken_at: Option<Instant> = Some(now());
/// let field = shake(div().child("Email"), shaken_at, 4.0);
/// # let _ = field;
/// ```
pub fn shake(el: impl IntoElement, started: Option<Instant>, amplitude: f32) -> Div {
    shake_with(el, started, amplitude, SHAKE_DURATION)
}

/// [`shake`] with an explicit duration: `shake_with(el, started, SHAKE_FIELD_AMPLITUDE,
/// SHAKE_FIELD_DURATION)` is the shake of an invalid form field.
pub fn shake_with(
    el: impl IntoElement,
    started: Option<Instant>,
    amplitude: f32,
    duration: Duration,
) -> Div {
    let at = now();
    let x = shake_offset_at(started, amplitude, duration, at);
    let running = run_progress(started, duration, at).is_some();
    div()
        .relative()
        .left(px(x))
        .child(el)
        .children(drive_frames(running))
}

#[cfg(test)]
mod tests {
    use gpui::{Context, IntoElement, ParentElement, Render, Styled, TestAppContext, Window};
    use gpui::{div, px};

    use super::super::testing::{self, FrameProbe, freeze_clock, reduced_motion_override};
    use super::*;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn keyframes_hit_each_value_at_even_spacing() {
        let v = [0.0, -4.0, 4.0, -4.0, 0.0];
        for (i, want) in v.iter().enumerate() {
            let got = keyframes(&v, i as f32 / 4.0);
            assert!((got - want).abs() < 1e-5, "leg {i}: {got} vs {want}");
        }
        // Eased legs: a quarter of the way into a leg is less than a quarter of the distance.
        let q = keyframes(&[0.0, 1.0], 0.25);
        assert!(q < 0.25 && q > 0.0, "{q}");
        assert_eq!(keyframes(&[], 0.5), 0.0);
        assert_eq!(keyframes(&[3.0], 0.5), 3.0);
    }

    #[test]
    fn shakes_left_right_left_and_rests_at_zero() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        assert_eq!(shake_offset_at(Some(t0), 4.0, SHAKE_DURATION, t0), 0.0);
        let samples: Vec<f32> = (0..=500)
            .step_by(5)
            .map(|t| shake_offset_at(Some(t0), 4.0, SHAKE_DURATION, t0 + ms(t)))
            .collect();
        assert!(samples.iter().all(|x| x.abs() <= 4.0 + 1e-4), "{samples:?}");
        assert!(samples.iter().any(|&x| x < -3.5), "reaches -4");
        assert!(samples.iter().any(|&x| x > 3.5), "reaches +4");
        // Order: first goes left (negative), later right, then left again.
        let first_neg = samples.iter().position(|&x| x < -1.0);
        let first_pos = samples.iter().position(|&x| x > 1.0);
        assert!(first_neg < first_pos, "left first");
        let last = *samples.last().unwrap();
        assert!(last.abs() < 1e-4, "ends at rest, got {last}");
        assert_eq!(
            shake_offset_at(Some(t0), 4.0, SHAKE_DURATION, t0 + ms(900)),
            0.0
        );
    }

    #[test]
    fn field_shake_is_five_px_in_300_ms() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        let peak = (0..=300)
            .step_by(2)
            .map(|t| {
                shake_offset_at(
                    Some(t0),
                    SHAKE_FIELD_AMPLITUDE,
                    SHAKE_FIELD_DURATION,
                    t0 + ms(t),
                )
                .abs()
            })
            .fold(0.0, f32::max);
        assert!(peak > 4.5 && peak <= 5.0 + 1e-4, "{peak}");
        assert_eq!(
            shake_offset_at(
                Some(t0),
                SHAKE_FIELD_AMPLITUDE,
                SHAKE_FIELD_DURATION,
                t0 + ms(300)
            ),
            0.0
        );
    }

    #[test]
    fn reduced_motion_never_moves() {
        let _r = reduced_motion_override(true);
        let t0 = now();
        for t in (0..500).step_by(50) {
            assert_eq!(
                shake_offset_at(Some(t0), 4.0, SHAKE_DURATION, t0 + ms(t)),
                0.0
            );
        }
    }

    struct Field {
        shaken_at: Option<Instant>,
    }

    impl Render for Field {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(shake(
                div().w(px(120.)).h(px(32.)).child("Email"),
                self.shaken_at,
                SHAKE_AMPLITUDE,
            ))
        }
    }

    #[gpui::test]
    fn a_shaking_field_asks_for_frames_only_while_it_runs(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Field { shaken_at: None });
        testing::assert_idle(vcx);

        view.update(vcx, |v, _| v.shaken_at = Some(now()));
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert!(probe.requested() > 0);

        testing::settle(vcx);
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_shake_is_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Field { shaken_at: None });
        view.update(vcx, |v, _| v.shaken_at = Some(now()));
        testing::assert_idle(vcx);
    }
}
