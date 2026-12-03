//! `EmptyState`: the muted, centered "nothing here" block (icon, title, body, optional action).
//! It is the shared form of "No changes" / "This is not a repository" style messages.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Div, IntoElement, ParentElement, RenderOnce, SharedString, Window, div,
    prelude::*, px, size,
};
use mk_icons::{Icon, icon};
use mk_theme::Theme;

use crate::motion::{self, Enter, Stagger};

/// Default staggered entrance for [`EmptyState`] (`450 ms` per part, `60 ms` apart, matching web
/// `empty-state`).
pub const EMPTY_STATE_STAGGER: Stagger = Stagger::new(
    Duration::from_millis(450),
    Duration::from_millis(60),
    Duration::ZERO,
);

/// A centered message for an empty list or panel. Only the title is required.
///
/// ```
/// use mk_theme::Theme;
/// use mk_ui::{Button, EmptyState, Icon, motion};
///
/// let theme = Theme::dark();
/// let _empty = EmptyState::new(&theme, "No changes")
///     .icon(Icon::GitBranch)
///     .body("El arbol de trabajo esta limpio.")
///     .action(Button::tonal("refresh", &theme, "Actualizar").on_click(|_, _, _| {}))
///     .entered_at(Some(motion::now()));
/// ```
#[derive(IntoElement)]
pub struct EmptyState {
    theme: Theme,
    icon: Option<Icon>,
    icon_size: f32,
    title: SharedString,
    body: Option<SharedString>,
    action: Option<AnyElement>,
    padding_y: f32,
    fill: bool,
    entered_at: Option<Instant>,
    stagger: Stagger,
}

impl EmptyState {
    pub fn new(theme: &Theme, title: impl Into<SharedString>) -> Self {
        Self {
            theme: *theme,
            icon: None,
            icon_size: 32.0,
            title: title.into(),
            body: None,
            action: None,
            padding_y: 20.0,
            fill: false,
            entered_at: None,
            stagger: EMPTY_STATE_STAGGER,
        }
    }

    /// A pixel icon above the title, in `muted` (default 32 px, twice its 16 px grid).
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn icon_size(mut self, size: f32) -> Self {
        self.icon_size = size;
        self
    }

    /// The explanation under the title (`muted`, small, wraps).
    pub fn body(mut self, body: impl Into<SharedString>) -> Self {
        self.body = Some(body.into());
        self
    }

    /// The one thing the user can do about it (usually a `Button`).
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }

    /// Vertical padding in px (default 20).
    pub fn padding_y(mut self, px: f32) -> Self {
        self.padding_y = px;
        self
    }

    /// Fills the available height and centers vertically (a whole empty panel) instead of
    /// hugging its content (an empty section inside a list).
    pub fn fill(mut self, fill: bool) -> Self {
        self.fill = fill;
        self
    }

    /// Animates each present part (icon, title, body, action) in with a staggered entrance
    /// (`Enter::Pop` on icon, `Enter::Rise` on text/action, `60 ms` apart by default) starting at
    /// `entered_at` (`None`, the default, renders statically with 0 animation frames).
    pub fn entered_at(mut self, entered_at: Option<Instant>) -> Self {
        self.entered_at = entered_at;
        self
    }

    /// Sets the [`Stagger`] timing across present parts when [`entered_at`](Self::entered_at) is
    /// `Some(_)` (default [`EMPTY_STATE_STAGGER`] = `450 ms` item, `60 ms` apart).
    pub fn stagger(mut self, stagger: Stagger) -> Self {
        self.stagger = stagger;
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let animate = self.entered_at.filter(|_| !motion::reduced_motion());
        let stagger = self.stagger;
        let mut step = 0_usize;

        let mut wrap_part =
            |el: Div, kind: Enter, box_size: Option<gpui::Size<gpui::Pixels>>| -> AnyElement {
                let ix = step;
                step += 1;
                match animate {
                    Some(t) => motion::enter_with(el, kind, box_size, ix, stagger, Some(t))
                        .into_any_element(),
                    None => el.into_any_element(),
                }
            };

        let icon_box = size(px(self.icon_size), px(self.icon_size + 8.0));

        div()
            .w_full()
            .when(self.fill, |d| d.h_full().flex_1().justify_center())
            .when(!self.fill, |d| d.flex_none())
            .py(px(self.padding_y))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.0))
            .font_family(ty.ui_family)
            .when_some(self.icon, |d, i| {
                d.child(wrap_part(
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .pb(px(8.0))
                        .child(icon(i, self.icon_size, c.muted)),
                    Enter::Pop,
                    Some(icon_box),
                ))
            })
            .child(wrap_part(
                div()
                    .px(px(12.0))
                    .text_size(px(ty.ui_size_md))
                    .text_color(c.text)
                    .text_center()
                    .child(self.title),
                Enter::Rise,
                None,
            ))
            .when_some(self.body, |d, body| {
                d.child(wrap_part(
                    div()
                        .px(px(12.0))
                        .max_w(px(320.0))
                        .text_size(px(ty.ui_size_sm))
                        .text_color(c.muted)
                        .text_center()
                        .child(body),
                    Enter::Rise,
                    None,
                ))
            })
            .when_some(self.action, |d, action| {
                d.child(wrap_part(
                    div().pt(px(12.0)).flex().justify_center().child(action),
                    Enter::Rise,
                    None,
                ))
            })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::Button;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::open_window;

    struct Host {
        entered_at: Option<Instant>,
        stagger: Stagger,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let empty = EmptyState::new(&t, "Sin cambios")
                .icon(Icon::GitBranch)
                .body("El árbol de trabajo está limpio.")
                .action(Button::tonal("es-test-refresh", &t, "Actualizar").on_click(|_, _, _| {}))
                .stagger(self.stagger)
                .entered_at(self.entered_at);

            mark(
                div().w(px(460.0)).p(px(16.0)).child(empty),
                BoxKind::Region,
                "empty-root",
                false,
            )
        }
    }

    #[gpui::test]
    fn idle_without_entered_at(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();

        let probe = FrameProbe::start();
        let (_view, vcx) = open_window(cx, |_, _| Host {
            entered_at: None,
            stagger: Stagger::FLOW,
        });
        probe.assert_none("EmptyState without entered_at");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn staggered_entry_settles_to_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();

        let (view, vcx) = open_window(cx, |_, _| Host {
            entered_at: None,
            stagger: Stagger::FLOW,
        });
        assert_idle(vcx);

        let t0 = motion::now();
        view.update(vcx, |h, cx| {
            h.entered_at = Some(t0);
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);

        // 4 present parts with Stagger::FLOW (500 ms item, 50 ms gap -> 650 ms total).
        advance(Duration::from_millis(600));
        let late_probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            late_probe.requested() > 0,
            "4th staggered part should still be animating at 600 ms"
        );

        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_is_immediately_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let t0 = motion::now();

        let probe = FrameProbe::start();
        let (_view, vcx) = open_window(cx, |_, _| Host {
            entered_at: Some(t0),
            stagger: Stagger::FLOW,
        });
        probe.assert_none("EmptyState under reduced motion");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn default_stagger_is_60ms_and_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        assert_eq!(EMPTY_STATE_STAGGER.gap, Duration::from_millis(60));

        let (view, vcx) = open_window(cx, |_, _| Host {
            entered_at: None,
            stagger: EMPTY_STATE_STAGGER,
        });
        assert_idle(vcx);

        let t0 = motion::now();
        view.update(vcx, |h, cx| {
            h.entered_at = Some(t0);
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);

        // 4 parts: 450 ms + 3 * 60 ms = 630 ms total.
        advance(Duration::from_millis(600));
        let late_probe = FrameProbe::start();
        render_frame(vcx);
        assert!(late_probe.requested() > 0);

        advance(Duration::from_millis(30));
        render_frame(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn empty_state_passes_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (_view, vcx) = open_window(cx, |_, _| Host {
            entered_at: None,
            stagger: Stagger::FLOW,
        });

        for w in [320.0_f32, 480.0_f32] {
            let frame = measure(vcx, w, 320.0);
            assert!(frame.settled, "layout did not settle at {w}");
            let mut bad = Vec::new();
            let at = |what: &str| format!("w={w}: {what}");
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "empty-root", &["empty-root"], &mut bad);
            assert!(bad.is_empty(), "{bad:?}");
        }
    }
}
