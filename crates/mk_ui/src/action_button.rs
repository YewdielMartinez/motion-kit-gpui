//! `ActionButton`: the vivid call-to-action pill ("+ New chat", "Commit", "Install").
//!
//! Spec: full-radius pill, 36 (`Md`) or 40 (`Lg`) px high,
//! padding 0 18, `Plus` icon 16 px + DM Sans 14 semibold label in `on_accent_strong`, a very
//! subtle vertical gradient (`accent_strong_gradient_top` -> `accent_strong`) and a soft blue
//! shadow `0 6px 16px rgba(0,94,235,0.28)`. Hover = flat `accent_strong_hover`; press =
//! `accent_strong_press`, no shadow, plus the [`press_squash`](crate::motion::press_squash)
//! 95 % × 90 % squash + `CLICK` spring-back.
//!
//! At most one per view; the secondary actions are [`Button::tonal`] / [`Button::ghost`].

use gpui::{
    App, BoxShadow, ClickEvent, Div, ElementId, FontWeight, IntoElement, RenderOnce, SharedString,
    Stateful, Window, div, linear_color_stop, linear_gradient, point, prelude::*, px,
};
use mk_icons::{Icon, icon};
use mk_theme::Theme;

use crate::button::{Button, ClickFn};
use crate::focus;
use crate::press_wiring::{BUTTON_HOLD_SCALE, ButtonRoot, Press};
use crate::tooltip::Tooltip;

/// Height of an [`ActionButton`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ActionSize {
    /// 36 px.
    #[default]
    Md,
    /// 40 px.
    Lg,
}

impl ActionSize {
    pub const fn height(self) -> f32 {
        match self {
            ActionSize::Md => 36.0,
            ActionSize::Lg => 40.0,
        }
    }
}

/// The vivid action pill. Build it with [`Button::action`] or [`ActionButton::new`].
///
/// ```ignore
/// Button::action("new-chat", &theme, "New chat").on_click(|_, _, _| {})
/// Button::action("commit", &theme, "Commit").size(ActionSize::Lg).no_icon()
/// ```
#[derive(IntoElement)]
pub struct ActionButton {
    id: SharedString,
    theme: Theme,
    label: SharedString,
    icon: Option<Icon>,
    size: ActionSize,
    disabled: bool,
    focusable: bool,
    tooltip: Option<SharedString>,
    on_click: Option<ClickFn>,
}

impl ActionButton {
    /// A `Md` action button with the default `Plus` icon.
    pub fn new(id: impl Into<SharedString>, theme: &Theme, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            label: label.into(),
            icon: Some(Icon::Plus),
            size: ActionSize::Md,
            disabled: false,
            focusable: true,
            tooltip: None,
            on_click: None,
        }
    }

    /// Replaces the leading icon (default [`Icon::Plus`]).
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Label only, no leading icon.
    pub fn no_icon(mut self) -> Self {
        self.icon = None;
        self
    }

    pub fn size(mut self, size: ActionSize) -> Self {
        self.size = size;
        self
    }

    /// `surface_3` fill, `muted` label, no shadow, inert and not focusable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus (tab stop + ring); on by default.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }
}

impl Button {
    /// The vivid call-to-action pill (`accent_strong`). One per view at most.
    pub fn action(
        id: impl Into<SharedString>,
        theme: &Theme,
        label: impl Into<SharedString>,
    ) -> ActionButton {
        ActionButton::new(id, theme, label)
    }
}

/// `0 6px 16px rgba(0, 94, 235, 0.28)`, derived from the `accent_strong` token.
fn action_shadow(strong: gpui::Rgba) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: gpui::Rgba { a: 0.28, ..strong }.into(),
        offset: point(px(0.0), px(6.0)),
        blur_radius: px(16.0),
        spread_radius: px(0.0),
    }]
}

impl RenderOnce for ActionButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let enabled = !self.disabled;
        let id = ElementId::from(self.id.clone());
        let focus = (enabled && self.focusable && self.on_click.is_some())
            .then(|| focus::handle(window, cx, &id));
        let ring_radius = self.size.height() / 2.0;
        let fg = c.on_accent_strong;
        let (hover, press_bg) = (c.accent_strong_hover, c.accent_strong_press);

        let press = Press::new(window, cx, &id, enabled).hold(BUTTON_HOLD_SCALE);
        let squashing = press.squashing();

        let probe_label = self.label.clone();
        let base: Stateful<Div> = div().id(id.clone());
        let el = base
            .block_mouse_except_scroll()
            .when(squashing.is_some(), |d| d.size_full())
            .when(squashing.is_none(), |d| d.h(px(self.size.height())))
            .flex_none()
            .whitespace_nowrap()
            .px(px(18.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .rounded_full()
            .font_family(ty.ui_family)
            .text_size(px(ty.ui_size_body))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(fg)
            .bg(linear_gradient(
                180.0,
                linear_color_stop(c.accent_strong_gradient_top, 0.0),
                linear_color_stop(c.accent_strong, 1.0),
            ))
            .when(enabled, |d| {
                d.shadow(action_shadow(c.accent_strong))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .active(move |s| s.bg(press_bg).shadow_none())
            })
            // Disabled keeps its look at the kit's 0.38 (`button.css:69`), without the shadow.
            .when(!enabled, |d| d.opacity(crate::DISABLED_OPACITY))
            .when_some(self.icon, |d, i| d.child(icon(i, 16.0, fg)))
            .child(self.label);
        let mut el =
            crate::layout_probe::mark(el, crate::layout_probe::BoxKind::Widget, probe_label, false);
        if enabled && let Some(f) = self.on_click {
            el = el.on_click(move |e, w, cx| f(e, w, cx));
        }
        if let Some(t) = self.tooltip {
            el = el.tooltip(Tooltip::text(&self.theme, t));
        }
        press.finish(
            el,
            ButtonRoot {
                id: &id,
                focus,
                ring_radius,
                ring_color: self.theme.focus_ring(),
            },
            window,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Modifiers, MouseButton, Render, TestAppContext, div};

    use super::*;
    use crate::motion::PRESS_DOWN;
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{bounds_of, click_id, open_window, press};

    #[test]
    fn action_size_heights_match_spec() {
        assert_eq!(ActionSize::default(), ActionSize::Md);
        assert_eq!(ActionSize::Md.height(), 36.0);
        assert_eq!(ActionSize::Lg.height(), 40.0);
    }

    struct Host {
        clicks: Rc<Cell<u32>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let c1 = self.clicks.clone();
            let c2 = self.clicks.clone();
            div()
                .w(px(400.0))
                .p(px(16.0))
                .flex()
                .gap(px(12.0))
                .child(
                    Button::action("act-md", &t, "New chat").on_click(move |_, w, _| {
                        c1.set(c1.get() + 1);
                        w.refresh();
                    }),
                )
                .child(
                    Button::action("act-lg", &t, "Commit")
                        .size(ActionSize::Lg)
                        .no_icon()
                        .on_click(move |_, w, _| {
                            c2.set(c2.get() + 1);
                            w.refresh();
                        }),
                )
                .child(
                    Button::action("act-off", &t, "Disabled")
                        .disabled(true)
                        .on_click(|_, _, _| panic!("disabled action button must not fire")),
                )
        }
    }

    #[gpui::test]
    fn action_button_press_squash_runs_and_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let clicks = Rc::new(Cell::new(0));
        let (_view, vcx) = open_window(cx, |_, _| Host {
            clicks: clicks.clone(),
        });
        assert_idle(vcx);

        let rest = bounds_of(vcx, "act-md").unwrap().size;
        assert!((f32::from(rest.height) - 36.0).abs() < 0.5);
        assert!((f32::from(bounds_of(vcx, "act-lg").unwrap().size.height) - 40.0).abs() < 0.5);

        let pos = bounds_of(vcx, "act-md").unwrap().center();
        vcx.simulate_mouse_down(pos, MouseButton::Left, Modifiers::none());
        render_frame(vcx);

        advance(PRESS_DOWN);
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);
        let squashed = bounds_of(vcx, "act-md").unwrap().size;
        assert!(
            f32::from(squashed.width) < f32::from(rest.width)
                && f32::from(squashed.height) < f32::from(rest.height),
            "expected squashed {squashed:?} < rest {rest:?}"
        );

        vcx.simulate_mouse_up(pos, MouseButton::Left, Modifiers::none());
        settle(vcx);
        assert_idle(vcx);
        assert_eq!(clicks.get(), 1);
    }

    #[gpui::test]
    fn action_button_reduced_motion_and_keyboard(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let clicks = Rc::new(Cell::new(0));
        let (_view, vcx) = open_window(cx, |_, _| Host {
            clicks: clicks.clone(),
        });
        assert_idle(vcx);

        click_id(vcx, "act-md");
        assert_eq!(clicks.get(), 1);
        assert_idle(vcx);

        press(vcx, "tab enter tab space");
        assert_eq!(clicks.get(), 3);
        assert_idle(vcx);
    }
}
