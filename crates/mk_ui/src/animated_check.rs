//! Animated check mark: draws a stroke with [`DrawPath`] over [`ANIMATED_CHECK_DURATION`]
//! (`SIGNATURE`) and then settles to the crisp pixel-art [`Icon::Check`] with zero idle frames.

use std::time::{Duration, Instant};

use gpui::{App, Hsla, IntoElement, ParentElement, Pixels, RenderOnce, Styled, Window, div, px};
use mk_icons::{Icon, icon};

use crate::motion::{self, DrawPath, ease};

/// Duration of the stroke draw-in before swapping to the crisp [`Icon::Check`] glyph.
pub const ANIMATED_CHECK_DURATION: Duration = Duration::from_millis(300);

/// Returns `true` when the animated check has finished (or has nothing to animate) at `at`:
/// `started.is_none()`, [`motion::reduced_motion()`], or elapsed time `>= ANIMATED_CHECK_DURATION`.
pub fn animated_check_done_at(started: Option<Instant>, at: Instant) -> bool {
    match started {
        None => true,
        Some(s) => {
            motion::reduced_motion() || at.saturating_duration_since(s) >= ANIMATED_CHECK_DURATION
        }
    }
}

/// Check mark that draws itself in with [`DrawPath`] over 300 ms (`ease::SIGNATURE`) and then
/// swaps to the crisp pixel-art [`Icon::Check`], requesting zero frames at rest.
///
/// ```
/// use std::time::Instant;
/// use gpui::px;
/// use mk_theme::Theme;
/// use mk_ui::animated_check::{ANIMATED_CHECK_DURATION, AnimatedCheck, animated_check_done_at};
///
/// let theme = Theme::dark();
/// let check = AnimatedCheck::new(theme.colors.success.into())
///     .size(px(16.0))
///     .stroke_width(px(2.0))
///     .animate_from(None);
/// assert!(animated_check_done_at(None, Instant::now()));
/// # let _ = (check, ANIMATED_CHECK_DURATION);
/// ```
#[derive(Clone, Copy, Debug, IntoElement)]
pub struct AnimatedCheck {
    color: Hsla,
    size: Pixels,
    stroke_width: Pixels,
    started: Option<Instant>,
}

impl AnimatedCheck {
    /// Creates an [`AnimatedCheck`] in `color` (defaults: `16 px` box, `2 px` stroke, at rest).
    pub fn new(color: Hsla) -> Self {
        Self {
            color,
            size: px(16.0),
            stroke_width: px(2.0),
            started: None,
        }
    }

    /// Side length of the fixed square container (default `16 px`).
    #[must_use]
    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// Stroke width used during the [`DrawPath`] draw-in phase (default `2 px`).
    #[must_use]
    pub fn stroke_width(mut self, width: Pixels) -> Self {
        self.stroke_width = width;
        self
    }

    /// Starts the draw-in animation from `started` (`None` paints the resting [`Icon::Check`]).
    #[must_use]
    pub fn animate_from(mut self, started: impl Into<Option<Instant>>) -> Self {
        self.started = started.into();
        self
    }

    /// Alias for [`AnimatedCheck::animate_from`].
    #[must_use]
    pub fn started(self, started: impl Into<Option<Instant>>) -> Self {
        self.animate_from(started)
    }
}

impl RenderOnce for AnimatedCheck {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let now = motion::now();
        if let Some(started) = self.started
            && !animated_check_done_at(Some(started), now)
        {
            return div()
                .relative()
                .flex_none()
                .size(self.size)
                .child(
                    DrawPath::check(self.color)
                        .width(self.stroke_width)
                        .animate(Some(started), ANIMATED_CHECK_DURATION, ease::SIGNATURE),
                )
                .into_any_element();
        }

        div()
            .flex_none()
            .size(self.size)
            .flex()
            .items_center()
            .justify_center()
            .child(icon(Icon::Check, f32::from(self.size), self.color))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
    };
    use crate::testing::open_window;

    const GREEN: Hsla = Hsla {
        h: 0.38,
        s: 0.65,
        l: 0.55,
        a: 1.0,
    };

    #[test]
    fn animated_check_done_at_tracks_none_and_duration() {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let t0 = motion::now();

        assert!(animated_check_done_at(None, t0));
        assert!(!animated_check_done_at(Some(t0), t0));
        assert!(!animated_check_done_at(
            Some(t0),
            t0 + Duration::from_millis(299)
        ));
        assert!(animated_check_done_at(
            Some(t0),
            t0 + ANIMATED_CHECK_DURATION
        ));
        assert!(animated_check_done_at(
            Some(t0),
            t0 + Duration::from_millis(500)
        ));
    }

    #[test]
    fn reduced_motion_completes_animated_check_immediately() {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let t0 = motion::now();

        assert!(animated_check_done_at(Some(t0), t0));
    }

    struct Host {
        started: Option<Instant>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().child(
                AnimatedCheck::new(GREEN)
                    .size(px(16.0))
                    .stroke_width(px(2.0))
                    .animate_from(self.started),
            )
        }
    }

    #[gpui::test]
    fn requests_frames_only_while_drawing_and_is_idle_at_rest(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| Host { started: None });
        assert_idle(vcx);

        let t0 = motion::now();
        view.update(vcx, |h, cx| {
            h.started = Some(t0);
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);

        advance(Duration::from_millis(150));
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);

        advance(Duration::from_millis(150));
        render_frame(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_requests_zero_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let t0 = motion::now();
        let (_view, vcx) = open_window(cx, |_, _| Host { started: Some(t0) });
        assert_idle(vcx);
    }
}
