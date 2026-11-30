//! Lote 1b: `collapse`, the web `collapse(el)` (Melonmind `today-appt-item-out`): a removed row
//! folds away. Height (with its padding and margin, which live inside the clipped box here), and
//! opacity go to 0 in 250 ms with `power2.in`; the web adds a blur that gpui cannot do.

use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder;
use gpui::{Div, IntoElement, ParentElement, Pixels, Styled, div, px};

use super::internal::{drive_frames, power2_in, run_progress};
use super::now;
use super::progress;

/// Length of the fold (250 ms, `--mk-dur-fast`).
pub const COLLAPSE_DURATION: Duration = Duration::from_millis(250);

/// How folded the row is at `at`, `0.0` (open) to `1.0` (gone), on `power2.in`: `0.0` for `None`
/// (not collapsing); `1.0` once finished and under reduced motion (final state at once).
///
/// ```
/// use std::time::{Duration, Instant};
/// use mk_ui::motion::collapse_amount_at;
/// let t0 = Instant::now();
/// assert_eq!(collapse_amount_at(None, t0), 0.0);
/// assert_eq!(collapse_amount_at(Some(t0), t0 + Duration::from_secs(1)), 1.0);
/// ```
pub fn collapse_amount_at(started: Option<Instant>, at: Instant) -> f32 {
    match started {
        None => 0.0,
        Some(s) => power2_in(progress(s, COLLAPSE_DURATION, at)),
    }
}

/// Height (px) of a row of natural height `height` at `at`: `height * (1 - amount)`.
///
/// ```
/// use std::time::{Duration, Instant};
/// use mk_ui::motion::collapse_height_at;
/// let t0 = Instant::now();
/// assert_eq!(collapse_height_at(48.0, None, t0), 48.0);
/// assert_eq!(collapse_height_at(48.0, Some(t0), t0 + Duration::from_secs(1)), 0.0);
/// ```
pub fn collapse_height_at(height: f32, started: Option<Instant>, at: Instant) -> f32 {
    height * (1.0 - collapse_amount_at(started, at))
}

/// Whether the fold that started at `started` has finished (or reduced motion is on): the
/// moment to remove the row from the model's view and fire the "removed" callback. `false` for
/// `None`.
pub fn collapse_done_at(started: Option<Instant>, at: Instant) -> bool {
    started.is_some_and(|s| progress(s, COLLAPSE_DURATION, at) >= 1.0)
}

/// [`collapse_done_at`] at the motion clock.
pub fn collapse_done(started: Option<Instant>) -> bool {
    collapse_done_at(started, now())
}

/// Folds `el` away: a clipped box whose height goes from `height` (the row's natural height,
/// padding and margins included) to 0 while it fades, in 250 ms with `power2.in`. Keep `started`
/// (an `Option<Instant>` from [`now`](super::now)) in the state and set it when the row is
/// removed; the model changes **now** (the row is already removed from the data), the fold only
/// decorates. Drop the element once [`collapse_done`] is true. Asks for frames while it runs only;
/// under reduced motion it is folded at once.
///
/// `None` is "open": the row keeps its natural layout (no fixed height).
///
/// ```
/// use std::time::Instant;
/// use gpui::{div, px, ParentElement, Styled};
/// use mk_ui::motion::{collapse, collapse_done, now};
///
/// let removed_at: Option<Instant> = Some(now());
/// let row = collapse(div().h(px(48.)).child("Invoice 2041"), px(48.), removed_at);
/// // In `render`: skip the row altogether when `collapse_done(removed_at)`.
/// # let _ = (row, collapse_done(removed_at));
/// ```
pub fn collapse(el: impl IntoElement, height: Pixels, started: Option<Instant>) -> Div {
    let at = now();
    let amount = collapse_amount_at(started, at);
    let running = run_progress(started, COLLAPSE_DURATION, at).is_some();
    div()
        .flex()
        .flex_col()
        .overflow_hidden()
        .when(amount > 0.0, |d| {
            d.h(px(collapse_height_at(f32::from(height), started, at)))
                .opacity(1.0 - amount)
        })
        .child(div().flex_none().child(el))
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
    fn folds_in_250_ms_with_power2_in() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        assert_eq!(collapse_amount_at(Some(t0), t0), 0.0);
        assert_eq!(collapse_height_at(48.0, Some(t0), t0), 48.0);
        // power2.in is slow at first: half the time is an eighth of the fold.
        let half = collapse_amount_at(Some(t0), t0 + ms(125));
        assert!((half - 0.125).abs() < 1e-3, "{half}");
        assert!((collapse_height_at(48.0, Some(t0), t0 + ms(125)) - 42.0).abs() < 0.1);
        assert_eq!(collapse_amount_at(Some(t0), t0 + ms(250)), 1.0);
        assert_eq!(collapse_height_at(48.0, Some(t0), t0 + ms(250)), 0.0);
        assert!(!collapse_done_at(Some(t0), t0 + ms(249)));
        assert!(collapse_done_at(Some(t0), t0 + ms(250)));
        assert!(!collapse_done_at(None, t0 + ms(9000)));
        assert_eq!(collapse_amount_at(None, t0 + ms(9000)), 0.0);
    }

    #[test]
    fn reduced_motion_folds_at_once() {
        let _r = reduced_motion_override(true);
        let t0 = now();
        assert_eq!(collapse_amount_at(Some(t0), t0), 1.0);
        assert!(collapse_done_at(Some(t0), t0), "callback is immediate");
        assert_eq!(collapse_amount_at(None, t0), 0.0, "not started: stays open");
    }

    struct Rows {
        removed_at: Option<Instant>,
    }

    impl Render for Rows {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(div().h(px(20.)).child("Above"))
                .child(collapse(
                    div().h(px(48.)).child("Row"),
                    px(48.),
                    self.removed_at,
                ))
        }
    }

    #[gpui::test]
    fn a_folding_row_asks_for_frames_only_while_it_runs(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Rows { removed_at: None });
        testing::assert_idle(vcx);

        view.update(vcx, |v, _| v.removed_at = Some(now()));
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert!(probe.requested() > 0);

        testing::settle(vcx);
        assert!(view.read_with(vcx, |v, _| collapse_done(v.removed_at)));
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_fold_is_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Rows { removed_at: None });
        view.update(vcx, |v, _| v.removed_at = Some(now()));
        testing::assert_idle(vcx);
    }
}
