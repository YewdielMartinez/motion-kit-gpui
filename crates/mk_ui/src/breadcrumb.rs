//! `Breadcrumb`: hierarchical path navigation with middle-folding ellipsis and responsive collapse.
//!
//! Stateless: the caller provides the path items and `on_select` / `on_expand` callbacks.
//! The last item represents the current page (`c.text`, `FontWeight::MEDIUM`, non-interactive);
//! preceding items are muted links (`c.muted`) with a Material hover `state_layer` and keyboard
//! focus ring (`theme.focus_ring()`). When `len > max_visible` (or when `responsive_collapse`
//! measures a narrow container via [`MeasuredWidth`]), middle items fold into an interactive `"…"`
//! button (`BreadcrumbSlot::Ellipsis(start, end)`). Zero frames are requested at rest.

use std::rc::Rc;

use gpui::{
    App, ElementId, FontWeight, IntoElement, RenderOnce, Rgba, SharedString, Window, div,
    prelude::*, px,
};
use mk_icons::{Icon, icon};
use mk_theme::{Radius, Theme};

use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::measure::MeasuredWidth;
use crate::motion::{DISABLED_OPACITY, HOVER_LAYER, Interaction, PRESS_LAYER, state_layer};

type SelectFn = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;
type ExpandFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// Breakpoints (logical px) used when [`Breadcrumb::responsive_collapse`] is enabled.
const RESPONSIVE_BREAKS: &[f32] = &[300.0, 440.0];

/// A slot produced by [`collapse_breadcrumb_indices`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreadcrumbSlot {
    /// A visible breadcrumb item at index `ix` (`0..len`).
    Item(usize),
    /// A collapsed middle run covering the half-open range `start..end` (inclusive `start`,
    /// exclusive `end`, so items with `start <= i < end` are hidden behind `"…"`).
    Ellipsis(usize, usize),
}

/// Computes the visible slots for a breadcrumb of `len` items capped at `max_visible` items.
///
/// - If `len <= max_visible` or `max_visible < 2`, all items `0..len` are returned in order.
/// - Otherwise, keeps the first item (`0`), inserts [`BreadcrumbSlot::Ellipsis`]`(1, end)` for
///   the folded middle range `1..end`, and appends the last `max_visible - 1` items.
///
/// ```
/// use mk_ui::breadcrumb::{BreadcrumbSlot, collapse_breadcrumb_indices};
///
/// assert_eq!(
///     collapse_breadcrumb_indices(5, 3),
///     vec![
///         BreadcrumbSlot::Item(0),
///         BreadcrumbSlot::Ellipsis(1, 3),
///         BreadcrumbSlot::Item(3),
///         BreadcrumbSlot::Item(4),
///     ]
/// );
/// assert_eq!(
///     collapse_breadcrumb_indices(3, 4),
///     vec![
///         BreadcrumbSlot::Item(0),
///         BreadcrumbSlot::Item(1),
///         BreadcrumbSlot::Item(2),
///     ]
/// );
/// ```
pub fn collapse_breadcrumb_indices(len: usize, max_visible: usize) -> Vec<BreadcrumbSlot> {
    if len == 0 {
        return Vec::new();
    }
    if len <= max_visible || max_visible < 2 {
        return (0..len).map(BreadcrumbSlot::Item).collect();
    }
    let keep_end = max_visible - 1;
    let hidden_end = len - keep_end;
    let mut slots = Vec::with_capacity(max_visible + 1);
    slots.push(BreadcrumbSlot::Item(0));
    slots.push(BreadcrumbSlot::Ellipsis(1, hidden_end));
    for ix in hidden_end..len {
        slots.push(BreadcrumbSlot::Item(ix));
    }
    slots
}

/// One path segment inside a [`Breadcrumb`].
#[derive(Clone, Debug)]
pub struct BreadcrumbItem {
    pub label: SharedString,
    pub icon: Option<Icon>,
    pub disabled: bool,
}

impl BreadcrumbItem {
    /// Creates an enabled breadcrumb segment with `label`.
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            disabled: false,
        }
    }

    /// Adds a leading 14 px icon to this segment.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Marks this segment as disabled (`DISABLED_OPACITY` = 0.38, inert, not focusable).
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl From<&str> for BreadcrumbItem {
    fn from(label: &str) -> Self {
        BreadcrumbItem::new(label.to_string())
    }
}

impl From<String> for BreadcrumbItem {
    fn from(label: String) -> Self {
        BreadcrumbItem::new(label)
    }
}

impl From<SharedString> for BreadcrumbItem {
    fn from(label: SharedString) -> Self {
        BreadcrumbItem::new(label)
    }
}

struct BreadcrumbState {
    expanded: bool,
    last_len: usize,
    last_max_visible: usize,
    measured: MeasuredWidth,
}

impl BreadcrumbState {
    fn new(len: usize, max_visible: usize) -> Self {
        Self {
            expanded: false,
            last_len: len,
            last_max_visible: max_visible,
            measured: MeasuredWidth::with_breaks(RESPONSIVE_BREAKS),
        }
    }
}

/// Hierarchical path navigation with middle-item folding (`"…"`), responsive width collapse via
/// [`MeasuredWidth`], and keyboard focus rings on interactive segments.
#[derive(IntoElement)]
pub struct Breadcrumb {
    id: ElementId,
    theme: Theme,
    items: Vec<BreadcrumbItem>,
    max_visible: usize,
    responsive_collapse: bool,
    separator: Icon,
    focusable: bool,
    on_select: Option<SelectFn>,
    on_expand: Option<ExpandFn>,
}

impl Breadcrumb {
    /// Creates a breadcrumb for `items` (without collapse unless `.max_visible` or
    /// `.responsive_collapse(true)` is set).
    pub fn new(id: impl Into<ElementId>, theme: &Theme, items: Vec<BreadcrumbItem>) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            items,
            max_visible: usize::MAX,
            responsive_collapse: false,
            separator: Icon::ChevronRight,
            focusable: true,
            on_select: None,
            on_expand: None,
        }
    }

    /// Maximum number of visible path items before folding middle segments into `"…"`.
    /// Values `< 2` disable folding.
    pub fn max_visible(mut self, max_visible: usize) -> Self {
        self.max_visible = max_visible;
        self
    }

    /// Automatically folds middle items when the container is narrow (`< 440 px` caps at 3 items,
    /// `< 300 px` caps at 2 items) using [`MeasuredWidth`].
    pub fn responsive_collapse(mut self, responsive: bool) -> Self {
        self.responsive_collapse = responsive;
        self
    }

    /// Separator icon placed between segments (defaults to [`Icon::ChevronRight`]).
    pub fn separator(mut self, separator: Icon) -> Self {
        self.separator = separator;
        self
    }

    /// Enables keyboard focus (`Tab` stops + focus ring) on clickable segments and `"…"`.
    /// On by default; `false` for decorative use.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Callback invoked with the activated segment index when a non-current item is clicked or
    /// activated via `Enter` / `Space`.
    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// Callback invoked when the collapsed `"…"` button is clicked or activated via `Enter` /
    /// `Space`. Clicking `"…"` also expands the breadcrumb in place automatically.
    pub fn on_expand(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_expand = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Breadcrumb {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let id = self.id;
        let len = self.items.len();

        let state_key =
            ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("bc-state"));
        let state_entity = window.use_keyed_state(state_key, cx, |_, _| {
            BreadcrumbState::new(len, self.max_visible)
        });

        let (expanded, measured) = state_entity.update(cx, |st, _| {
            if st.last_len != len || st.last_max_visible != self.max_visible {
                st.expanded = false;
                st.last_len = len;
                st.last_max_visible = self.max_visible;
            }
            (st.expanded, st.measured.clone())
        });

        let effective_max = if expanded {
            usize::MAX
        } else if self.responsive_collapse {
            let width = measured
                .width()
                .unwrap_or_else(|| f32::from(window.viewport_size().width));
            if width < RESPONSIVE_BREAKS[0] {
                self.max_visible.min(2)
            } else if width < RESPONSIVE_BREAKS[1] {
                self.max_visible.min(3)
            } else {
                self.max_visible
            }
        } else {
            self.max_visible
        };

        let slots = collapse_breadcrumb_indices(len, effective_max);
        let hover_bg = Rgba {
            a: HOVER_LAYER * c.text.a,
            ..c.text
        };
        let press_bg = Rgba {
            a: PRESS_LAYER * c.text.a,
            ..c.text
        };
        let more_hover = state_layer(c.text, c.surface_3, Interaction::Hover);
        let more_press = state_layer(c.text, c.surface_3, Interaction::Press);
        let ring_color = self.theme.focus_ring();
        let on_select = self.on_select;
        let on_expand = self.on_expand;

        let slot_count = slots.len();
        let children: Vec<_> = slots
            .into_iter()
            .enumerate()
            .map(|(slot_ix, slot)| {
                let is_first_slot = slot_ix == 0;
                let is_last_slot = slot_ix + 1 == slot_count;

                let node = match slot {
                    BreadcrumbSlot::Item(ix) => {
                        let item = &self.items[ix];
                        let is_current = ix + 1 == len;
                        let item_id = ElementId::NamedChild(
                            Box::new(id.clone()),
                            SharedString::from(ix.to_string()),
                        );

                        if is_current {
                            let el = div()
                                .id(item_id.clone())
                                .min_w(px(0.0))
                                .flex_shrink()
                                .h(px(24.0))
                                .px(px(4.0))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(5.0))
                                .text_color(c.text)
                                .font_weight(FontWeight::MEDIUM)
                                .when(item.disabled, |d| d.opacity(DISABLED_OPACITY))
                                .when_some(item.icon, |d, ic| {
                                    d.child(div().flex_none().child(icon(ic, 14.0, c.text)))
                                })
                                .child(
                                    div()
                                        .min_w(px(0.0))
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .child(item.label.clone()),
                                );
                            focus::wire(el, None, &item_id, Radius::CHIP, ring_color)
                                .into_any_element()
                        } else {
                            let interactive = !item.disabled && on_select.is_some();
                            let focusable = self.focusable && interactive;
                            let focus = focusable.then(|| focus::handle(window, cx, &item_id));
                            let fg = c.muted;

                            let mut el = div()
                                .id(item_id.clone())
                                .relative()
                                .occlude()
                                .flex_none()
                                .h(px(24.0))
                                .px(px(6.0))
                                .rounded(px(Radius::CHIP))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(5.0))
                                .text_color(fg)
                                .whitespace_nowrap()
                                .when(item.disabled, |d| d.opacity(DISABLED_OPACITY))
                                .when(interactive, |d| {
                                    d.cursor_pointer()
                                        .hover(move |s| s.bg(hover_bg).text_color(c.text))
                                        .active(move |s| s.bg(press_bg))
                                })
                                .when_some(item.icon, |d, ic| d.child(icon(ic, 14.0, fg)))
                                .child(div().whitespace_nowrap().child(item.label.clone()));

                            if interactive && let Some(cb) = on_select.clone() {
                                el = el.on_click(move |_, window, cx| cb(ix, window, cx));
                            }

                            focus::wire(el, focus, &item_id, Radius::CHIP, ring_color)
                                .into_any_element()
                        }
                    }
                    BreadcrumbSlot::Ellipsis(_start, _end) => {
                        let ellipsis_id = ElementId::NamedChild(
                            Box::new(id.clone()),
                            SharedString::new_static("ellipsis"),
                        );
                        let focus = self
                            .focusable
                            .then(|| focus::handle(window, cx, &ellipsis_id));
                        let st_ent = state_entity.clone();
                        let expand_cb = on_expand.clone();

                        let el = div()
                            .id(ellipsis_id.clone())
                            .relative()
                            .occlude()
                            .flex_none()
                            .h(px(24.0))
                            .px(px(7.0))
                            .rounded(px(Radius::CONTROL))
                            .bg(c.surface_3)
                            .text_color(c.muted)
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .whitespace_nowrap()
                            .hover(move |s| s.bg(more_hover).text_color(c.text))
                            .active(move |s| s.bg(more_press))
                            .on_click(move |_, window, cx| {
                                st_ent.update(cx, |st, _| st.expanded = true);
                                if let Some(cb) = &expand_cb {
                                    cb(window, cx);
                                }
                                window.refresh();
                            })
                            .child("…");

                        focus::wire(el, focus, &ellipsis_id, Radius::CONTROL, ring_color)
                            .into_any_element()
                    }
                };

                if is_first_slot {
                    node
                } else {
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .when(is_last_slot, |d| d.min_w(px(0.0)).flex_shrink())
                        .when(!is_last_slot, |d| d.flex_none())
                        .child(div().flex_none().opacity(0.6).child(icon(
                            self.separator,
                            14.0,
                            c.muted,
                        )))
                        .child(node)
                        .into_any_element()
                }
            })
            .collect();

        let root = div()
            .id(id.clone())
            .relative()
            .flex()
            .flex_row()
            .when(expanded, |d| d.flex_wrap())
            .items_center()
            .gap(px(4.0))
            .min_w(px(0.0))
            .max_w_full()
            .font_family(ty.ui_family)
            .text_size(px(ty.ui_size_md))
            .when(self.responsive_collapse, |d| d.child(measured.probe()))
            .children(children);

        mark(root, BoxKind::Widget, id.to_string(), false)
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
    use crate::motion::testing::{FrameProbe, assert_idle, reduced_motion_override};
    use crate::testing::{self, press};

    #[test]
    fn collapse_breadcrumb_indices_handles_thresholds() {
        assert_eq!(collapse_breadcrumb_indices(0, 4), Vec::new());
        assert_eq!(
            collapse_breadcrumb_indices(3, 4),
            vec![
                BreadcrumbSlot::Item(0),
                BreadcrumbSlot::Item(1),
                BreadcrumbSlot::Item(2),
            ]
        );
        // max_visible < 2 disables folding.
        assert_eq!(
            collapse_breadcrumb_indices(4, 1),
            vec![
                BreadcrumbSlot::Item(0),
                BreadcrumbSlot::Item(1),
                BreadcrumbSlot::Item(2),
                BreadcrumbSlot::Item(3),
            ]
        );
        // len = 5, max_visible = 3 -> [0, Ellipsis(1..3), 3, 4]
        assert_eq!(
            collapse_breadcrumb_indices(5, 3),
            vec![
                BreadcrumbSlot::Item(0),
                BreadcrumbSlot::Ellipsis(1, 3),
                BreadcrumbSlot::Item(3),
                BreadcrumbSlot::Item(4),
            ]
        );
        // len = 6, max_visible = 4 -> [0, Ellipsis(1..3), 3, 4, 5]
        assert_eq!(
            collapse_breadcrumb_indices(6, 4),
            vec![
                BreadcrumbSlot::Item(0),
                BreadcrumbSlot::Ellipsis(1, 3),
                BreadcrumbSlot::Item(3),
                BreadcrumbSlot::Item(4),
                BreadcrumbSlot::Item(5),
            ]
        );
        // len = 5, max_visible = 2 -> [0, Ellipsis(1..4), 4]
        assert_eq!(
            collapse_breadcrumb_indices(5, 2),
            vec![
                BreadcrumbSlot::Item(0),
                BreadcrumbSlot::Ellipsis(1, 4),
                BreadcrumbSlot::Item(4),
            ]
        );
    }

    struct BreadcrumbHost {
        max_visible: usize,
        responsive: bool,
        selected: Rc<Cell<Option<usize>>>,
        expanded_hits: Rc<Cell<u32>>,
    }

    impl Render for BreadcrumbHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let sel = self.selected.clone();
            let exp = self.expanded_hits.clone();
            let items = vec![
                BreadcrumbItem::new("Inicio").icon(Icon::Home),
                BreadcrumbItem::new("Proyectos"),
                BreadcrumbItem::new("motion-kit"),
                BreadcrumbItem::new("Componentes"),
                BreadcrumbItem::new("Breadcrumb"),
            ];
            let bc = Breadcrumb::new("bc-test", &t, items)
                .max_visible(self.max_visible)
                .responsive_collapse(self.responsive)
                .on_select(move |ix, _, _| sel.set(Some(ix)))
                .on_expand(move |_, _| exp.set(exp.get() + 1));

            mark(
                div().w_full().max_w(px(520.0)).p(px(16.0)).child(bc),
                BoxKind::Region,
                "stage",
                false,
            )
        }
    }

    #[gpui::test]
    fn segments_ellipsis_and_current_page_interactions(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let probe = FrameProbe::start();
        let selected = Rc::new(Cell::new(None));
        let expanded = Rc::new(Cell::new(0));
        let (_view, vcx) = testing::open_window(cx, |_, _| BreadcrumbHost {
            max_visible: 3,
            responsive: false,
            selected: selected.clone(),
            expanded_hits: expanded.clone(),
        });
        probe.assert_none("breadcrumb requests 0 frames on render");
        assert_idle(vcx);

        // First item (0) is clickable.
        testing::click_id(vcx, "bc-test-0");
        assert_eq!(selected.get(), Some(0));

        // Middle items (1, 2) are collapsed behind ellipsis.
        assert!(testing::bounds_of(vcx, "bc-test-1").is_none());
        assert!(testing::bounds_of(vcx, "bc-test-ellipsis").is_some());

        // Last item (4, current page) is non-interactive.
        selected.set(None);
        testing::click_id(vcx, "bc-test-4");
        assert_eq!(selected.get(), None);

        // Clicking ellipsis triggers on_expand and reveals hidden items.
        testing::click_id(vcx, "bc-test-ellipsis");
        assert_eq!(expanded.get(), 1);
        assert!(testing::bounds_of(vcx, "bc-test-1").is_some());
        assert!(testing::bounds_of(vcx, "bc-test-2").is_some());

        // Revealed item 1 is now clickable.
        testing::click_id(vcx, "bc-test-1");
        assert_eq!(selected.get(), Some(1));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn keyboard_tab_and_enter_space_activate_segments_and_ellipsis(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let selected = Rc::new(Cell::new(None));
        let expanded = Rc::new(Cell::new(0));
        let (_view, vcx) = testing::open_window(cx, |_, _| BreadcrumbHost {
            max_visible: 3,
            responsive: false,
            selected: selected.clone(),
            expanded_hits: expanded.clone(),
        });

        // First Tab focuses segment 0; Enter selects 0.
        press(vcx, "tab enter");
        assert_eq!(selected.get(), Some(0));

        // Next Tab focuses ellipsis; Space expands it.
        press(vcx, "tab space");
        assert_eq!(expanded.get(), 1);

        // After expanding, hidden segment 1 is visible and clickable.
        testing::click_id(vcx, "bc-test-1");
        assert_eq!(selected.get(), Some(1));
    }

    #[gpui::test]
    fn responsive_collapse_folds_at_narrow_width_and_idles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let selected = Rc::new(Cell::new(None));
        let (_view, vcx) = testing::open_window(cx, |_, _| BreadcrumbHost {
            max_visible: usize::MAX,
            responsive: true,
            selected: selected.clone(),
            expanded_hits: Rc::new(Cell::new(0)),
        });

        // Wide width (>= 440 px) shows all items without ellipsis.
        let _wide = measure(vcx, 540.0, 180.0);
        assert!(testing::bounds_of(vcx, "bc-test-ellipsis").is_none());

        // Narrow width (< 300 px) folds middle items behind ellipsis.
        let _narrow = measure(vcx, 260.0, 180.0);
        assert!(testing::bounds_of(vcx, "bc-test-ellipsis").is_some());
        assert_idle(vcx);
    }

    #[gpui::test]
    fn layout_audit_passes_for_collapsed_and_expanded_breadcrumb(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        for max_visible in [3, usize::MAX] {
            let (_view, vcx) = testing::open_window(cx, move |_, _| BreadcrumbHost {
                max_visible,
                responsive: false,
                selected: Rc::new(Cell::new(None)),
                expanded_hits: Rc::new(Cell::new(0)),
            });
            let frame = measure(vcx, 540.0, 220.0);
            let mut bad = Vec::new();
            let at = |msg: &str| format!("breadcrumb (max={max_visible}): {msg}");
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "stage", &["stage"], &mut bad);
            assert!(bad.is_empty(), "layout audit failures:\n{}", bad.join("\n"));
        }
    }
}
