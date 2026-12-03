//! `Toolbar`: an option/tool rail whose active capsule stretches like slime between items.
//!
//! Stateless: the caller owns the selected index and re-renders from `on_change`.
//! When `selected` moves, the leading edge of the `Theme::selected_fill()` capsule advances with
//! `ease::SWATCH` over `TOOLBAR_SLIME_DURATION - TOOLBAR_SLIME_LAG` (340 ms) while the trailing
//! edge starts after `TOOLBAR_SLIME_LAG` (80 ms), stretching the capsule before it settles at
//! `TOOLBAR_SLIME_DURATION` (420 ms). First paint snaps, resize snaps, reduced motion snaps, and
//! 0 frames are requested at rest (`motion::testing::assert_idle`).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ElementId, FocusHandle, FontWeight, IntoElement, KeyDownEvent, MouseButton,
    Pixels, Point, RenderOnce, SharedString, Size, Window, canvas, div, fill, prelude::*, px, size,
};
use mk_icons::{Icon, icon};
use mk_theme::{Radius, Theme, motion::ease};

use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{self, DISABLED_OPACITY, Interaction, state_layer};

type IndexFn = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

/// Total duration of the elastic slime transition between toolbar items (420 ms).
pub const TOOLBAR_SLIME_DURATION: Duration = Duration::from_millis(420);

/// Delay before the trailing edge starts catching up to the leading edge (80 ms).
pub const TOOLBAR_SLIME_LAG: Duration = Duration::from_millis(80);

/// Axis direction of a [`Toolbar`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolbarOrientation {
    /// Items laid out left-to-right; `ArrowLeft` / `ArrowRight` navigate.
    #[default]
    Horizontal,
    /// Items laid out top-to-bottom; `ArrowUp` / `ArrowDown` navigate.
    Vertical,
}

/// One tool button inside a [`Toolbar`].
#[derive(Clone, Debug)]
pub struct ToolbarItem {
    pub id: SharedString,
    pub label: SharedString,
    pub icon: Option<Icon>,
    pub disabled: bool,
}

impl ToolbarItem {
    /// Creates an enabled toolbar item with an identifier and label.
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            disabled: false,
        }
    }

    /// Adds a leading 16 px icon to the item.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Marks this item as disabled (`DISABLED_OPACITY` = 0.38, inert, skipped by keyboard).
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Computes the `(min, max)` coordinates along the toolbar axis during a slime transition from
/// `from` to `to` at `elapsed_ms`.
///
/// When moving forward (`to.0 > from.0`), the leading edge (`max`) advances with `ease::SWATCH`
/// across `TOOLBAR_SLIME_DURATION - TOOLBAR_SLIME_LAG`, while the trailing edge (`min`) waits
/// `TOOLBAR_SLIME_LAG` before chasing it, stretching the pill mid-flight. When moving backward,
/// the left/top edge (`min`) leads and the right/bottom edge (`max`) trails.
///
/// Under [`motion::reduced_motion()`] or once `elapsed_ms >= TOOLBAR_SLIME_DURATION`, returns `to`
/// unchanged.
///
/// ```
/// use mk_ui::toolbar::{TOOLBAR_SLIME_DURATION, slime_bounds_at};
///
/// assert_eq!(slime_bounds_at((0.0, 40.0), (80.0, 120.0), 0.0), (0.0, 40.0));
/// let (min, max) = slime_bounds_at((0.0, 40.0), (80.0, 120.0), 160.0);
/// assert!(max - min > 40.0);
/// assert_eq!(
///     slime_bounds_at((0.0, 40.0), (80.0, 120.0), TOOLBAR_SLIME_DURATION.as_secs_f32() * 1000.0),
///     (80.0, 120.0)
/// );
/// ```
pub fn slime_bounds_at(from: (f32, f32), to: (f32, f32), elapsed_ms: f32) -> (f32, f32) {
    let total_ms = TOOLBAR_SLIME_DURATION.as_secs_f32() * 1000.0;
    let lag_ms = TOOLBAR_SLIME_LAG.as_secs_f32() * 1000.0;
    let move_ms = (total_ms - lag_ms).max(1.0);

    if motion::reduced_motion()
        || elapsed_ms >= total_ms
        || ((from.0 - to.0).abs() < f32::EPSILON && (from.1 - to.1).abs() < f32::EPSILON)
    {
        return to;
    }
    if elapsed_ms <= 0.0 {
        return from;
    }

    let lead_t = (elapsed_ms / move_ms).clamp(0.0, 1.0);
    let trail_t = ((elapsed_ms - lag_ms) / move_ms).clamp(0.0, 1.0);
    let lead_p = ease::SWATCH.solve(lead_t);
    let trail_p = ease::SWATCH.solve(trail_t);

    let forward = to.0 > from.0 || ((to.0 - from.0).abs() < f32::EPSILON && to.1 >= from.1);
    if forward {
        let min = from.0 + (to.0 - from.0) * trail_p;
        let max = from.1 + (to.1 - from.1) * lead_p;
        (min, max.max(min))
    } else {
        let min = from.0 + (to.0 - from.0) * lead_p;
        let max = from.1 + (to.1 - from.1) * trail_p;
        (min.min(max), max)
    }
}

#[derive(Clone, Copy, Default)]
struct PressEntry {
    pressed_at: Option<Instant>,
    last_size: Option<Size<Pixels>>,
}

#[derive(Default)]
struct ToolbarState {
    last_selected: Option<usize>,
    last_explicit_at: Option<Instant>,
    changed_at_set: bool,
    from_rect: Option<Bounds<Pixels>>,
    current_rect: Option<Bounds<Pixels>>,
    target_rect: Option<Bounds<Pixels>>,
    started_at: Option<Instant>,
    item_bounds: Vec<Option<Bounds<Pixels>>>,
    presses: Vec<PressEntry>,
}

/// A capsule rail of tools with an elastic slime selection indicator (`Theme::selected_fill` /
/// `Theme::on_selected`).
///
/// Supports [`ToolbarOrientation::Horizontal`] and [`ToolbarOrientation::Vertical`], compact
/// density, `press_squash` feedback, roving keyboard navigation (`ArrowLeft`/`ArrowRight` or
/// `ArrowUp`/`ArrowDown`, `Home`/`End`, `Enter`/`Space`), and 0 frames at rest.
#[derive(IntoElement)]
pub struct Toolbar {
    id: ElementId,
    theme: Theme,
    items: Vec<ToolbarItem>,
    selected: usize,
    orientation: ToolbarOrientation,
    compact: bool,
    disabled: bool,
    focusable: bool,
    changed_at: Option<Instant>,
    changed_at_set: bool,
    on_change: Option<IndexFn>,
}

impl Toolbar {
    /// Creates a toolbar with `items` and `selected` index.
    pub fn new(
        id: impl Into<ElementId>,
        theme: &Theme,
        items: Vec<ToolbarItem>,
        selected: usize,
    ) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            items,
            selected,
            orientation: ToolbarOrientation::Horizontal,
            compact: false,
            disabled: false,
            focusable: true,
            changed_at: None,
            changed_at_set: false,
            on_change: None,
        }
    }

    /// Sets [`ToolbarOrientation::Horizontal`] (default) or [`ToolbarOrientation::Vertical`].
    pub fn orientation(mut self, orientation: ToolbarOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// Uses tighter item height (28 px vs 32 px) and horizontal padding (8 px vs 12 px).
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    /// Dimmed (`DISABLED_OPACITY` = 0.38), inert and skipped by keyboard navigation.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Enables keyboard focus (roving tab stop + ring). On by default; `false` for decorative use.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Optional explicit transition timestamp (`Some(motion::now())` to animate, `None` to snap).
    /// When omitted, `Toolbar` detects changes to `selected` automatically.
    pub fn changed_at(mut self, changed_at: Option<Instant>) -> Self {
        self.changed_at = changed_at;
        self.changed_at_set = true;
        self
    }

    /// Callback invoked with the activated item index on click, arrow keys, `Home`/`End`, or
    /// `Enter`/`Space`.
    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

fn item_element_id(root_id: &ElementId, ix: usize) -> ElementId {
    ElementId::NamedChild(
        Box::new(root_id.clone()),
        SharedString::from(ix.to_string()),
    )
}

fn resolve_nav_target(
    key: &str,
    orientation: ToolbarOrientation,
    ix: usize,
    enabled_indices: &[usize],
) -> Option<usize> {
    if enabled_indices.is_empty() {
        return None;
    }
    let pos = enabled_indices.iter().position(|&i| i == ix)?;
    let len = enabled_indices.len();
    match (orientation, key) {
        (ToolbarOrientation::Horizontal, "left") | (ToolbarOrientation::Vertical, "up") => {
            Some(enabled_indices[(pos + len - 1) % len])
        }
        (ToolbarOrientation::Horizontal, "right") | (ToolbarOrientation::Vertical, "down") => {
            Some(enabled_indices[(pos + 1) % len])
        }
        (_, "home") => enabled_indices.first().copied(),
        (_, "end") => enabled_indices.last().copied(),
        _ => None,
    }
}

fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn slime_cross_pinch(from_span: f32, target_span: f32, elapsed_ms: f32, total_ms: f32) -> f32 {
    if (from_span - target_span).abs() <= 0.5 || elapsed_ms >= total_ms {
        return 1.0;
    }
    let progress = (elapsed_ms / total_ms).clamp(0.0, 1.0);
    // Mid-flight stretch pinches the cross-axis slightly (to ~0.86), then settles smoothly back to 1.0.
    let envelope = (std::f32::consts::PI * progress).sin().max(0.0);
    let settle = ease::SWATCH.solve(progress);
    1.0 - 0.14 * envelope * (1.0 - 0.35 * settle)
}

fn paint_slime_rect(
    from: Bounds<Pixels>,
    target: Bounds<Pixels>,
    orientation: ToolbarOrientation,
    elapsed_ms: f32,
) -> Bounds<Pixels> {
    let total_ms = (TOOLBAR_SLIME_DURATION.as_secs_f32() * 1000.0).max(1.0);
    let cross_t = ease::SWATCH.solve((elapsed_ms / total_ms).clamp(0.0, 1.0));
    match orientation {
        ToolbarOrientation::Horizontal => {
            let fx = (
                f32::from(from.origin.x),
                f32::from(from.origin.x + from.size.width),
            );
            let tx = (
                f32::from(target.origin.x),
                f32::from(target.origin.x + target.size.width),
            );
            let (x0, x1) = slime_bounds_at(fx, tx, elapsed_ms);
            let base_y = lerp_f32(
                f32::from(from.origin.y),
                f32::from(target.origin.y),
                cross_t,
            );
            let base_h = lerp_f32(
                f32::from(from.size.height),
                f32::from(target.size.height),
                cross_t,
            )
            .max(0.0);
            let pinch = slime_cross_pinch(fx.0, tx.0, elapsed_ms, total_ms);
            let h = base_h * pinch;
            let y = base_y + (base_h - h) * 0.5;
            Bounds::new(
                Point::new(px(x0), px(y)),
                size(px((x1 - x0).max(0.0)), px(h)),
            )
        }
        ToolbarOrientation::Vertical => {
            let fy = (
                f32::from(from.origin.y),
                f32::from(from.origin.y + from.size.height),
            );
            let ty = (
                f32::from(target.origin.y),
                f32::from(target.origin.y + target.size.height),
            );
            let (y0, y1) = slime_bounds_at(fy, ty, elapsed_ms);
            let base_x = lerp_f32(
                f32::from(from.origin.x),
                f32::from(target.origin.x),
                cross_t,
            );
            let base_w = lerp_f32(
                f32::from(from.size.width),
                f32::from(target.size.width),
                cross_t,
            )
            .max(0.0);
            let pinch = slime_cross_pinch(fy.0, ty.0, elapsed_ms, total_ms);
            let w = base_w * pinch;
            let x = base_x + (base_w - w) * 0.5;
            Bounds::new(
                Point::new(px(x), px(y0)),
                size(px(w), px((y1 - y0).max(0.0))),
            )
        }
    }
}

impl RenderOnce for Toolbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let track = c.surface_2;
        let selected_bg = self.theme.selected_fill();
        let selected_fg = self.theme.on_selected();
        let hover_bg = state_layer(c.text, track, Interaction::Hover);
        let press_bg = state_layer(c.text, track, Interaction::Press);

        let id = self.id;
        let len = self.items.len();
        let at = motion::now();

        let state_key = ElementId::NamedChild(
            Box::new(id.clone()),
            SharedString::new_static("toolbar-state"),
        );
        let state = window
            .use_keyed_state(state_key, cx, |_, _| {
                Rc::new(RefCell::new(ToolbarState::default()))
            })
            .read(cx)
            .clone();

        let valid_sel = (self.selected < len && !self.items[self.selected].disabled)
            .then_some(self.selected)
            .or_else(|| (self.selected < len).then_some(self.selected));

        {
            let mut st = state.borrow_mut();
            st.item_bounds.resize(len, None);
            st.presses.resize(len, PressEntry::default());
            st.changed_at_set = self.changed_at_set;

            if self.changed_at_set {
                if self.changed_at != st.last_explicit_at {
                    st.last_explicit_at = self.changed_at;
                    if let Some(t) = self.changed_at {
                        if st.last_selected != valid_sel {
                            st.from_rect = st.current_rect.or(st.target_rect);
                            st.target_rect = None;
                            st.started_at = Some(t);
                        }
                    } else {
                        st.started_at = None;
                        st.from_rect = None;
                        st.target_rect = None;
                    }
                }
                st.last_selected = valid_sel;
            } else {
                match (st.last_selected, valid_sel) {
                    (None, sel) => {
                        st.last_selected = sel;
                        st.started_at = None;
                        st.from_rect = None;
                    }
                    (Some(prev), Some(next)) if prev != next => {
                        st.last_selected = Some(next);
                        st.from_rect = st.current_rect.or(st.target_rect);
                        st.target_rect = None;
                        st.started_at = Some(at);
                    }
                    (Some(_), None) => {
                        st.last_selected = None;
                        st.started_at = None;
                        st.from_rect = None;
                        st.current_rect = None;
                        st.target_rect = None;
                    }
                    (Some(_), Some(_)) => {}
                }
            }
        }

        let item_h = if self.compact { 28.0 } else { 32.0 };
        let pad_x = if self.compact { 8.0 } else { 12.0 };
        let text_size = if self.compact {
            ty.ui_size_sm
        } else {
            ty.ui_size_md
        };

        let enabled_indices: Vec<usize> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| (!self.disabled && !item.disabled).then_some(i))
            .collect();

        let tab_stop_ix = if let Some(s) = valid_sel
            && enabled_indices.contains(&s)
        {
            Some(s)
        } else {
            enabled_indices.first().copied()
        };

        let focus_handles: Vec<Option<FocusHandle>> = (0..len)
            .map(|ix| {
                let item_disabled = self.disabled || self.items[ix].disabled;
                let interactive = !item_disabled && self.on_change.is_some();
                let focusable = self.focusable && interactive;
                focusable.then(|| {
                    let eid = item_element_id(&id, ix);
                    focus::handle(window, cx, &eid).tab_stop(tab_stop_ix == Some(ix))
                })
            })
            .collect();

        let on_change = self.on_change;
        let orientation = self.orientation;
        let ring_color = self.theme.focus_ring();

        let item_elements: Vec<_> = self
            .items
            .into_iter()
            .enumerate()
            .map(|(ix, item)| {
                let item_disabled = self.disabled || item.disabled;
                let selected = ix == self.selected && !self.disabled;
                let interactive = !item_disabled && on_change.is_some();
                let focusable = self.focusable && interactive;
                let fg = if selected { selected_fg } else { c.muted };
                let eid = item_element_id(&id, ix);
                let focus = focus_handles[ix].clone();

                let press_entry = state.borrow().presses[ix];
                let squashing = if !item_disabled
                    && !motion::reduced_motion()
                    && motion::squash_running(press_entry.pressed_at, at)
                {
                    press_entry
                        .last_size
                        .filter(|s| s.width > px(0.0) && s.height > px(0.0))
                } else {
                    None
                };

                let icon_only = item.label.is_empty() && item.icon.is_some();
                let mut el = div()
                    .id(eid.clone())
                    .relative()
                    .occlude()
                    .h(px(item_h))
                    .when(icon_only, |d| d.w(px(item_h)))
                    .when(!icon_only, |d| d.px(px(pad_x)))
                    .when(
                        orientation == ToolbarOrientation::Vertical && !icon_only,
                        |d| d.w_full(),
                    )
                    .flex_shrink()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .rounded_full()
                    .text_color(fg)
                    .when(!self.disabled && item.disabled, |d| {
                        d.opacity(DISABLED_OPACITY)
                    })
                    .when(interactive, |d| d.cursor_pointer())
                    .when(interactive && !selected, |d| {
                        d.hover(move |s| s.bg(hover_bg).text_color(c.text))
                            .active(move |s| s.bg(press_bg))
                    })
                    .when_some(item.icon, |d, ic| d.child(icon(ic, 16.0, fg)))
                    .when(!item.label.is_empty(), |d| {
                        d.child(
                            div()
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(item.label),
                        )
                    });

                if !item_disabled {
                    let st_down = state.clone();
                    el = el.on_mouse_down(MouseButton::Left, move |_, window, _| {
                        st_down.borrow_mut().presses[ix].pressed_at = Some(motion::now());
                        window.refresh();
                    });
                }

                if interactive && let Some(cb) = on_change.clone() {
                    el = el.on_click(move |_, window, cx| cb(ix, window, cx));
                }

                if focusable && enabled_indices.len() > 1 {
                    let enabled = enabled_indices.clone();
                    let handles = focus_handles.clone();
                    let cb_nav = on_change.clone();
                    el = el.on_key_down(move |ev: &KeyDownEvent, window, cx| {
                        let m = ev.keystroke.modifiers;
                        if m.control || m.alt || m.platform || m.function {
                            return;
                        }
                        if let Some(to) =
                            resolve_nav_target(ev.keystroke.key.as_str(), orientation, ix, &enabled)
                        {
                            cx.stop_propagation();
                            if let Some(Some(h)) = handles.get(to) {
                                window.focus(h);
                            }
                            if to != ix
                                && let Some(cb) = &cb_nav
                            {
                                cb(to, window, cx);
                            }
                        }
                    });
                }

                // Measure resting size when not squashing; while squashing, the outer scaled_box
                // keeps the resting slot size so the slime indicator stays aligned.
                if squashing.is_none() {
                    let st_meas = state.clone();
                    el = el.child(
                        canvas(
                            move |bounds, _, _| {
                                let mut st = st_meas.borrow_mut();
                                if let Some(slot) = st.item_bounds.get_mut(ix) {
                                    *slot = Some(bounds);
                                }
                                if let Some(p) = st.presses.get_mut(ix) {
                                    p.last_size = Some(bounds.size);
                                }
                            },
                            |_, (), _, _| {},
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    );
                }

                let wired = focus::wire(el, focus, &eid, item_h / 2.0, ring_color);
                if let Some(sz) = squashing {
                    let st_meas = state.clone();
                    motion::press_squash(wired, sz, press_entry.pressed_at)
                        .child(
                            canvas(
                                move |bounds, _, _| {
                                    if let Some(slot) = st_meas.borrow_mut().item_bounds.get_mut(ix)
                                    {
                                        *slot = Some(bounds);
                                    }
                                },
                                |_, (), _, _| {},
                            )
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                        )
                        .into_any_element()
                } else {
                    wired.into_any_element()
                }
            })
            .collect();

        let slime_state = state;
        let slime_layer = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let at = motion::now();
                let mut st = slime_state.borrow_mut();
                let target_rel = st
                    .last_selected
                    .and_then(|ix| st.item_bounds.get(ix).copied().flatten())
                    .map(|b| Bounds::new(b.origin - bounds.origin, b.size));

                let Some(target) = target_rel else {
                    st.current_rect = None;
                    st.target_rect = None;
                    st.from_rect = None;
                    st.started_at = None;
                    return;
                };

                // If the target item resized/relayouted while keeping the same selection, snap.
                if st.target_rect.is_some_and(|prev_t| prev_t != target) {
                    st.started_at = None;
                    st.from_rect = None;
                }
                st.target_rect = Some(target);

                let rect = if motion::reduced_motion() {
                    st.started_at = None;
                    st.from_rect = None;
                    target
                } else if let (Some(start), Some(from)) = (st.started_at, st.from_rect) {
                    let elapsed_ms = at.saturating_duration_since(start).as_secs_f32() * 1000.0;
                    let total_ms = TOOLBAR_SLIME_DURATION.as_secs_f32() * 1000.0;
                    if elapsed_ms >= total_ms || from == target {
                        st.started_at = None;
                        st.from_rect = None;
                        target
                    } else {
                        motion::request_frame(window);
                        paint_slime_rect(from, target, orientation, elapsed_ms)
                    }
                } else {
                    target
                };

                st.current_rect = Some(rect);
                let on_window = Bounds::new(bounds.origin + rect.origin, rect.size);
                window.paint_quad(fill(on_window, selected_bg).corner_radii(px(Radius::FULL)));
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let root = div()
            .id(id.clone())
            .relative()
            .flex()
            .map(|d| match orientation {
                ToolbarOrientation::Horizontal => d.flex_row().items_center(),
                ToolbarOrientation::Vertical => d.flex_col().items_center(),
            })
            .flex_shrink()
            .min_w(px(0.0))
            .max_w_full()
            .gap(px(2.0))
            .p(px(4.0))
            .rounded_full()
            .bg(track)
            .font_family(ty.ui_family)
            .text_size(px(text_size))
            .font_weight(FontWeight::MEDIUM)
            .when(self.disabled, |d| d.opacity(DISABLED_OPACITY))
            .child(slime_layer)
            .children(item_elements);

        mark(root, BoxKind::Widget, id.to_string(), false)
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
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{self, press};

    #[test]
    fn slime_bounds_forward_backward_stretch_and_settle() {
        let _r = reduced_motion_override(false);
        let from = (0.0, 40.0);
        let to = (80.0, 120.0);

        // At start (<= 0 ms): stays at `from`.
        assert_eq!(slime_bounds_at(from, to, 0.0), from);

        // At lag (80 ms): leading edge (`max`) moved ahead, trailing edge (`min`) still at 0.0 -> stretched!
        let (min_lag, max_lag) = slime_bounds_at(from, to, 80.0);
        assert!(
            (min_lag - 0.0).abs() < 1e-4,
            "trailing still anchored: {min_lag}"
        );
        assert!(max_lag > 40.0, "leading edge advanced: {max_lag}");
        assert!(max_lag - min_lag > 40.0, "pill stretches forward");

        // Mid-flight (180 ms): wider than resting 40 px.
        let (min_mid, max_mid) = slime_bounds_at(from, to, 180.0);
        assert!(
            max_mid - min_mid > 40.0,
            "stretched mid-flight: {min_mid}..{max_mid}"
        );

        // Backward: left edge leads, right edge lags -> also stretches!
        let (bmin, bmax) = slime_bounds_at(to, from, 80.0);
        assert!(bmin < 80.0, "left edge moved left: {bmin}");
        assert!(
            (bmax - 120.0).abs() < 1e-4,
            "right edge still anchored: {bmax}"
        );
        assert!(bmax - bmin > 40.0, "pill stretches backward");

        // At and past duration (420 ms): exact `to`.
        assert_eq!(slime_bounds_at(from, to, 420.0), to);
        assert_eq!(slime_bounds_at(from, to, 600.0), to);
    }

    #[test]
    fn slime_bounds_reduced_motion_snaps() {
        let _r = reduced_motion_override(true);
        let from = (0.0, 40.0);
        let to = (80.0, 120.0);
        assert_eq!(slime_bounds_at(from, to, 0.0), to);
        assert_eq!(slime_bounds_at(from, to, 120.0), to);
        assert_eq!(slime_bounds_at(to, from, 50.0), from);
    }

    struct ToolbarHost {
        selected: usize,
        orientation: ToolbarOrientation,
        disabled: bool,
        disable_middle: bool,
        last_changed: Rc<Cell<Option<usize>>>,
    }

    impl Render for ToolbarHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let hit = self.last_changed.clone();
            let this = cx.entity();
            let items = vec![
                ToolbarItem::new("select", "Select").icon(Icon::Edit),
                ToolbarItem::new("search", "Find")
                    .icon(Icon::Search)
                    .disabled(self.disable_middle),
                ToolbarItem::new("layers", "Layers").icon(Icon::Layers),
            ];
            let tb = Toolbar::new("tb-test", &t, items, self.selected)
                .orientation(self.orientation)
                .disabled(self.disabled)
                .on_change(move |ix, _, cx| {
                    hit.set(Some(ix));
                    this.update(cx, |s, cx| {
                        s.selected = ix;
                        cx.notify();
                    });
                });
            mark(
                div().w(px(460.0)).p(px(16.0)).child(tb),
                BoxKind::Region,
                "stage",
                false,
            )
        }
    }

    #[gpui::test]
    fn click_animates_slime_and_idles_at_rest(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let probe_init = FrameProbe::start();
        let last = Rc::new(Cell::new(None));
        let (view, vcx) = testing::open_window(cx, |_, _| ToolbarHost {
            selected: 0,
            orientation: ToolbarOrientation::Horizontal,
            disabled: false,
            disable_middle: false,
            last_changed: last.clone(),
        });
        probe_init.assert_none("first paint snaps without animation");
        assert_idle(vcx);

        testing::click_id(vcx, "tb-test-2");
        assert_eq!(last.get(), Some(2));
        view.read_with(vcx, |v, _| assert_eq!(v.selected, 2));

        let probe_mid = FrameProbe::start();
        advance(Duration::from_millis(120));
        render_frame(vcx);
        assert!(probe_mid.requested() > 0, "slime animation requests frames");

        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_snaps_immediately_and_idles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let last = Rc::new(Cell::new(None));
        let (_view, vcx) = testing::open_window(cx, |_, _| ToolbarHost {
            selected: 0,
            orientation: ToolbarOrientation::Horizontal,
            disabled: false,
            disable_middle: false,
            last_changed: last.clone(),
        });
        let probe = FrameProbe::start();
        testing::click_id(vcx, "tb-test-2");
        assert_eq!(last.get(), Some(2));
        probe.assert_none("reduced motion requests 0 frames");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn keyboard_navigation_horizontal_and_vertical(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let last = Rc::new(Cell::new(None));
        let (view, vcx) = testing::open_window(cx, |_, _| ToolbarHost {
            selected: 0,
            orientation: ToolbarOrientation::Horizontal,
            disabled: false,
            disable_middle: true,
            last_changed: last.clone(),
        });

        // Clicking disabled middle item does nothing.
        testing::click_id(vcx, "tb-test-1");
        assert_eq!(last.get(), None);

        // Tab -> item 0; Right skips disabled 1 -> 2; Left -> 0; End -> 2; Home -> 0.
        press(vcx, "tab right");
        assert_eq!(last.get(), Some(2));
        view.read_with(vcx, |v, _| assert_eq!(v.selected, 2));

        press(vcx, "left");
        assert_eq!(last.get(), Some(0));
        press(vcx, "end");
        assert_eq!(last.get(), Some(2));
        press(vcx, "home");
        assert_eq!(last.get(), Some(0));

        // Enter & Space activate the focused item.
        last.set(None);
        press(vcx, "enter");
        assert_eq!(last.get(), Some(0));
        last.set(None);
        press(vcx, "space");
        assert_eq!(last.get(), Some(0));

        // Vertical orientation uses Up / Down.
        let last_v = Rc::new(Cell::new(None));
        let (_v2, vcx2) = testing::open_window(cx, |_, _| ToolbarHost {
            selected: 0,
            orientation: ToolbarOrientation::Vertical,
            disabled: false,
            disable_middle: false,
            last_changed: last_v.clone(),
        });
        press(vcx2, "tab down");
        assert_eq!(last_v.get(), Some(1));
        press(vcx2, "down");
        assert_eq!(last_v.get(), Some(2));
        press(vcx2, "up");
        assert_eq!(last_v.get(), Some(1));
    }

    #[gpui::test]
    fn disabled_toolbar_is_inert_and_unfocusable(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let last = Rc::new(Cell::new(None));
        let (view, vcx) = testing::open_window(cx, |_, _| ToolbarHost {
            selected: 0,
            orientation: ToolbarOrientation::Horizontal,
            disabled: true,
            disable_middle: false,
            last_changed: last.clone(),
        });
        testing::click_id(vcx, "tb-test-2");
        assert_eq!(last.get(), None);
        view.read_with(vcx, |v, _| assert_eq!(v.selected, 0));

        press(vcx, "tab right enter");
        assert_eq!(last.get(), None);
    }

    #[gpui::test]
    fn layout_audit_passes_horizontal_and_vertical(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        for orientation in [ToolbarOrientation::Horizontal, ToolbarOrientation::Vertical] {
            let (_view, vcx) = testing::open_window(cx, move |_, _| ToolbarHost {
                selected: 1,
                orientation,
                disabled: false,
                disable_middle: false,
                last_changed: Rc::new(Cell::new(None)),
            });
            let frame = measure(vcx, 480.0, 260.0);
            let mut bad = Vec::new();
            let at = |msg: &str| format!("toolbar ({orientation:?}): {msg}");
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "stage", &["stage"], &mut bad);
            assert!(bad.is_empty(), "layout audit failures:\n{}", bad.join("\n"));
        }
    }
}
