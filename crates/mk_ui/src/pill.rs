//! `Pill`: the tab / chip primitive. Capsule shape (`rounded_full()`) with active fill in
//! [`Theme::selected_fill`] and [`Theme::on_selected`], Material hover/press [`state_layer`], and
//! [`DISABLED_OPACITY`] when disabled.

use gpui::{
    AnyElement, App, ClickEvent, ElementId, IntoElement, ParentElement, RenderOnce, Rgba,
    SharedString, Window, div, prelude::*, px,
};
use mk_theme::Theme;

use crate::button::{ClickFn, finalize_button, is_squashing, press_state};
use crate::focus;
use crate::motion::{DISABLED_OPACITY, HOVER_LAYER, Interaction, PRESS_LAYER, state_layer};
use crate::tooltip::Tooltip;
use mk_icons::{Icon, icon, icon_at};

/// Which pill metrics to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PillSize {
    /// Titlebar / nav tab: 28 px high, capsule, padding 12, text 13. Inactive has no background.
    #[default]
    Tab,
    /// Status-bar chip: 20 px high, capsule, padding 8, text 12, resting on `surface_1`.
    Compact,
}

/// A capsule pill with an optional icon, a label and trailing children (a meter, a dot).
///
/// ```ignore
/// Pill::new("tab-0", &theme)
///     .icon(Icon::Terminal)
///     .label("crates")
///     .active(true)
///     .on_click(|_, _, _| {})
/// ```
#[derive(IntoElement)]
pub struct Pill {
    id: SharedString,
    theme: Theme,
    size: PillSize,
    icon: Option<Icon>,
    brand: Option<SharedString>,
    label: Option<SharedString>,
    active: bool,
    disabled: bool,
    full_width: bool,
    focusable: bool,
    passthrough: bool,
    tooltip: Option<SharedString>,
    on_click: Option<ClickFn>,
    children: Vec<AnyElement>,
}

impl Pill {
    /// Creates a tab-sized capsule pill.
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            size: PillSize::Tab,
            icon: None,
            brand: None,
            label: None,
            active: false,
            disabled: false,
            full_width: false,
            focusable: true,
            passthrough: false,
            tooltip: None,
            on_click: None,
            children: Vec::new(),
        }
    }

    /// Compact status-bar chip (20 px tall capsule on `surface_1`).
    pub fn compact(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self::new(id, theme).size(PillSize::Compact)
    }

    /// Chooses between [`PillSize::Tab`] (28 px) and [`PillSize::Compact`] (20 px).
    pub fn size(mut self, size: PillSize) -> Self {
        self.size = size;
        self
    }

    /// Leading brand mark: the asset path of any 16 px svg your `AssetSource` serves, for example
    /// `"icons/brands/rust.svg"` (replaces [`Pill::icon`]).
    pub fn brand(mut self, asset_path: impl Into<SharedString>) -> Self {
        self.brand = Some(asset_path.into());
        self
    }

    /// Leading 16 px pixel icon.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Sets the pill label.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Active selection state: [`Theme::selected_fill`] background and [`Theme::on_selected`]
    /// foreground (`accent_soft`).
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Dimmed (`DISABLED_OPACITY` = 0.38), inert and not focusable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Nav-list variant: the pill spans the width of its row (so the active one is a full-width
    /// capsule), the label takes the free space and is cut with an ellipsis, trailing children
    /// (a count, a dot) sit at the right edge.
    pub fn full_width(mut self, full_width: bool) -> Self {
        self.full_width = full_width;
        self
    }

    /// Keyboard focus (tab stop + ring) for a clickable pill; on by default. A pill without
    /// `on_click` (or disabled) is never focusable.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Do not occlude hitboxes behind this pill (e.g. inside a scrollable sidebar).
    pub fn passthrough(mut self, on: bool) -> Self {
        self.passthrough = on;
        self
    }

    /// Hover hint (multi-line allowed).
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// Makes the pill clickable (pointer cursor and state-layer hover/press).
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }
}

impl ParentElement for Pill {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Pill {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let enabled = !self.disabled;
        let interactive = enabled && self.on_click.is_some();
        let (h, px_x, gap, text_size) = match self.size {
            PillSize::Tab => (28.0, 12.0, 8.0, ty.ui_size_md),
            PillSize::Compact => (20.0, 8.0, 6.0, ty.ui_size_sm),
        };
        let ring_radius = h / 2.0;
        let id = ElementId::from(self.id.clone());
        let focus = (interactive && self.focusable).then(|| focus::handle(window, cx, &id));
        let ps_entity = press_state(window, cx, &id);
        let ps_val = *ps_entity.read(cx);
        let squashing = is_squashing(ps_val, interactive);

        let fg = if self.active {
            self.theme.on_selected()
        } else {
            c.muted
        };
        let rest_bg = match (self.size, self.active) {
            (_, true) => Some(self.theme.selected_fill()),
            (PillSize::Compact, false) => Some(c.surface_1),
            (PillSize::Tab, false) => None,
        };
        let layer_fg = if self.active { fg } else { c.text };
        let (hover_bg, press_bg) = match rest_bg {
            Some(bg) => (
                state_layer(layer_fg, bg, Interaction::Hover),
                state_layer(layer_fg, bg, Interaction::Press),
            ),
            None => (
                Rgba {
                    a: HOVER_LAYER * layer_fg.a,
                    ..layer_fg
                },
                Rgba {
                    a: PRESS_LAYER * layer_fg.a,
                    ..layer_fg
                },
            ),
        };

        let el = div()
            .id(id.clone())
            // Pills often live in the drag area of the titlebar: they must not be part of it.
            .when(!self.passthrough, |d| d.occlude())
            .when(squashing.is_some(), |d| d.size_full())
            .when(squashing.is_none(), |d| {
                d.h(px(h))
                    .flex_none()
                    .when(self.full_width, |d| d.w_full().min_w(px(0.0)))
            })
            .px(px(px_x))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(gap))
            .rounded_full()
            .font_family(ty.ui_family)
            .text_size(px(text_size))
            .text_color(fg)
            .when_some(rest_bg, |d, bg| d.bg(bg))
            .when(self.disabled, |d| d.opacity(DISABLED_OPACITY))
            .when(interactive, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .active(move |s| s.bg(press_bg))
            })
            .when_some(self.brand.clone(), |d, path| {
                d.child(icon_at(path, 16.0, fg))
            })
            .when(self.brand.is_none(), |d| {
                d.when_some(self.icon, |d, i| d.child(icon(i, 16.0, fg)))
            })
            .when_some(self.label, |d, l| {
                if self.full_width {
                    d.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(l),
                    )
                } else {
                    // A pill is as wide as its label: the label never wraps.
                    d.child(div().whitespace_nowrap().child(l))
                }
            })
            .children(self.children);
        let mut el = crate::layout_probe::mark(
            el,
            crate::layout_probe::BoxKind::Widget,
            self.id.to_string(),
            false,
        );
        if interactive && let Some(f) = self.on_click {
            el = el.on_click(move |e, w, cx| f(e, w, cx));
        }
        if enabled && let Some(t) = self.tooltip {
            el = el.tooltip(Tooltip::text(&self.theme, t));
        }
        finalize_button(
            el,
            &id,
            focus,
            ring_radius,
            self.theme.focus_ring(),
            interactive,
            ps_entity,
            ps_val,
            squashing,
            window,
        )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext, Window, div, px};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::assert_idle;
    use crate::testing::{self, press};

    struct PillHost {
        hits: Rc<Cell<u32>>,
        disabled_hits: Rc<Cell<u32>>,
    }

    impl Render for PillHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let h1 = self.hits.clone();
            let h2 = self.disabled_hits.clone();
            mark(
                div()
                    .w(px(360.0))
                    .p(px(16.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        Pill::new("p-disabled", &t)
                            .icon(Icon::Files)
                            .label("Disabled")
                            .disabled(true)
                            .on_click(move |_, _, _| h2.set(h2.get() + 1)),
                    )
                    .child(
                        Pill::new("p-tab", &t)
                            .icon(Icon::Terminal)
                            .label("crates")
                            .active(true)
                            .on_click(move |_, _, _| h1.set(h1.get() + 1)),
                    )
                    .child(
                        Pill::compact("p-compact", &t)
                            .icon(Icon::GitBranch)
                            .label("main"),
                    ),
                BoxKind::Region,
                "stage",
                false,
            )
        }
    }

    #[gpui::test]
    fn pill_heights_disabled_and_keyboard_activation(cx: &mut TestAppContext) {
        let hits = Rc::new(Cell::new(0));
        let dis_hits = Rc::new(Cell::new(0));
        let (_view, vcx) = testing::open_window(cx, |_, _| PillHost {
            hits: hits.clone(),
            disabled_hits: dis_hits.clone(),
        });
        assert_idle(vcx);

        let b_tab = testing::bounds_of(vcx, "p-tab").unwrap();
        let b_compact = testing::bounds_of(vcx, "p-compact").unwrap();
        assert_eq!(f32::from(b_tab.size.height), 28.0);
        assert_eq!(f32::from(b_compact.size.height), 20.0);

        // Disabled pill ignores click and is skipped by Tab.
        testing::click_id(vcx, "p-disabled");
        assert_eq!(dis_hits.get(), 0);

        press(vcx, "tab enter");
        assert_eq!(dis_hits.get(), 0);
        assert_eq!(
            hits.get(),
            1,
            "Tab skipped disabled pill and activated p-tab"
        );

        press(vcx, "space");
        assert_eq!(hits.get(), 2);
    }

    #[gpui::test]
    fn layout_audit_passes_for_pill_variants(cx: &mut TestAppContext) {
        let (_view, vcx) = testing::open_window(cx, |_, _| PillHost {
            hits: Rc::new(Cell::new(0)),
            disabled_hits: Rc::new(Cell::new(0)),
        });
        let frame = measure(vcx, 400.0, 200.0);
        let mut bad = Vec::new();
        let at = |msg: &str| format!("pill: {msg}");
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "stage", &["stage"], &mut bad);
        assert!(bad.is_empty(), "layout audit failures:\n{}", bad.join("\n"));
    }

    #[gpui::test]
    fn pill_press_squash_animates_and_settles_idle(cx: &mut TestAppContext) {
        use crate::motion::PRESS_DOWN;
        use crate::motion::testing::{
            FrameProbe, advance, freeze_clock, reduced_motion_override, render_frame, settle,
        };
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let hits = Rc::new(Cell::new(0));
        let (_view, vcx) = testing::open_window(cx, |_, _| PillHost {
            hits: hits.clone(),
            disabled_hits: Rc::new(Cell::new(0)),
        });
        assert_idle(vcx);

        let rest = testing::bounds_of(vcx, "p-tab").unwrap().size;
        let pos = testing::bounds_of(vcx, "p-tab").unwrap().center();
        vcx.simulate_mouse_down(pos, gpui::MouseButton::Left, gpui::Modifiers::none());
        render_frame(vcx);

        advance(PRESS_DOWN);
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "pill should squash on press");
        let squashed = testing::bounds_of(vcx, "p-tab").unwrap().size;
        assert!(
            f32::from(squashed.width) < f32::from(rest.width)
                && f32::from(squashed.height) < f32::from(rest.height)
        );

        vcx.simulate_mouse_up(pos, gpui::MouseButton::Left, gpui::Modifiers::none());
        settle(vcx);
        assert_idle(vcx);
        assert_eq!(hits.get(), 1);
    }
}
