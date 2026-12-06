//! `Tabs`: tab bar with a sliding indicator ([`TabsVariant::Pill`] or [`TabsVariant::Underline`]).
//!
//! Stateless: the caller owns the selected index and updates from `on_change`. The indicator
//! moves via [`SlideIndicator`] (`SIGNATURE` over 450 ms by default, the web `slideIndicator`;
//! 0 frames at rest, snaps under reduced motion). Keyboard navigation uses a roving `Tab` stop on the active (or first enabled)
//! tab; `Left` / `Right` / `Home` / `End` move focus and selection across enabled tabs (skipping
//! disabled ones), and `Enter` / `Space` activate the focused tab.
//!
//! Unlike the web `createTabs`, vertical orientation and automatic scroller centering are not
//! included here; `Tabs` lays tabs out horizontally (shrinking with ellipsis when constrained).

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, ElementId, FontWeight, IntoElement, MouseButton, RenderOnce, Rgba, SharedString, Window,
    actions, canvas, div, prelude::*, px,
};
use mk_theme::{Radius, Theme};

use crate::button::{is_squashing, press_state};
use crate::focus;
use crate::motion::{
    self, DISABLED_OPACITY, HOVER_LAYER, IndicatorMotion, Interaction, PRESS_LAYER, SlideIndicator,
    state_layer,
};
use mk_icons::{Icon, icon};

type IndexFn = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

/// Key context of a [`Tabs`] item.
pub(crate) const CONTEXT: &str = "MkTabs";

actions!(
    mk_tabs,
    [
        /// Focus and select the previous enabled tab (`Left`).
        TabPrev,
        /// Focus and select the next enabled tab (`Right`).
        TabNext,
        /// Focus and select the first enabled tab (`Home`).
        TabFirst,
        /// Focus and select the last enabled tab (`End`).
        TabLast,
    ]
);

struct TabsKeysReady;
impl gpui::Global for TabsKeysReady {}

/// Binds `Left` / `Right` / `Home` / `End` for [`Tabs`] (idempotent; called by [`crate::init`]
/// and lazily on first render).
pub(crate) fn bind_keys(cx: &mut App) {
    if cx.has_global::<TabsKeysReady>() {
        return;
    }
    cx.set_global(TabsKeysReady);
    let c = Some(CONTEXT);
    cx.bind_keys([
        gpui::KeyBinding::new("left", TabPrev, c),
        gpui::KeyBinding::new("right", TabNext, c),
        gpui::KeyBinding::new("home", TabFirst, c),
        gpui::KeyBinding::new("end", TabLast, c),
    ]);
}

/// Visual style of [`Tabs`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabsVariant {
    /// Capsule indicator in [`Theme::selected_fill`] with [`Theme::on_selected`] label.
    #[default]
    Pill,
    /// 2 px bottom bar in [`Theme::focus_ring`] with `text` label.
    Underline,
}

/// One tab inside [`Tabs`].
#[derive(Clone, Debug)]
pub struct TabItem {
    pub label: SharedString,
    pub icon: Option<Icon>,
    pub badge: Option<SharedString>,
    pub disabled: bool,
}

impl TabItem {
    /// Creates an enabled tab item with `label`.
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            badge: None,
            disabled: false,
        }
    }

    /// Adds a leading 16 px icon.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Adds a trailing badge (for counts or short tags).
    pub fn badge(mut self, badge: impl Into<SharedString>) -> Self {
        self.badge = Some(badge.into());
        self
    }

    /// Marks this tab as disabled (`DISABLED_OPACITY` = 0.38, inert, skipped by keyboard).
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl From<&str> for TabItem {
    fn from(label: &str) -> Self {
        TabItem::new(label.to_string())
    }
}

impl From<String> for TabItem {
    fn from(label: String) -> Self {
        TabItem::new(label)
    }
}

impl From<SharedString> for TabItem {
    fn from(label: SharedString) -> Self {
        TabItem::new(label)
    }
}

/// Horizontal tab bar with a sliding indicator ([`SlideIndicator`]).
///
/// ```ignore
/// Tabs::new("view-tabs", &theme, [
///     TabItem::new("Overview").icon(Icon::Files),
///     TabItem::new("Activity").badge("4"),
///     TabItem::new("Settings"),
/// ])
/// .selected(active)
/// .on_change(|ix, _, cx| { /* store ix */ })
/// ```
#[derive(IntoElement)]
pub struct Tabs {
    id: SharedString,
    theme: Theme,
    items: Vec<TabItem>,
    selected: usize,
    variant: TabsVariant,
    motion: IndicatorMotion,
    compact: bool,
    focusable: bool,
    on_change: Option<IndexFn>,
}

impl Tabs {
    /// Creates a tab bar with `items`, defaulting to [`TabsVariant::Pill`] and
    /// [`IndicatorMotion::SIGNATURE`].
    pub fn new<T: Into<TabItem>>(
        id: impl Into<SharedString>,
        theme: &Theme,
        items: impl IntoIterator<Item = T>,
    ) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            items: items.into_iter().map(Into::into).collect(),
            selected: 0,
            variant: TabsVariant::Pill,
            motion: IndicatorMotion::SIGNATURE,
            compact: false,
            focusable: true,
            on_change: None,
        }
    }

    /// Index of the selected tab.
    pub fn selected(mut self, ix: usize) -> Self {
        self.selected = ix;
        self
    }

    /// Visual style (`Pill` or `Underline`).
    pub fn variant(mut self, variant: TabsVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Indicator animation curve/spring (defaults to [`IndicatorMotion::SIGNATURE`], 450 ms).
    pub fn motion(mut self, motion: IndicatorMotion) -> Self {
        self.motion = motion;
        self
    }

    /// Compact height (28 px instead of 32 px).
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    /// Keyboard focus (roving tab stop + ring). On by default; `false` for decorative use.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Callback invoked with the selected tab index on click, `Enter`/`Space`, or arrow keys.
    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Tabs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        bind_keys(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let id = self.id;
        let len = self.items.len();

        let h = if self.compact { 28.0 } else { 32.0 };
        let px_x = if self.compact { 10.0 } else { 14.0 };
        let text_size = if self.compact {
            ty.ui_size_sm
        } else {
            ty.ui_size_md
        };
        let (tab_radius, ring_radius) = match self.variant {
            TabsVariant::Pill => (Radius::FULL, h / 2.0),
            TabsVariant::Underline => (Radius::CONTROL, Radius::CONTROL),
        };

        let indicator_key = ElementId::NamedChild(
            Box::new(ElementId::from(id.clone())),
            SharedString::new_static("tabs-indicator"),
        );
        let state = window
            .use_keyed_state(indicator_key, cx, |_, _| {
                Rc::new(RefCell::new((
                    self.motion,
                    SlideIndicator::with_motion(self.motion),
                )))
            })
            .read(cx)
            .clone();
        let indicator = {
            let mut guard = state.borrow_mut();
            if guard.0 != self.motion {
                guard.0 = self.motion;
                guard.1 = SlideIndicator::with_motion(self.motion);
            }
            guard.1.clone()
        };

        indicator.truncate_items(len);
        indicator.select((self.selected < len).then_some(self.selected));

        let first_enabled = self.items.iter().position(|t| !t.disabled);
        let last_enabled = self.items.iter().rposition(|t| !t.disabled);
        let tab_stop_ix = if self.selected < len && !self.items[self.selected].disabled {
            Some(self.selected)
        } else {
            first_enabled
        };

        let disabled_flags: Vec<bool> = self.items.iter().map(|t| t.disabled).collect();
        let on_change = self.on_change;
        let selected_bg = self.theme.selected_fill();
        let selected_fg = self.theme.on_selected();
        let hover_bg = Rgba {
            a: HOVER_LAYER * c.text.a,
            ..c.text
        };
        let press_bg = Rgba {
            a: PRESS_LAYER * c.text.a,
            ..c.text
        };

        let tabs: Vec<_> = self
            .items
            .into_iter()
            .enumerate()
            .map(|(ix, item)| {
                let selected = ix == self.selected && !item.disabled;
                let interactive = !item.disabled && on_change.is_some();
                let focusable = self.focusable && interactive;
                let tab_id = ElementId::NamedInteger(id.clone(), ix as u64);
                let focus = focusable
                    .then(|| focus::handle(window, cx, &tab_id).tab_stop(tab_stop_ix == Some(ix)));

                let fg = match (selected, self.variant) {
                    (true, TabsVariant::Pill) => selected_fg,
                    (true, TabsVariant::Underline) => c.text,
                    (false, _) => c.muted,
                };

                let measure_child = match self.variant {
                    TabsVariant::Pill => indicator.item(ix).into_any_element(),
                    TabsVariant::Underline => div()
                        .absolute()
                        .bottom(px(0.0))
                        .left(px(0.0))
                        .w_full()
                        .h(px(2.0))
                        .child(div().relative().size_full().child(indicator.item(ix)))
                        .into_any_element(),
                };

                let ps_entity = press_state(window, cx, &tab_id);
                let ps_val = *ps_entity.read(cx);
                let squashing = is_squashing(ps_val, interactive);

                let inner_id = ElementId::NamedChild(Box::new(tab_id.clone()), "tab-inner".into());
                let inner = div()
                    .id(inner_id)
                    .when(squashing.is_some(), |d| d.size_full())
                    .when(squashing.is_none(), |d| {
                        d.h(px(h)).flex_shrink().min_w(px(0.0))
                    })
                    .px(px(px_x))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .rounded(px(tab_radius))
                    .text_color(fg)
                    .when(interactive && !selected, |d| {
                        d.hover(move |s| s.bg(hover_bg).text_color(c.text))
                            .active(move |s| s.bg(press_bg))
                    })
                    .when_some(item.icon, |d, ic| d.child(icon(ic, 16.0, fg)))
                    .child(
                        div()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(item.label),
                    )
                    .when_some(item.badge, |d, badge| {
                        let (badge_bg, badge_fg) = match (selected, self.variant) {
                            (true, TabsVariant::Pill) => (
                                state_layer(selected_fg, selected_bg, Interaction::Hover),
                                selected_fg,
                            ),
                            (true, TabsVariant::Underline) => (c.surface_2, c.text),
                            (false, _) => (c.surface_2, c.muted),
                        };
                        d.child(
                            div()
                                .flex_none()
                                .px(px(6.0))
                                .h(px(16.0))
                                .rounded_full()
                                .bg(badge_bg)
                                .text_color(badge_fg)
                                .text_size(px(ty.ui_size_xs))
                                .flex()
                                .items_center()
                                .justify_center()
                                .whitespace_nowrap()
                                .child(badge),
                        )
                    });

                let body = if let Some(sz) = squashing {
                    motion::press_squash(inner, sz, ps_val.pressed_at).into_any_element()
                } else {
                    inner.into_any_element()
                };

                let ps_down = ps_entity.clone();
                let mut el = div()
                    .id(tab_id.clone())
                    .relative()
                    .block_mouse_except_scroll()
                    .h(px(h))
                    .flex()
                    .flex_shrink()
                    .min_w(px(0.0))
                    .rounded(px(tab_radius))
                    .child(measure_child)
                    .child(body)
                    .when(item.disabled, |d| d.opacity(DISABLED_OPACITY))
                    .when(interactive, |d| {
                        d.cursor_pointer()
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                ps_down.update(cx, |s, _| s.pressed_at = Some(motion::now()));
                                window.refresh();
                            })
                    });

                if squashing.is_none() {
                    let ps_measure = ps_entity;
                    el = el.child(
                        canvas(
                            move |bounds, _, cx| {
                                ps_measure.update(cx, |s, _| s.last_size = Some(bounds.size));
                            },
                            |_, (), _, _| {},
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    );
                    if interactive
                        && !motion::reduced_motion()
                        && motion::squash_running(ps_val.pressed_at, motion::now())
                    {
                        motion::request_frame(window);
                    }
                }

                if interactive && let Some(f) = on_change.clone() {
                    el = el.on_click(move |_, window, cx| f(ix, window, cx));
                }

                if focusable {
                    let prev_ix = (0..ix).rev().find(|&j| !disabled_flags[j]);
                    let next_ix = ((ix + 1)..len).find(|&j| !disabled_flags[j]);
                    let handle_of = |to: usize, window: &mut Window, cx: &mut App| {
                        focus::handle(window, cx, &ElementId::NamedInteger(id.clone(), to as u64))
                    };

                    el = el.key_context(CONTEXT);

                    if let Some(to) = prev_ix {
                        let h_to = handle_of(to, window, cx);
                        let on_p = on_change.clone();
                        el = el.on_action(move |_: &TabPrev, window, cx| {
                            window.focus(&h_to);
                            if let Some(f) = &on_p {
                                f(to, window, cx);
                            }
                        });
                    }
                    if let Some(to) = next_ix {
                        let h_to = handle_of(to, window, cx);
                        let on_n = on_change.clone();
                        el = el.on_action(move |_: &TabNext, window, cx| {
                            window.focus(&h_to);
                            if let Some(f) = &on_n {
                                f(to, window, cx);
                            }
                        });
                    }
                    if let Some(to) = first_enabled {
                        let h_to = handle_of(to, window, cx);
                        let on_f = on_change.clone();
                        el = el.on_action(move |_: &TabFirst, window, cx| {
                            window.focus(&h_to);
                            if to != ix
                                && let Some(f) = &on_f
                            {
                                f(to, window, cx);
                            }
                        });
                    }
                    if let Some(to) = last_enabled {
                        let h_to = handle_of(to, window, cx);
                        let on_l = on_change.clone();
                        el = el.on_action(move |_: &TabLast, window, cx| {
                            window.focus(&h_to);
                            if to != ix
                                && let Some(f) = &on_l
                            {
                                f(to, window, cx);
                            }
                        });
                    }
                }

                focus::wire(el, focus, &tab_id, ring_radius, self.theme.focus_ring())
            })
            .collect();

        let (layer_color, layer_radius) = match self.variant {
            TabsVariant::Pill => (selected_bg, px(Radius::FULL)),
            TabsVariant::Underline => (self.theme.focus_ring(), px(1.0)),
        };

        let root = div()
            .relative()
            .flex()
            .flex_row()
            .flex_shrink()
            .min_w(px(0.0))
            .max_w_full()
            .items_center()
            .gap(px(4.0))
            .font_family(ty.ui_family)
            .text_size(px(text_size))
            .font_weight(FontWeight::MEDIUM)
            .child(indicator.layer(layer_color, layer_radius))
            .children(tabs);

        crate::layout_probe::mark(
            root,
            crate::layout_probe::BoxKind::Widget,
            id.to_string(),
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    use gpui::{Context, Render, TestAppContext, Window, div, px};
    use mk_theme::Theme;

    use super::*;
    use crate::Button;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{self, press};

    struct TabsHost {
        selected: usize,
        variant: TabsVariant,
        compact: bool,
        motion: IndicatorMotion,
        disable_middle: bool,
        last_changed: Rc<Cell<Option<usize>>>,
        after_hits: Rc<Cell<u32>>,
    }

    impl Render for TabsHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let hit = self.last_changed.clone();
            let this = cx.entity();
            let after = self.after_hits.clone();
            let items = [
                TabItem::new("General").icon(Icon::Files),
                TabItem::new("Actividad")
                    .badge("4")
                    .disabled(self.disable_middle),
                TabItem::new("Ajustes"),
            ];
            let tabs = Tabs::new("tabs-test", &t, items)
                .selected(self.selected)
                .variant(self.variant)
                .compact(self.compact)
                .motion(self.motion)
                .on_change(move |ix, _, cx| {
                    hit.set(Some(ix));
                    this.update(cx, |s, cx| {
                        s.selected = ix;
                        cx.notify();
                    });
                });
            let next_btn = Button::tonal("after-tabs", &t, "Después").on_click(move |_, w, _| {
                after.set(after.get() + 1);
                w.refresh();
            });
            mark(
                div()
                    .w(px(500.0))
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(tabs)
                    .child(next_btn),
                BoxKind::Region,
                "stage",
                false,
            )
        }
    }

    #[gpui::test]
    fn pill_tabs_slide_with_swatch_and_idle_at_rest(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let probe_init = FrameProbe::start();
        let last = Rc::new(Cell::new(None));
        let (view, vcx) = testing::open_window(cx, |_, _| TabsHost {
            selected: 0,
            variant: TabsVariant::Pill,
            compact: false,
            motion: IndicatorMotion::SIGNATURE,
            disable_middle: false,
            last_changed: last.clone(),
            after_hits: Rc::new(Cell::new(0)),
        });
        probe_init.assert_none("first paint snaps");
        assert_idle(vcx);

        let b0 = testing::bounds_of(vcx, "tabs-test-0").unwrap();
        assert_eq!(f32::from(b0.size.height), 32.0);

        testing::click_id(vcx, "tabs-test-2");
        assert_eq!(last.get(), Some(2));
        view.read_with(vcx, |v, _| assert_eq!(v.selected, 2));

        let probe_mid = FrameProbe::start();
        advance(Duration::from_millis(120));
        render_frame(vcx);
        assert!(probe_mid.requested() > 0, "sliding requests frames");

        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn underline_tabs_slide_2px_bar_and_idle_at_rest(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let last = Rc::new(Cell::new(None));
        let (_view, vcx) = testing::open_window(cx, |_, _| TabsHost {
            selected: 0,
            variant: TabsVariant::Underline,
            compact: true,
            motion: IndicatorMotion::SIGNATURE,
            disable_middle: false,
            last_changed: last.clone(),
            after_hits: Rc::new(Cell::new(0)),
        });
        assert_idle(vcx);
        let b0 = testing::bounds_of(vcx, "tabs-test-0").unwrap();
        assert_eq!(f32::from(b0.size.height), 28.0);

        testing::click_id(vcx, "tabs-test-1");
        assert_eq!(last.get(), Some(1));

        let probe_mid = FrameProbe::start();
        advance(Duration::from_millis(100));
        render_frame(vcx);
        assert!(probe_mid.requested() > 0);

        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_snaps_immediately_and_idles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let last = Rc::new(Cell::new(None));
        let (_view, vcx) = testing::open_window(cx, |_, _| TabsHost {
            selected: 0,
            variant: TabsVariant::Underline,
            compact: false,
            motion: IndicatorMotion::DOCK_PILL,
            disable_middle: false,
            last_changed: last.clone(),
            after_hits: Rc::new(Cell::new(0)),
        });
        let probe = FrameProbe::start();
        testing::click_id(vcx, "tabs-test-2");
        assert_eq!(last.get(), Some(2));
        probe.assert_none("reduced motion skips frames");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn keyboard_navigation_skips_disabled_and_roving_tab_exits(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let last = Rc::new(Cell::new(None));
        let after = Rc::new(Cell::new(0));
        let (view, vcx) = testing::open_window(cx, |_, _| TabsHost {
            selected: 0,
            variant: TabsVariant::Pill,
            compact: false,
            motion: IndicatorMotion::SIGNATURE,
            disable_middle: true,
            last_changed: last.clone(),
            after_hits: after.clone(),
        });

        // Clicking the disabled middle tab does nothing.
        testing::click_id(vcx, "tabs-test-1");
        assert_eq!(last.get(), None);
        view.read_with(vcx, |v, _| assert_eq!(v.selected, 0));

        // Tab focuses the active tab (0); Right skips disabled tab 1 -> lands on 2.
        press(vcx, "tab right");
        assert_eq!(last.get(), Some(2));
        view.read_with(vcx, |v, _| assert_eq!(v.selected, 2));

        // Left skips disabled tab 1 -> lands on 0; End -> 2; Home -> 0.
        press(vcx, "left");
        assert_eq!(last.get(), Some(0));
        press(vcx, "end");
        assert_eq!(last.get(), Some(2));
        press(vcx, "home");
        assert_eq!(last.get(), Some(0));

        // Enter / Space activate the focused tab.
        last.set(None);
        press(vcx, "enter");
        assert_eq!(last.get(), Some(0));
        last.set(None);
        press(vcx, "space");
        assert_eq!(last.get(), Some(0));

        // Roving tab stop: pressing Tab exits the tab bar to the button after it.
        press(vcx, "tab enter");
        assert_eq!(after.get(), 1);
    }

    #[gpui::test]
    fn focusable_false_skips_tab_stops(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let hits = Rc::new(Cell::new(None));
        let h = hits.clone();
        let after = Rc::new(Cell::new(0));
        let a = after.clone();
        let (_view, vcx) = testing::open_window(cx, move |_, _| {
            struct OptOutHost {
                hits: Rc<Cell<Option<usize>>>,
                after: Rc<Cell<u32>>,
            }
            impl Render for OptOutHost {
                fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                    let t = Theme::dark();
                    let h = self.hits.clone();
                    let a = self.after.clone();
                    div()
                        .w(px(400.0))
                        .p(px(12.0))
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            Tabs::new("tabs-optout", &t, ["A", "B"])
                                .focusable(false)
                                .on_change(move |ix, _, _| h.set(Some(ix))),
                        )
                        .child(Button::tonal("after-optout", &t, "Next").on_click(
                            move |_, w, _| {
                                a.set(a.get() + 1);
                                w.refresh();
                            },
                        ))
                }
            }
            OptOutHost { hits: h, after: a }
        });
        press(vcx, "tab enter");
        assert_eq!(hits.get(), None);
        assert_eq!(after.get(), 1);
    }

    #[gpui::test]
    fn layout_audit_passes_for_both_variants(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        for variant in [TabsVariant::Pill, TabsVariant::Underline] {
            let (_view, vcx) = testing::open_window(cx, move |_, _| TabsHost {
                selected: 1,
                variant,
                compact: false,
                motion: IndicatorMotion::SIGNATURE,
                disable_middle: false,
                last_changed: Rc::new(Cell::new(None)),
                after_hits: Rc::new(Cell::new(0)),
            });
            let frame = measure(vcx, 520.0, 240.0);
            let mut bad = Vec::new();
            let at = |msg: &str| format!("tabs ({variant:?}): {msg}");
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "stage", &["stage"], &mut bad);
            assert!(bad.is_empty(), "layout audit failures:\n{}", bad.join("\n"));
        }
    }

    #[gpui::test]
    fn tab_press_squash_animates_without_disturbing_indicator(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_view, vcx) = testing::open_window(cx, |_, _| TabsHost {
            selected: 0,
            variant: TabsVariant::Pill,
            compact: false,
            motion: IndicatorMotion::SIGNATURE,
            disable_middle: false,
            last_changed: Rc::new(Cell::new(None)),
            after_hits: Rc::new(Cell::new(0)),
        });
        assert_idle(vcx);

        let rest = testing::bounds_of(vcx, "tabs-test-2").unwrap().size;
        let pos = testing::bounds_of(vcx, "tabs-test-2").unwrap().center();
        vcx.simulate_mouse_down(pos, MouseButton::Left, gpui::Modifiers::none());
        render_frame(vcx);
        advance(crate::motion::PRESS_DOWN);
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "tab press_squash requests frames");
        assert_eq!(
            testing::bounds_of(vcx, "tabs-test-2").unwrap().size,
            rest,
            "outer tab box keeps resting size for SlideIndicator"
        );
        vcx.simulate_mouse_up(pos, MouseButton::Left, gpui::Modifiers::none());
        settle(vcx);
        assert_idle(vcx);
    }
}
