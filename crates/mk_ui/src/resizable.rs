//! `Resizable`, `ResizablePane`, and `SplitDirection`: multi-pane resizable split container with
//! mouse drag, keyboard splitter navigation, and animated pane collapse.
//!
//! Parity notes vs web (`resizable-panel/engine.ts` / `resizable-panel.css`):
//! - Dividers expose an interactive hit zone (`handle_size`, default `8 px`) with a `1 px`
//!   `outline_soft` hairline and centered grip capsule that shift to `accent` on hover, focus, or
//!   active drag.
//! - Pointer dragging updates immediately from the container axis size measured in `prepaint`
//!   without requesting extra frames at rest.
//! - Keyboard navigation follows the WAI-ARIA window splitter model (`ArrowLeft`/`ArrowRight` in
//!   horizontal, `ArrowUp`/`ArrowDown` in vertical, `Home`/`End`, and `Enter`/`Space` to collapse
//!   or expand an adjacent collapsible pane).
//! - Collapsing/expanding animates over `collapse_duration` (default `320 ms`) with
//!   [`ease::SHEET`](mk_theme::motion::ease::SHEET), snaps under [`reduced_motion`](crate::reduced_motion),
//!   and asks for zero animation frames at rest.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Div, ElementId, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, RenderOnce, SharedString, StyleRefinement, Styled, Window, actions,
    canvas, div, prelude::*, px,
};
use mk_theme::Theme;

use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::motion::{Tween, ease};

type ResizeFn = Rc<dyn Fn(Vec<f32>, &mut Window, &mut App) + 'static>;
type CollapseFn = Rc<dyn Fn(usize, bool, &mut Window, &mut App) + 'static>;

const DEFAULT_MIN_RATIO: f32 = 0.15;
const DEFAULT_MAX_RATIO: f32 = 0.85;
const DEFAULT_STEP_RATIO: f32 = 0.05;
const DEFAULT_HANDLE_SIZE: f32 = 8.0;
const DEFAULT_COLLAPSE_MS: u64 = 320;
const COLLAPSED_EPSILON: f32 = 0.001;

actions!(
    mk_resizable,
    [
        /// Moves the focused splitter toward the start (`ArrowLeft` / `ArrowUp`).
        ResizePrev,
        /// Moves the focused splitter toward the end (`ArrowRight` / `ArrowDown`).
        ResizeNext,
        /// Moves the focused splitter to its minimum allowed position (`Home`).
        ResizeMin,
        /// Moves the focused splitter to its maximum allowed position (`End`).
        ResizeMax,
        /// Toggles collapse on an adjacent collapsible pane (`Enter` / `Space`).
        ResizeToggleCollapse,
    ]
);

/// Key context of a focused horizontal [`Resizable`] splitter handle.
pub const CONTEXT_HORIZONTAL: &str = "MkResizableHorizontal";

/// Key context of a focused vertical [`Resizable`] splitter handle.
pub const CONTEXT_VERTICAL: &str = "MkResizableVertical";

struct ResizableKeysReady;
impl gpui::Global for ResizableKeysReady {}

/// Binds keyboard navigation for [`Resizable`] handles (idempotent; called lazily on render).
pub(crate) fn bind_keys(cx: &mut App) {
    use gpui::KeyBinding;
    if cx.has_global::<ResizableKeysReady>() {
        return;
    }
    cx.set_global(ResizableKeysReady);
    let h = Some(CONTEXT_HORIZONTAL);
    let v = Some(CONTEXT_VERTICAL);
    cx.bind_keys([
        KeyBinding::new("left", ResizePrev, h),
        KeyBinding::new("right", ResizeNext, h),
        KeyBinding::new("home", ResizeMin, h),
        KeyBinding::new("end", ResizeMax, h),
        KeyBinding::new("enter", ResizeToggleCollapse, h),
        KeyBinding::new("space", ResizeToggleCollapse, h),
        KeyBinding::new("up", ResizePrev, v),
        KeyBinding::new("down", ResizeNext, v),
        KeyBinding::new("home", ResizeMin, v),
        KeyBinding::new("end", ResizeMax, v),
        KeyBinding::new("enter", ResizeToggleCollapse, v),
        KeyBinding::new("space", ResizeToggleCollapse, v),
    ]);
}

/// Split axis of a [`Resizable`] or [`SplitView`](crate::split_view::SplitView) container.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SplitDirection {
    /// Panes laid out side by side from left to right.
    #[default]
    Horizontal,
    /// Panes stacked from top to bottom.
    Vertical,
}

/// Normalizes `ratios` so they sum to `1.0`, falling back to a uniform split when the sum is
/// non-positive or non-finite.
///
/// ```
/// use mk_ui::resizable::normalize_ratios;
///
/// assert_eq!(normalize_ratios(&[2.0, 6.0]), vec![0.25, 0.75]);
/// assert_eq!(normalize_ratios(&[0.0, 0.0]), vec![0.5, 0.5]);
/// assert!(normalize_ratios(&[]).is_empty());
/// ```
pub fn normalize_ratios(ratios: &[f32]) -> Vec<f32> {
    if ratios.is_empty() {
        return Vec::new();
    }
    let clean: Vec<f32> = ratios
        .iter()
        .map(|&r| if r.is_finite() && r > 0.0 { r } else { 0.0 })
        .collect();
    let sum: f32 = clean.iter().sum();
    if !sum.is_finite() || sum <= 0.0 {
        let uniform = 1.0 / ratios.len() as f32;
        return vec![uniform; ratios.len()];
    }
    clean.into_iter().map(|r| r / sum).collect()
}

/// Adjusts `ratios[handle_ix]` by `delta_ratio` and `ratios[handle_ix + 1]` by the opposite
/// amount, preserving their combined sum while respecting `mins` and `maxs` for both panes.
///
/// ```
/// use mk_ui::resizable::clamp_pane_ratios;
///
/// let next = clamp_pane_ratios(&[0.5, 0.5], 0, 0.5, &[0.2, 0.2], &[0.8, 0.8]);
/// assert!((next[0] - 0.8).abs() < 1e-6);
/// assert!((next[1] - 0.2).abs() < 1e-6);
/// ```
pub fn clamp_pane_ratios(
    ratios: &[f32],
    handle_ix: usize,
    delta_ratio: f32,
    mins: &[f32],
    maxs: &[f32],
) -> Vec<f32> {
    let mut out = normalize_ratios(ratios);
    if handle_ix + 1 >= out.len() || !delta_ratio.is_finite() {
        return out;
    }
    let a = out[handle_ix];
    let b = out[handle_ix + 1];
    let pair = a + b;
    let min_a = mins.get(handle_ix).copied().unwrap_or(0.0).clamp(0.0, 1.0);
    let max_a = maxs
        .get(handle_ix)
        .copied()
        .unwrap_or(1.0)
        .clamp(min_a, 1.0);
    let min_b = mins
        .get(handle_ix + 1)
        .copied()
        .unwrap_or(0.0)
        .clamp(0.0, 1.0);
    let max_b = maxs
        .get(handle_ix + 1)
        .copied()
        .unwrap_or(1.0)
        .clamp(min_b, 1.0);

    let low = min_a.max(pair - max_b);
    let high = max_a.min(pair - min_b);
    let next_a = if low <= high {
        (a + delta_ratio).clamp(low, high)
    } else {
        ((low + high) * 0.5).clamp(0.0, pair)
    };
    let next_b = (pair - next_a).max(0.0);
    out[handle_ix] = next_a;
    out[handle_ix + 1] = next_b;
    out
}

fn fit_ratios(ratios: &[f32], count: usize) -> Vec<f32> {
    if count == 0 {
        return Vec::new();
    }
    if ratios.len() == count {
        return normalize_ratios(ratios);
    }
    if ratios.len() > count {
        return normalize_ratios(&ratios[..count]);
    }
    let mut buf = Vec::with_capacity(count);
    let mut sum = 0.0_f32;
    for &r in ratios {
        let v = if r.is_finite() && r > 0.0 { r } else { 0.0 };
        sum += v;
        buf.push(v);
    }
    let missing = (count - ratios.len()) as f32;
    let fill = if sum < 1.0 {
        (1.0 - sum) / missing
    } else {
        1.0 / count as f32
    };
    buf.resize(count, fill);
    normalize_ratios(&buf)
}

fn effective_ratios(base: &[f32], open_factors: &[f32]) -> Vec<f32> {
    let n = base.len();
    let mut eff: Vec<f32> = base
        .iter()
        .zip(open_factors.iter())
        .map(|(&r, &f)| r * f.clamp(0.0, 1.0))
        .collect();
    for i in 0..n {
        let freed = (base[i] - eff[i]).max(0.0);
        if freed <= 0.0 {
            continue;
        }
        let target = (i + 1..n)
            .chain((0..i).rev())
            .find(|&j| open_factors[j] >= 0.999)
            .or_else(|| {
                (i + 1..n)
                    .chain((0..i).rev())
                    .find(|&j| open_factors[j] > 0.0)
            });
        if let Some(j) = target {
            eff[j] += freed;
        }
    }
    eff
}

/// Configuration and content of one pane inside [`Resizable`].
pub struct ResizablePane {
    content: AnyElement,
    min_ratio: f32,
    max_ratio: f32,
    collapsible: bool,
    collapsed: bool,
}

impl ResizablePane {
    /// Creates a pane wrapping `content` with `min_ratio = 0.15` and `max_ratio = 0.85`.
    pub fn new(content: impl IntoElement) -> Self {
        Self {
            content: content.into_any_element(),
            min_ratio: DEFAULT_MIN_RATIO,
            max_ratio: DEFAULT_MAX_RATIO,
            collapsible: false,
            collapsed: false,
        }
    }

    /// Minimum share (`0.0..=1.0`, default `0.15`) this pane can be resized to.
    pub fn min_ratio(mut self, min: f32) -> Self {
        let clean = if min.is_finite() {
            min.clamp(0.0, 1.0)
        } else {
            DEFAULT_MIN_RATIO
        };
        self.min_ratio = clean;
        if self.max_ratio < clean {
            self.max_ratio = clean;
        }
        self
    }

    /// Maximum share (`0.0..=1.0`, default `0.85`) this pane can be resized to.
    pub fn max_ratio(mut self, max: f32) -> Self {
        let clean = if max.is_finite() {
            max.clamp(self.min_ratio, 1.0)
        } else {
            DEFAULT_MAX_RATIO.max(self.min_ratio)
        };
        self.max_ratio = clean;
        self
    }

    /// Whether an adjacent splitter handle can collapse/expand this pane (default `false`).
    pub fn collapsible(mut self, collapsible: bool) -> Self {
        self.collapsible = collapsible;
        self
    }

    /// Whether the pane is currently collapsed (`false` by default).
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }
}

#[derive(Clone)]
struct DragState {
    handle_ix: usize,
    origin_px: f32,
    start_ratios: Vec<f32>,
    available_px: f32,
}

struct PaneMotion {
    last_collapsed: bool,
    open_tween: Tween<f32>,
}

struct ResizableState {
    drag: Option<DragState>,
    available_px: f32,
    panes: Vec<PaneMotion>,
}

/// Multi-pane resizable container with interactive splitters and animated collapse.
///
/// ```ignore
/// Resizable::new("workspace", &theme, ratios)
///     .pane(ResizablePane::new("Sidebar").min_ratio(0.15).collapsible(true))
///     .pane(ResizablePane::new("Editor").min_ratio(0.30))
///     .on_resize(|next, _, cx| { /* store next */ })
/// ```
#[derive(IntoElement)]
pub struct Resizable {
    id: ElementId,
    theme: Theme,
    direction: SplitDirection,
    ratios: Vec<f32>,
    panes: Vec<ResizablePane>,
    handle_size: Pixels,
    step_ratio: f32,
    collapse_duration: Duration,
    focusable: bool,
    handle_ids: Vec<(usize, ElementId)>,
    on_resize: Option<ResizeFn>,
    on_collapse: Option<CollapseFn>,
    base: Div,
}

impl Resizable {
    /// Creates a horizontal `Resizable` container with initial `ratios`.
    pub fn new(id: impl Into<ElementId>, theme: &Theme, ratios: Vec<f32>) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            direction: SplitDirection::default(),
            ratios,
            panes: Vec::new(),
            handle_size: px(DEFAULT_HANDLE_SIZE),
            step_ratio: DEFAULT_STEP_RATIO,
            collapse_duration: Duration::from_millis(DEFAULT_COLLAPSE_MS),
            focusable: true,
            handle_ids: Vec::new(),
            on_resize: None,
            on_collapse: None,
            base: div()
                .w_full()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .overflow_hidden(),
        }
    }

    /// Sets the split axis (`Horizontal` or `Vertical`).
    pub fn direction(mut self, direction: SplitDirection) -> Self {
        self.direction = direction;
        self
    }

    /// Appends one [`ResizablePane`].
    pub fn pane(mut self, pane: ResizablePane) -> Self {
        self.panes.push(pane);
        self
    }

    /// Appends multiple [`ResizablePane`]s.
    pub fn panes(mut self, panes: impl IntoIterator<Item = ResizablePane>) -> Self {
        self.panes.extend(panes);
        self
    }

    /// Interactive hit thickness of each splitter handle (default `8 px`).
    pub fn handle_size(mut self, size: Pixels) -> Self {
        self.handle_size = if f32::from(size) >= 1.0 {
            size
        } else {
            px(1.0)
        };
        self
    }

    /// Ratio step moved per keyboard arrow key press (default `0.05`).
    pub fn step_ratio(mut self, step: f32) -> Self {
        if step.is_finite() && step > 0.0 {
            self.step_ratio = step.clamp(0.005, 0.5);
        }
        self
    }

    /// Duration of the collapse/expand animation on [`ease::SHEET`] (default `320 ms`).
    pub fn collapse_duration(mut self, duration: Duration) -> Self {
        self.collapse_duration = duration;
        self
    }

    /// Whether splitter handles participate in keyboard `Tab` focus (default `true`).
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Overrides the [`ElementId`] of splitter handle `ix` (used for targeted focus rings).
    pub fn handle_id(mut self, ix: usize, id: impl Into<ElementId>) -> Self {
        let id = id.into();
        if let Some(entry) = self.handle_ids.iter_mut().find(|(i, _)| *i == ix) {
            entry.1 = id;
        } else {
            self.handle_ids.push((ix, id));
        }
        self
    }

    /// Called whenever ratios change via pointer drag or keyboard navigation.
    pub fn on_resize(mut self, f: impl Fn(Vec<f32>, &mut Window, &mut App) + 'static) -> Self {
        self.on_resize = Some(Rc::new(f));
        self
    }

    /// Called when an adjacent collapsible pane is toggled via `Enter`, `Space`, or double-click.
    pub fn on_collapse(mut self, f: impl Fn(usize, bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_collapse = Some(Rc::new(f));
        self
    }

    fn resolved_handle_id(&self, ix: usize) -> ElementId {
        if let Some((_, custom)) = self.handle_ids.iter().find(|(i, _)| *i == ix) {
            return custom.clone();
        }
        ElementId::Name(format!("{}-handle-{ix}", self.id).into())
    }
}

impl Styled for Resizable {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

fn ratios_differ(a: &[f32], b: &[f32]) -> bool {
    a.len() != b.len() || a.iter().zip(b.iter()).any(|(x, y)| (x - y).abs() > 1e-5)
}

#[allow(clippy::too_many_arguments)]
fn build_handle(
    handle_id: ElementId,
    handle_ix: usize,
    theme: &Theme,
    is_horizontal: bool,
    handle_size: Pixels,
    step_ratio: f32,
    focusable: bool,
    is_dragging: bool,
    pair_collapsed: bool,
    collapse_target: Option<(usize, bool)>,
    base_ratios: &[f32],
    mins: &[f32],
    maxs: &[f32],
    state_entity: &gpui::Entity<ResizableState>,
    on_resize: Option<&ResizeFn>,
    on_collapse: Option<&CollapseFn>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let c = theme.colors;
    let ring = theme.focus_ring();
    let hs = f32::from(handle_size);
    let focus = focusable.then(|| focus::handle(window, cx, &handle_id));
    let is_focused = focus.as_ref().is_some_and(|h| h.is_focused(window));
    let active = is_dragging || is_focused;

    let group_name: SharedString = format!("mk-rs-h-{handle_id}").into();
    let line_color = if active { c.accent } else { c.outline_soft };
    let grip_color = if active { c.accent } else { c.outline };
    let line_thickness = if active { 2.0 } else { 1.0 };
    let grip_long = if is_dragging { 32.0 } else { 24.0 };
    let grip_short = 4.0_f32.min((hs - 2.0).max(2.0));

    let line = if is_horizontal {
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px((hs - line_thickness) * 0.5))
            .w(px(line_thickness))
            .bg(line_color)
            .group_hover(group_name.clone(), move |s| s.bg(c.accent).w(px(2.0)))
    } else {
        div()
            .absolute()
            .left_0()
            .right_0()
            .top(px((hs - line_thickness) * 0.5))
            .h(px(line_thickness))
            .bg(line_color)
            .group_hover(group_name.clone(), move |s| s.bg(c.accent).h(px(2.0)))
    };

    let grip = if is_horizontal {
        div()
            .w(px(grip_short))
            .h(px(grip_long))
            .rounded_full()
            .bg(grip_color)
            .group_hover(group_name.clone(), move |s| s.bg(c.accent).h(px(30.0)))
    } else {
        div()
            .w(px(grip_long))
            .h(px(grip_short))
            .rounded_full()
            .bg(grip_color)
            .group_hover(group_name.clone(), move |s| s.bg(c.accent).w(px(30.0)))
    };

    let mut el = div()
        .id(handle_id.clone())
        .group(group_name)
        .occlude()
        .flex_none()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .when(is_horizontal, |d| {
            d.w(handle_size).h_full().cursor_col_resize()
        })
        .when(!is_horizontal, |d| {
            d.h(handle_size).w_full().cursor_row_resize()
        })
        .child(line)
        .child(grip);

    if !pair_collapsed {
        let ctx_name = if is_horizontal {
            CONTEXT_HORIZONTAL
        } else {
            CONTEXT_VERTICAL
        };
        el = el.key_context(ctx_name);

        let emit_delta = |delta: f32| {
            let base = base_ratios.to_vec();
            let mins_v = mins.to_vec();
            let maxs_v = maxs.to_vec();
            let cb = on_resize.cloned();
            move |window: &mut Window, cx: &mut App| {
                let next = clamp_pane_ratios(&base, handle_ix, delta, &mins_v, &maxs_v);
                if ratios_differ(&base, &next)
                    && let Some(f) = &cb
                {
                    f(next, window, cx);
                }
            }
        };

        let on_prev = emit_delta(-step_ratio);
        let on_next = emit_delta(step_ratio);
        let on_min = emit_delta(-1.0);
        let on_max = emit_delta(1.0);

        el = el
            .on_action(move |_: &ResizePrev, w, cx| on_prev(w, cx))
            .on_action(move |_: &ResizeNext, w, cx| on_next(w, cx))
            .on_action(move |_: &ResizeMin, w, cx| on_min(w, cx))
            .on_action(move |_: &ResizeMax, w, cx| on_max(w, cx));
    } else if collapse_target.is_some() {
        let ctx_name = if is_horizontal {
            CONTEXT_HORIZONTAL
        } else {
            CONTEXT_VERTICAL
        };
        el = el.key_context(ctx_name);
    }

    if let Some((target_ix, next_collapsed)) = collapse_target
        && let Some(cb) = on_collapse.cloned()
    {
        el = el.on_action(move |_: &ResizeToggleCollapse, window, cx| {
            cb(target_ix, next_collapsed, window, cx);
        });
    }

    let st_down = state_entity.clone();
    let start_ratios = base_ratios.to_vec();
    let on_col_dbl = on_collapse.cloned();
    el = el.on_mouse_down(MouseButton::Left, move |ev, window, cx| {
        if ev.click_count >= 2 {
            if let (Some((target_ix, next_collapsed)), Some(cb)) = (collapse_target, &on_col_dbl) {
                cb(target_ix, next_collapsed, window, cx);
            }
            return;
        }
        if pair_collapsed {
            return;
        }
        let origin_px = if is_horizontal {
            f32::from(ev.position.x)
        } else {
            f32::from(ev.position.y)
        };
        st_down.update(cx, |s, _| {
            if s.available_px > 0.0 {
                s.drag = Some(DragState {
                    handle_ix,
                    origin_px,
                    start_ratios: start_ratios.clone(),
                    available_px: s.available_px,
                });
            }
        });
        window.refresh();
    });

    let probe_id = handle_id.to_string();
    let wired = focus::wire(el, focus, &handle_id, 4.0, ring);
    layout_probe::mark(wired, BoxKind::Widget, probe_id, false).into_any_element()
}

impl RenderOnce for Resizable {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        bind_keys(cx);

        let n = self.panes.len();
        if n == 0 {
            return self.base.flex();
        }

        let is_horizontal = self.direction == SplitDirection::Horizontal;
        let base_ratios = fit_ratios(&self.ratios, n);
        let mins: Vec<f32> = self.panes.iter().map(|p| p.min_ratio).collect();
        let maxs: Vec<f32> = self.panes.iter().map(|p| p.max_ratio).collect();
        let collapsible: Vec<bool> = self.panes.iter().map(|p| p.collapsible).collect();
        let collapsed: Vec<bool> = self.panes.iter().map(|p| p.collapsed).collect();

        let state_key = ElementId::NamedChild(
            Box::new(self.id.clone()),
            SharedString::new_static("mk-resizable-state"),
        );
        let state_entity = window.use_keyed_state(state_key, cx, |_, _| ResizableState {
            drag: None,
            available_px: 0.0,
            panes: Vec::new(),
        });

        let (open_factors, active_drag_handle, available_px) = state_entity.update(cx, |st, _| {
            if st.panes.len() < n {
                for c in collapsed.iter().skip(st.panes.len()) {
                    st.panes.push(PaneMotion {
                        last_collapsed: *c,
                        open_tween: Tween::new(if *c { 0.0 } else { 1.0 }),
                    });
                }
            }
            st.panes.truncate(n);

            let mut factors = Vec::with_capacity(n);
            for (pm, &c) in st.panes.iter_mut().zip(collapsed.iter()) {
                if pm.last_collapsed != c {
                    pm.last_collapsed = c;
                    pm.open_tween.to(
                        if c { 0.0 } else { 1.0 },
                        self.collapse_duration,
                        ease::SHEET,
                    );
                }
                factors.push(pm.open_tween.tick(window));
            }
            (
                factors,
                st.drag.as_ref().map(|d| d.handle_ix),
                st.available_px,
            )
        });

        let eff = effective_ratios(&base_ratios, &open_factors);
        let handle_count = n.saturating_sub(1);
        let total_handles_px = f32::from(self.handle_size) * (handle_count as f32);

        let st_measure = state_entity.clone();
        let st_events = state_entity.clone();
        let on_resize_drag = self.on_resize.clone();
        let mins_drag = mins.clone();
        let maxs_drag = maxs.clone();

        let probe_canvas = canvas(
            move |bounds, _, cx| {
                let axis = if is_horizontal {
                    f32::from(bounds.size.width)
                } else {
                    f32::from(bounds.size.height)
                };
                let avail = (axis - total_handles_px).max(1.0);
                st_measure.update(cx, |s, _| {
                    s.available_px = avail;
                });
            },
            move |_, (), window, _| {
                let st_move = st_events.clone();
                let on_resize_move = on_resize_drag.clone();
                let mins_move = mins_drag.clone();
                let maxs_move = maxs_drag.clone();
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                    if phase != gpui::DispatchPhase::Capture {
                        return;
                    }
                    let drag_opt = st_move.read(cx).drag.clone();
                    let Some(drag) = drag_opt else {
                        return;
                    };
                    if drag.available_px <= 0.0 {
                        return;
                    }
                    let pos = if is_horizontal {
                        f32::from(ev.position.x)
                    } else {
                        f32::from(ev.position.y)
                    };
                    let delta_ratio = (pos - drag.origin_px) / drag.available_px;
                    let next = clamp_pane_ratios(
                        &drag.start_ratios,
                        drag.handle_ix,
                        delta_ratio,
                        &mins_move,
                        &maxs_move,
                    );
                    if let Some(f) = &on_resize_move {
                        f(next, window, cx);
                    }
                });
                let st_up = st_events;
                window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                    if phase == gpui::DispatchPhase::Capture && ev.button == MouseButton::Left {
                        let was_dragging = st_up.update(cx, |s, _| s.drag.take().is_some());
                        if was_dragging {
                            window.refresh();
                        }
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let root_id_str = self.id.to_string();
        let handle_ids: Vec<ElementId> = (0..handle_count)
            .map(|i| self.resolved_handle_id(i))
            .collect();

        let mut children: Vec<AnyElement> = Vec::with_capacity(n + handle_count + 1);
        for (i, pane) in self.panes.into_iter().enumerate() {
            let open_f = open_factors[i];
            let is_collapsed_rest = pane.collapsed && open_f <= COLLAPSED_EPSILON;
            if is_collapsed_rest {
                children.push(
                    div()
                        .flex_none()
                        .w(px(0.0))
                        .h(px(0.0))
                        .overflow_hidden()
                        .into_any_element(),
                );
            } else {
                let mut pane_div = div().min_w(px(0.0)).min_h(px(0.0)).overflow_hidden();
                pane_div.style().flex_grow = Some(eff[i]);
                pane_div.style().flex_shrink = Some(1.0);
                pane_div.style().flex_basis = Some(px(0.0).into());
                if open_f < 0.999 {
                    pane_div = pane_div.opacity(open_f);
                }
                if open_f < 0.999 && available_px > 0.0 {
                    let expanded_px = (available_px * base_ratios[i]).max(1.0);
                    let inner = if is_horizontal {
                        div().size_full().min_w(px(expanded_px)).child(pane.content)
                    } else {
                        div().size_full().min_h(px(expanded_px)).child(pane.content)
                    };
                    pane_div = pane_div.child(inner);
                } else {
                    pane_div = pane_div.child(div().size_full().child(pane.content));
                }
                let marked = layout_probe::mark(
                    pane_div,
                    BoxKind::Region,
                    format!("{root_id_str}-pane-{i}"),
                    false,
                );
                children.push(marked.into_any_element());
            }

            if i < handle_count {
                let collapse_target = if collapsible[i] {
                    Some((i, !collapsed[i]))
                } else if collapsible[i + 1] {
                    Some((i + 1, !collapsed[i + 1]))
                } else {
                    None
                };
                let pair_collapsed = collapsed[i] || collapsed[i + 1];
                let handle = build_handle(
                    handle_ids[i].clone(),
                    i,
                    &self.theme,
                    is_horizontal,
                    self.handle_size,
                    self.step_ratio,
                    self.focusable,
                    active_drag_handle == Some(i),
                    pair_collapsed,
                    collapse_target,
                    &base_ratios,
                    &mins,
                    &maxs,
                    &state_entity,
                    self.on_resize.as_ref(),
                    self.on_collapse.as_ref(),
                    window,
                    cx,
                );
                children.push(handle);
            }
        }

        let root = self
            .base
            .relative()
            .flex()
            .when(is_horizontal, |d| d.flex_row())
            .when(!is_horizontal, |d| d.flex_col())
            .children(children)
            .child(probe_canvas);

        layout_probe::mark(root, BoxKind::Region, root_id_str, false)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use gpui::{
        Context, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Render,
        TestAppContext, Window, div, point, px,
    };
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::{assert_idle, freeze_clock, reduced_motion_override, settle};
    use crate::testing;

    #[test]
    fn normalize_ratios_handles_positive_zero_negative_and_empty() {
        assert!(normalize_ratios(&[]).is_empty());
        let eq = normalize_ratios(&[0.0, 0.0, 0.0]);
        assert_eq!(eq.len(), 3);
        assert!((eq[0] - 1.0 / 3.0).abs() < 1e-6);

        let neg = normalize_ratios(&[-1.0, f32::NAN]);
        assert_eq!(neg, vec![0.5, 0.5]);

        let scaled = normalize_ratios(&[20.0, 30.0, 50.0]);
        assert!((scaled[0] - 0.2).abs() < 1e-6);
        assert!((scaled[1] - 0.3).abs() < 1e-6);
        assert!((scaled[2] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn clamp_pane_ratios_preserves_pair_sum_and_respects_bounds() {
        let mins = [0.15, 0.15, 0.15];
        let maxs = [0.75, 0.70, 0.85];
        let base = [0.3, 0.4, 0.3];

        // Increase handle 0 past max_a (0.75) and min_b (0.15): pair sum = 0.7, max_a_allowed = 0.55.
        let r1 = clamp_pane_ratios(&base, 0, 0.5, &mins, &maxs);
        assert!((r1[0] - 0.55).abs() < 1e-6);
        assert!((r1[1] - 0.15).abs() < 1e-6);
        assert!((r1[2] - 0.30).abs() < 1e-6);
        assert!((r1.iter().sum::<f32>() - 1.0).abs() < 1e-6);

        // Decrease handle 0 past min_a (0.15) and max_b (0.70): pair sum = 0.7, min_a_allowed = 0.15.
        let r2 = clamp_pane_ratios(&base, 0, -0.5, &mins, &maxs);
        assert!((r2[0] - 0.15).abs() < 1e-6);
        assert!((r2[1] - 0.55).abs() < 1e-6);
        assert!((r2[2] - 0.30).abs() < 1e-6);

        // Handle 1 when max_b=0.85 doesn't constrain before min_a=0.15 (pair sum 0.7 -> b max 0.55).
        let r3 = clamp_pane_ratios(&base, 1, -0.1, &mins, &maxs);
        assert!((r3[0] - 0.3).abs() < 1e-6);
        assert!((r3[1] - 0.3).abs() < 1e-6);
        assert!((r3[2] - 0.4).abs() < 1e-6);
    }

    struct ResizableHost {
        direction: SplitDirection,
        ratios: Vec<f32>,
        collapsed0: bool,
        collapsible0: bool,
        last_ratios: Rc<RefCell<Vec<f32>>>,
        last_collapse: Rc<Cell<Option<(usize, bool)>>>,
    }

    impl Render for ResizableHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let this_r = cx.entity();
            let this_c = cx.entity();
            let lr = self.last_ratios.clone();
            let lc = self.last_collapse.clone();
            let root = div().w(px(600.0)).h(px(260.0)).p(px(16.0)).child(
                Resizable::new("rs-test", &t, self.ratios.clone())
                    .direction(self.direction)
                    .h_full()
                    .step_ratio(0.05)
                    .pane(
                        ResizablePane::new(div().p(px(8.0)).child("Panel uno"))
                            .min_ratio(0.15)
                            .max_ratio(0.85)
                            .collapsible(self.collapsible0)
                            .collapsed(self.collapsed0),
                    )
                    .pane(
                        ResizablePane::new(div().p(px(8.0)).child("Panel dos"))
                            .min_ratio(0.15)
                            .max_ratio(0.85),
                    )
                    .on_resize(move |next, _, cx| {
                        *lr.borrow_mut() = next.clone();
                        this_r.update(cx, |h, cx| {
                            h.ratios = next;
                            cx.notify();
                        });
                    })
                    .on_collapse(move |ix, shut, _, cx| {
                        lc.set(Some((ix, shut)));
                        this_c.update(cx, |h, cx| {
                            h.collapsed0 = shut;
                            cx.notify();
                        });
                    }),
            );
            mark(root, BoxKind::Region, "root", false)
        }
    }

    #[gpui::test]
    fn keyboard_arrows_home_end_and_enter_collapse(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let last_ratios = Rc::new(RefCell::new(Vec::new()));
        let last_collapse = Rc::new(Cell::new(None));
        let (_h, vcx) = testing::open_window(cx, |_, _| ResizableHost {
            direction: SplitDirection::Horizontal,
            ratios: vec![0.4, 0.6],
            collapsed0: false,
            collapsible0: true,
            last_ratios: last_ratios.clone(),
            last_collapse: last_collapse.clone(),
        });
        assert_idle(vcx);

        testing::press(vcx, "tab right");
        let r = last_ratios.borrow().clone();
        assert!((r[0] - 0.45).abs() < 1e-5, "got {r:?}");
        assert!((r[1] - 0.55).abs() < 1e-5, "got {r:?}");

        testing::press(vcx, "left");
        let r = last_ratios.borrow().clone();
        assert!((r[0] - 0.40).abs() < 1e-5, "got {r:?}");

        testing::press(vcx, "home");
        let r = last_ratios.borrow().clone();
        assert!((r[0] - 0.15).abs() < 1e-5, "home clamps to min: {r:?}");

        testing::press(vcx, "end");
        let r = last_ratios.borrow().clone();
        assert!((r[0] - 0.85).abs() < 1e-5, "end clamps to max: {r:?}");

        testing::press(vcx, "enter");
        assert_eq!(last_collapse.get(), Some((0, true)));
        settle(vcx);
        assert_idle(vcx);

        testing::press(vcx, "space");
        assert_eq!(last_collapse.get(), Some((0, false)));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn vertical_keyboard_and_reduced_motion_collapse(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _reduced = reduced_motion_override(true);
        let last_ratios = Rc::new(RefCell::new(Vec::new()));
        let last_collapse = Rc::new(Cell::new(None));
        let (_h, vcx) = testing::open_window(cx, |_, _| ResizableHost {
            direction: SplitDirection::Vertical,
            ratios: vec![0.5, 0.5],
            collapsed0: false,
            collapsible0: true,
            last_ratios: last_ratios.clone(),
            last_collapse: last_collapse.clone(),
        });
        assert_idle(vcx);

        testing::press(vcx, "tab down");
        let r = last_ratios.borrow().clone();
        assert!(
            (r[0] - 0.55).abs() < 1e-5,
            "vertical down increases top: {r:?}"
        );

        testing::press(vcx, "up");
        let r = last_ratios.borrow().clone();
        assert!(
            (r[0] - 0.50).abs() < 1e-5,
            "vertical up decreases top: {r:?}"
        );

        // Collapse under reduced motion settles in 0 extra frames.
        testing::press(vcx, "enter");
        assert_eq!(last_collapse.get(), Some((0, true)));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn pointer_drag_updates_ratios_immediately_and_settles(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let last_ratios = Rc::new(RefCell::new(Vec::new()));
        let last_collapse = Rc::new(Cell::new(None));
        let (_h, vcx) = testing::open_window(cx, |_, _| ResizableHost {
            direction: SplitDirection::Horizontal,
            ratios: vec![0.5, 0.5],
            collapsed0: false,
            collapsible0: true,
            last_ratios: last_ratios.clone(),
            last_collapse: last_collapse.clone(),
        });
        assert_idle(vcx);

        let hb = testing::bounds_of(vcx, "rs-test-handle-0").expect("handle bounds");
        let start = hb.center();
        vcx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: start,
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        });
        vcx.simulate_event(MouseMoveEvent {
            position: point(start.x + px(56.0), start.y),
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::none(),
        });
        vcx.run_until_parked();
        let r = last_ratios.borrow().clone();
        assert!(
            r.len() == 2 && r[0] > 0.55,
            "expected drag move > 0.55, got {r:?}"
        );

        vcx.simulate_event(MouseUpEvent {
            button: MouseButton::Left,
            position: point(start.x + px(56.0), start.y),
            modifiers: Modifiers::none(),
            click_count: 1,
        });
        vcx.run_until_parked();
        assert_idle(vcx);
    }

    #[gpui::test]
    fn resizable_layout_audit(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let last_ratios = Rc::new(RefCell::new(Vec::new()));
        let last_collapse = Rc::new(Cell::new(None));
        let (_h, vcx) = testing::open_window(cx, |_, _| ResizableHost {
            direction: SplitDirection::Horizontal,
            ratios: vec![0.35, 0.65],
            collapsed0: false,
            collapsible0: true,
            last_ratios,
            last_collapse,
        });

        let frame = measure(vcx, 640.0, 320.0);
        let mut bad = Vec::new();
        let at = |what: &str| what.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "layout audit failed: {bad:?}");
        assert_idle(vcx);

        // Collapse pane 0 via Enter, settle, and re-run layout audit.
        testing::press(vcx, "tab enter");
        settle(vcx);
        let frame2 = measure(vcx, 640.0, 320.0);
        let mut bad2 = Vec::new();
        check_texts(&at, &frame2.texts, true, &mut bad2);
        audit_scene(&at, &frame2, "root", &["root"], &mut bad2);
        assert!(bad2.is_empty(), "collapsed layout audit failed: {bad2:?}");
        assert_idle(vcx);
    }
}
