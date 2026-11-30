//! Lote 1b: `ring_pulse`, the web `ringPulse()` (Melonmind `animation-highlight-2`): an inner ring
//! (`outline-offset: -4px`) whose width goes `0 -> 4 -> 0` px in 1 s (`power1.inOut`), drawn in
//! `--mk-accent-soft`. Used to highlight an element that just changed or was just found.

use std::time::{Duration, Instant};

use gpui::{Div, Hsla, ParentElement, Styled, div, px};

use super::now;
use super::press::{drive_frames, power1_in_out, run_progress};
use super::shake::keyframes;

/// Peak width of the ring (px).
pub const RING_PULSE_WIDTH: f32 = 4.0;
/// Length of the pulse (1 s).
pub const RING_PULSE_DURATION: Duration = Duration::from_millis(1000);

/// Width (px) of the ring of a pulse that started at `started`, at `at`: `0 -> 4 -> 0` over
/// [`RING_PULSE_DURATION`]; `0` before it, after it, and under reduced motion.
///
/// ```
/// use std::time::{Duration, Instant};
/// use mk_ui::motion::ring_pulse_width_at;
/// let t0 = Instant::now();
/// assert_eq!(ring_pulse_width_at(None, t0), 0.0);
/// assert_eq!(ring_pulse_width_at(Some(t0), t0 + Duration::from_secs(1)), 0.0);
/// // (it peaks at 4 px in the middle, unless the system asks for reduced motion)
/// let mid = ring_pulse_width_at(Some(t0), t0 + Duration::from_millis(500));
/// assert!(mid == 0.0 || (mid - 4.0).abs() < 1e-3);
/// ```
pub fn ring_pulse_width_at(started: Option<Instant>, at: Instant) -> f32 {
    let Some(t) = run_progress(started, RING_PULSE_DURATION, at) else {
        return 0.0;
    };
    keyframes(&[0.0, RING_PULSE_WIDTH, 0.0], power1_in_out(t))
}

/// An inner ring that swells to 4 px and fades back in 1 s. Put it **inside** the element it
/// highlights (that element needs `relative()`): it is an absolute overlay over the whole box,
/// with a border of the animated width in `color` (use `theme.selected_fill()`, the web
/// `--mk-accent-soft`), and does not intercept the mouse. Chain `.rounded(..)` to match the
/// element's corners.
///
/// Keep `started` (an `Option<Instant>` from [`now`](super::now)) in the state and set it when the
/// event happens. At rest the overlay has no border and asks for nothing; under reduced motion it
/// never shows.
///
/// ```
/// use std::time::Instant;
/// use gpui::{div, px, ParentElement, Styled};
/// use mk_theme::Theme;
/// use mk_ui::motion::{now, ring_pulse};
///
/// let theme = Theme::dark();
/// let pulsed_at: Option<Instant> = Some(now());
/// let row = div()
///     .relative()
///     .rounded(px(8.))
///     .child("Row")
///     .child(ring_pulse(pulsed_at, theme.selected_fill()).rounded(px(8.)));
/// # let _ = row;
/// ```
pub fn ring_pulse(started: Option<Instant>, color: impl Into<Hsla>) -> Div {
    let at = now();
    let w = ring_pulse_width_at(started, at);
    let running = run_progress(started, RING_PULSE_DURATION, at).is_some();
    let mut ring = div().absolute().top_0().left_0().size_full();
    if w > 0.0 {
        let width = px(w).into();
        let style = ring.style();
        style.border_widths.top = Some(width);
        style.border_widths.right = Some(width);
        style.border_widths.bottom = Some(width);
        style.border_widths.left = Some(width);
        style.border_color = Some(color.into());
    }
    ring.children(drive_frames(running))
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
    fn swells_to_four_px_at_half_time_and_returns_to_zero() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        assert_eq!(ring_pulse_width_at(Some(t0), t0), 0.0);
        let mid = ring_pulse_width_at(Some(t0), t0 + ms(500));
        assert!((mid - 4.0).abs() < 1e-3, "{mid}");
        let quarter = ring_pulse_width_at(Some(t0), t0 + ms(250));
        assert!(quarter > 0.0 && quarter < 4.0, "{quarter}");
        // Symmetric around the middle.
        let after = ring_pulse_width_at(Some(t0), t0 + ms(750));
        assert!((after - quarter).abs() < 1e-3, "{quarter} vs {after}");
        assert_eq!(ring_pulse_width_at(Some(t0), t0 + ms(1000)), 0.0);
        assert_eq!(ring_pulse_width_at(Some(t0), t0 + ms(9000)), 0.0);
        assert_eq!(ring_pulse_width_at(None, t0 + ms(500)), 0.0);
        for t in (0..1000).step_by(20) {
            let w = ring_pulse_width_at(Some(t0), t0 + ms(t));
            assert!((0.0..=4.0 + 1e-4).contains(&w), "{w}");
        }
    }

    #[test]
    fn reduced_motion_never_shows_the_ring() {
        let _r = reduced_motion_override(true);
        let t0 = now();
        for t in (0..1000).step_by(100) {
            assert_eq!(ring_pulse_width_at(Some(t0), t0 + ms(t)), 0.0);
        }
    }

    struct Row {
        pulsed_at: Option<Instant>,
    }

    impl Render for Row {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(
                div()
                    .relative()
                    .w(px(200.))
                    .h(px(40.))
                    .child("Row")
                    .child(ring_pulse(self.pulsed_at, gpui::hsla(0.6, 1.0, 0.5, 0.4))),
            )
        }
    }

    #[gpui::test]
    fn a_pulsing_row_asks_for_frames_only_while_it_runs(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Row { pulsed_at: None });
        testing::assert_idle(vcx);

        view.update(vcx, |v, _| v.pulsed_at = Some(now()));
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert!(probe.requested() > 0);

        testing::settle(vcx);
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_pulse_is_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Row { pulsed_at: None });
        view.update(vcx, |v, _| v.pulsed_at = Some(now()));
        testing::assert_idle(vcx);
    }
}
