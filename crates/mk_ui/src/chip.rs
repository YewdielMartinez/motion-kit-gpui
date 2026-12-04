//! `Chip`: assist, filter, and input chips.
//!
//! The web `.mk-chip` (`css/controls/chip.css`): 32 px capsules with 16 px sides, an 8 px gap and
//! `label-large` text on `surface-4` (`24` px when compact), Material state layers (8 % hover,
//! 10 % press), `selected_fill()` / `on_selected()` selection colours fading in 0.25 s
//! (`transition: background-color 0.25s ease, color 0.25s ease`), a keyboard focus ring, an
//! optional circular 22 × 22 remove button (input chips keep 6 px on the right), and the kit's
//! pointer press squash ([`Press`]).
//!
//! Stateless: the caller owns `selected` / the list of tags and re-renders from callbacks.

use std::time::Duration;

use gpui::{
    App, ClickEvent, ElementId, IntoElement, MouseButton, RenderOnce, Rgba, SharedString, Window,
    div, prelude::*, px,
};
use mk_icons::{Icon, icon};
use mk_theme::{Theme, tokens};

use crate::button::{ClickFn, button_icon_size};
use crate::focus;
use crate::motion::{DISABLED_OPACITY, Interaction, Tween, ease, state_layer};
use crate::press_wiring::Press;
use crate::tooltip::Tooltip;

type ToggleFn = Box<dyn Fn(bool, &mut Window, &mut App) + 'static>;

const REMOVE_HOVER_LAYER: f32 = 0.12;
const REMOVE_PRESS_LAYER: f32 = 0.16;

/// Semantic variant of a [`Chip`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChipKind {
    /// Quick action or suggestion (`Chip::new`).
    #[default]
    Assist,
    /// Toggleable filter pill (`Chip::filter`); shows [`Icon::Check`] while selected by default.
    Filter,
    /// User-entered tag or token (`Chip::input`), typically paired with [`Chip::on_remove`].
    Input,
}

/// The colour fade between rest and selected (`chip.css:22-23`).
const CHIP_COLOR_DURATION: Duration = Duration::from_millis(250);
/// Chip height (`height: 32px`, `chip.css:7`); 24 px when compact.
pub(crate) const CHIP_HEIGHT: f32 = 32.0;

/// A capsule chip (`Assist`, `Filter`, or `Input`).
///
/// ```ignore
/// Chip::filter("only-errors", &theme, "Errors", only_errors)
///     .on_toggle(|next, _, cx| { /* store next */ })
/// ```
#[derive(IntoElement)]
pub struct Chip {
    id: SharedString,
    theme: Theme,
    kind: ChipKind,
    label: SharedString,
    selected: bool,
    icon: Option<Icon>,
    check_when_selected: bool,
    compact: bool,
    disabled: bool,
    focusable: bool,
    tooltip: Option<SharedString>,
    on_click: Option<ClickFn>,
    on_toggle: Option<ToggleFn>,
    on_remove: Option<ClickFn>,
}

impl Chip {
    /// Creates an [`ChipKind::Assist`] chip.
    pub fn new(id: impl Into<SharedString>, theme: &Theme, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            kind: ChipKind::Assist,
            label: label.into(),
            selected: false,
            icon: None,
            check_when_selected: false,
            compact: false,
            disabled: false,
            focusable: true,
            tooltip: None,
            on_click: None,
            on_toggle: None,
            on_remove: None,
        }
    }

    /// Creates a [`ChipKind::Filter`] chip with `selected` state (`check_when_selected` on by default).
    pub fn filter(
        id: impl Into<SharedString>,
        theme: &Theme,
        label: impl Into<SharedString>,
        selected: bool,
    ) -> Self {
        Self {
            kind: ChipKind::Filter,
            selected,
            check_when_selected: true,
            ..Self::new(id, theme, label)
        }
    }

    /// Creates an [`ChipKind::Input`] chip (tag / entity).
    pub fn input(
        id: impl Into<SharedString>,
        theme: &Theme,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            kind: ChipKind::Input,
            ..Self::new(id, theme, label)
        }
    }

    /// Sets whether the chip is in its selected state (`selected_fill()` / `on_selected()`).
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Leading 16 px (14 px when compact) icon.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Whether to show a leading check mark while selected (default `true` for [`ChipKind::Filter`]).
    pub fn check_when_selected(mut self, show: bool) -> Self {
        self.check_when_selected = show;
        self
    }

    /// Compact height (`24` px instead of `28` px).
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    /// Dimmed (`DISABLED_OPACITY` 0.38), inert and not focusable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus (tab stop + ring); on by default when interactive.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Hover hint shown in a [`Tooltip`].
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// Click handler for the chip body.
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }

    /// Toggle handler called with the *new* `selected` value (`!self.selected`).
    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }

    /// Renders a 20 × 20 circular remove button (`Icon::Close`) at the trailing edge.
    pub fn on_remove(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_remove = Some(Box::new(f));
        self
    }

    /// Semantic kind of this chip.
    pub fn kind(&self) -> ChipKind {
        self.kind
    }
}

fn layer_with_alpha(fg: Rgba, bg: Rgba, alpha: f32) -> Rgba {
    let a = alpha * fg.a.clamp(0.0, 1.0);
    if a <= 0.0 {
        return bg;
    }
    let mix = |f: f32, b: f32| f * a + b * (1.0 - a);
    Rgba {
        r: mix(fg.r, bg.r),
        g: mix(fg.g, bg.g),
        b: mix(fg.b, bg.b),
        a: bg.a,
    }
}

impl RenderOnce for Chip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let enabled = !self.disabled;
        let h = if self.compact { 24.0 } else { CHIP_HEIGHT };
        let ring_radius = h / 2.0;

        let (bg_target, fg_target) = if self.selected {
            (self.theme.selected_fill(), self.theme.on_selected())
        } else {
            (c.surface_3, c.text)
        };

        let body_interactive = enabled && (self.on_click.is_some() || self.on_toggle.is_some());
        let has_remove = self.on_remove.is_some();
        let remove_interactive = enabled && has_remove;

        let id = ElementId::from(self.id.clone());
        let body_focus =
            (body_interactive && self.focusable).then(|| focus::handle(window, cx, &id));

        let (bg, fg) = window
            .use_keyed_state(
                ElementId::NamedChild(Box::new(id.clone()), "chip-colors".into()),
                cx,
                |_, _| (Tween::new(bg_target), Tween::new(fg_target)),
            )
            .update(cx, |(b, f), _| {
                b.to(bg_target, CHIP_COLOR_DURATION, ease::FLOW);
                f.to(fg_target, CHIP_COLOR_DURATION, ease::FLOW);
                (b.tick(window), f.tick(window))
            });
        let press = Press::new(window, cx, &id, body_interactive);
        let squashing = press.squashing();

        let leading = if self.selected && self.check_when_selected {
            Some(Icon::Check)
        } else {
            self.icon
        };
        let hover_bg = state_layer(fg, bg, Interaction::Hover);
        let press_bg = state_layer(fg, bg, Interaction::Press);
        let label_large = tokens::type_scale::LABEL_LARGE;
        let icon_size = if self.compact {
            14.0
        } else {
            button_icon_size()
        };
        let text_size = if self.compact {
            ty.ui_size_sm
        } else {
            label_large.size
        };
        let gap = if self.compact { 4.0 } else { 8.0 };
        let pad_l = if self.compact { 10.0 } else { 16.0 };
        let pad_r = if has_remove {
            if self.compact { 2.0 } else { 6.0 }
        } else if self.compact {
            10.0
        } else {
            16.0
        };
        let remove_d = if self.compact { 20.0 } else { 22.0 };

        let remove_btn = self.on_remove.map(|on_remove| {
            let remove_id = ElementId::from(SharedString::from(format!("{}-remove", self.id)));
            let remove_focus = (remove_interactive && self.focusable)
                .then(|| focus::handle(window, cx, &remove_id));
            let remove_hover = layer_with_alpha(fg, bg, REMOVE_HOVER_LAYER);
            let remove_press = layer_with_alpha(fg, bg, REMOVE_PRESS_LAYER);
            let mut btn = div()
                .id(remove_id.clone())
                .occlude()
                .size(px(remove_d))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .when(remove_interactive, |d| {
                    d.cursor_pointer()
                        .hover(move |s| s.bg(remove_hover))
                        .active(move |s| s.bg(remove_press))
                })
                .child(icon(Icon::Close, 12.0, fg));

            if remove_interactive {
                btn = btn
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
                    .on_click(move |ev, window, cx| {
                        cx.stop_propagation();
                        on_remove(ev, window, cx);
                    });
            }
            focus::wire(
                btn,
                remove_focus,
                &remove_id,
                remove_d / 2.0,
                self.theme.focus_ring(),
            )
        });

        let pill_id = ElementId::NamedChild(Box::new(id.clone()), "chip-pill".into());
        let pill = div()
            .id(pill_id)
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(gap))
            .pl(px(pad_l))
            .pr(px(pad_r))
            .rounded_full()
            .bg(bg)
            .font_family(ty.ui_family)
            .text_size(px(text_size))
            .font_weight(label_large.font_weight())
            .text_color(fg)
            .whitespace_nowrap()
            .when(body_interactive, |d| {
                d.hover(move |s| s.bg(hover_bg))
                    .active(move |s| s.bg(press_bg))
            })
            .when_some(leading, |d, ic| d.child(icon(ic, icon_size, fg)))
            .child(self.label.clone())
            .when_some(remove_btn, |d, btn| d.child(btn));

        let body = if squashing.is_some() {
            press.wrap(pill.size_full(), window)
        } else {
            pill.h(px(h)).flex_none().into_any_element()
        };

        let probe_label = self.label;
        let mut el = div()
            .id(id.clone())
            .relative()
            .occlude()
            .h(px(h))
            .flex_none()
            .rounded_full()
            .when(self.disabled, |d| d.opacity(DISABLED_OPACITY))
            .when(body_interactive, |d| d.cursor_pointer())
            .child(body);
        el = press.attach(el, window);

        if body_interactive {
            let selected = self.selected;
            let on_click = self.on_click;
            let on_toggle = self.on_toggle;
            // The squash is a pointer effect only (like the web press); keys just activate.
            el = el.on_click(move |ev, window, cx| {
                if let Some(f) = &on_toggle {
                    f(!selected, window, cx);
                }
                if let Some(f) = &on_click {
                    f(ev, window, cx);
                }
            });
        }

        if let Some(t) = self.tooltip {
            el = el.tooltip(Tooltip::text(&self.theme, t));
        }
        let el = crate::layout_probe::mark(
            el,
            crate::layout_probe::BoxKind::Widget,
            probe_label.to_string(),
            false,
        );
        focus::wire(el, body_focus, &id, ring_radius, self.theme.focus_ring())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext, VisualTestContext};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{bounds_of, click_id, open_window, press};

    struct ChipHost {
        selected: bool,
        tags: Vec<&'static str>,
        assist_hits: Rc<Cell<u32>>,
        disabled_hits: Rc<Cell<u32>>,
    }

    impl ChipHost {
        fn new(assist_hits: Rc<Cell<u32>>, disabled_hits: Rc<Cell<u32>>) -> Self {
            Self {
                selected: false,
                tags: vec!["rust", "gpui"],
                assist_hits,
                disabled_hits,
            }
        }
    }

    impl Render for ChipHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let this = cx.entity();
            let assist_hits = self.assist_hits.clone();
            let disabled_hits = self.disabled_hits.clone();
            let root = div()
                .w(px(520.0))
                .p(px(16.0))
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .child(
                    Chip::new("assist", &t, "Format")
                        .icon(Icon::Edit)
                        .on_click(move |_, _, _| assist_hits.set(assist_hits.get() + 1)),
                )
                .child(
                    Chip::filter("filter", &t, "Errors", self.selected).on_toggle({
                        let this = this.clone();
                        move |next, _, cx| {
                            this.update(cx, |h, cx| {
                                h.selected = next;
                                cx.notify();
                            });
                        }
                    }),
                )
                .children(self.tags.iter().map(|&tag| {
                    Chip::input(format!("tag-{tag}"), &t, tag).on_remove({
                        let this = this.clone();
                        move |_, _, cx| {
                            this.update(cx, |h, cx| {
                                h.tags.retain(|&x| x != tag);
                                cx.notify();
                            });
                        }
                    })
                }))
                .child(
                    Chip::new("compact", &t, "Compact")
                        .compact(true)
                        .on_click(|_, _, _| {}),
                )
                .child(
                    Chip::new("disabled", &t, "Disabled")
                        .disabled(true)
                        .on_click(move |_, _, _| disabled_hits.set(disabled_hits.get() + 1)),
                );
            mark(root, BoxKind::Region, "chip-root", false)
        }
    }

    fn open_host(cx: &mut TestAppContext) -> (gpui::Entity<ChipHost>, &mut VisualTestContext) {
        let assist_hits = Rc::new(Cell::new(0));
        let disabled_hits = Rc::new(Cell::new(0));
        open_window(cx, move |_, _| ChipHost::new(assist_hits, disabled_hits))
    }

    #[gpui::test]
    fn filter_chip_toggles_on_click(cx: &mut TestAppContext) {
        let (view, vcx) = open_host(cx);
        assert!(!vcx.read(|cx| view.read(cx).selected));

        click_id(vcx, "filter");
        assert!(vcx.read(|cx| view.read(cx).selected));

        click_id(vcx, "filter");
        assert!(!vcx.read(|cx| view.read(cx).selected));
    }

    #[gpui::test]
    fn input_chip_remove_does_not_bubble_to_body(cx: &mut TestAppContext) {
        let body_hits = Rc::new(Cell::new(0));
        let removed = Rc::new(Cell::new(false));
        let bh = body_hits.clone();
        let rm = removed.clone();

        struct InputHost(Rc<Cell<u32>>, Rc<Cell<bool>>);
        impl Render for InputHost {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let t = Theme::dark();
                let bh = self.0.clone();
                let rm = self.1.clone();
                div().p(px(16.0)).child(
                    Chip::input("in", &t, "tag")
                        .on_click(move |_, _, _| bh.set(bh.get() + 1))
                        .on_remove(move |_, _, _| rm.set(true)),
                )
            }
        }

        let (_v, vcx) = open_window(cx, |_, _| InputHost(bh, rm));
        click_id(vcx, "in-remove");
        assert!(removed.get(), "remove button triggers on_remove");
        assert_eq!(
            body_hits.get(),
            0,
            "remove click must not bubble to chip body"
        );

        click_id(vcx, "in");
        assert_eq!(body_hits.get(), 1, "clicking chip body triggers on_click");
    }

    #[gpui::test]
    fn input_chip_removes_item_from_list(cx: &mut TestAppContext) {
        let (view, vcx) = open_host(cx);
        assert_eq!(vcx.read(|cx| view.read(cx).tags.clone()), ["rust", "gpui"]);

        click_id(vcx, "tag-rust-remove");
        assert_eq!(vcx.read(|cx| view.read(cx).tags.clone()), ["gpui"]);
    }

    #[gpui::test]
    fn disabled_chip_is_inert(cx: &mut TestAppContext) {
        let (view, vcx) = open_host(cx);
        click_id(vcx, "disabled");
        assert_eq!(vcx.read(|cx| view.read(cx).disabled_hits.get()), 0);
    }

    #[gpui::test]
    fn keyboard_navigates_chips_and_activates(cx: &mut TestAppContext) {
        let log: Rc<RefCell<Vec<&'static str>>> = Rc::default();
        let l = log.clone();

        struct KeyHost(Rc<RefCell<Vec<&'static str>>>);
        impl Render for KeyHost {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let t = Theme::dark();
                let l1 = self.0.clone();
                let l2 = self.0.clone();
                let l3 = self.0.clone();
                let l4 = self.0.clone();
                div()
                    .p(px(12.0))
                    .flex()
                    .gap(px(8.0))
                    .child(
                        Chip::new("k-assist", &t, "Assist")
                            .on_click(move |_, _, _| l1.borrow_mut().push("assist")),
                    )
                    .child(Chip::filter("k-filter", &t, "Filter", false).on_toggle(
                        move |next, _, _| {
                            l2.borrow_mut()
                                .push(if next { "filter-on" } else { "filter-off" })
                        },
                    ))
                    .child(
                        Chip::input("k-input", &t, "Input")
                            .on_remove(move |_, _, _| l3.borrow_mut().push("remove")),
                    )
                    .child(
                        Chip::new("k-skip", &t, "Skip")
                            .focusable(false)
                            .on_click(move |_, _, _| l4.borrow_mut().push("skip")),
                    )
                    .child(
                        Chip::new("k-disabled", &t, "Off")
                            .disabled(true)
                            .on_click(|_, _, _| {}),
                    )
            }
        }

        let (_v, vcx) = open_window(cx, |_, _| KeyHost(l));
        press(vcx, "tab enter tab space tab enter");
        assert_eq!(*log.borrow(), ["assist", "filter-on", "remove"]);
        // Next tab wraps back to assist (skipping focusable(false) and disabled).
        log.borrow_mut().clear();
        press(vcx, "tab enter");
        assert_eq!(*log.borrow(), ["assist"]);
    }

    #[gpui::test]
    fn press_squash_animates_on_click_and_is_idle_at_rest(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_host(cx);
        assert_idle(vcx);

        click_id(vcx, "assist");
        assert_eq!(vcx.read(|cx| view.read(cx).assist_hits.get()), 1);
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "press_squash must request frames while running"
        );

        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_chip_click_is_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (view, vcx) = open_host(cx);
        assert_idle(vcx);

        click_id(vcx, "filter");
        assert!(
            vcx.read(|cx| view.read(cx).selected),
            "toggle still works under reduced motion"
        );
        assert_idle(vcx);
    }

    #[gpui::test]
    fn layout_audit_passes_for_all_chip_variants(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (_view, vcx) = open_host(cx);
        for width in [360.0, 520.0] {
            let frame = measure(vcx, width, 240.0);
            let mut bad = Vec::new();
            let at = |what: &str| format!("w={width}: {what}");
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "chip-root", &["chip-root"], &mut bad);
            assert!(bad.is_empty(), "{bad:?}");
        }
    }

    #[gpui::test]
    fn chip_heights_kinds_and_builders(cx: &mut TestAppContext) {
        let t = Theme::dark();
        let assist = Chip::new("a", &t, "Assist")
            .selected(true)
            .check_when_selected(false)
            .tooltip("Tip");
        assert_eq!(assist.kind(), ChipKind::Assist);
        let filter = Chip::filter("f", &t, "Filter", false);
        assert_eq!(filter.kind(), ChipKind::Filter);
        let input = Chip::input("i", &t, "Input");
        assert_eq!(input.kind(), ChipKind::Input);

        struct SizeHost;
        impl Render for SizeHost {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let t = Theme::dark();
                div()
                    .p(px(12.0))
                    .flex()
                    .gap(px(8.0))
                    .child(
                        Chip::new("sz-default", &t, "Default")
                            .selected(true)
                            .check_when_selected(false)
                            .tooltip("Hint")
                            .on_click(|_, _, _| {}),
                    )
                    .child(
                        Chip::new("sz-compact", &t, "Compact")
                            .compact(true)
                            .on_click(|_, _, _| {}),
                    )
            }
        }

        let (_v, vcx) = open_window(cx, |_, _| SizeHost);
        let default_h = f32::from(
            bounds_of(vcx, "sz-default")
                .expect("default chip bounds")
                .size
                .height,
        );
        let compact_h = f32::from(
            bounds_of(vcx, "sz-compact")
                .expect("compact chip bounds")
                .size
                .height,
        );
        // `chip.css:7`: `height: 32px`.
        assert!(
            (default_h - CHIP_HEIGHT).abs() < 0.5,
            "default height {default_h}"
        );
        assert!((compact_h - 24.0).abs() < 0.5, "compact height {compact_h}");
    }
}
