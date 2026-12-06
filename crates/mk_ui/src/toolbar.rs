//! `Toolbar`: an inverted high-contrast rail of tools with a slime selection blob and gliding tip
//! (web `toolbar.css` + `toolbar/engine.ts`).
//!
//! Stateless: the caller owns the selected index and re-renders from `on_change`.
//! - When all items have icons (and `.show_labels(true)` is not set), tools render as circular
//!   icon buttons (`44 px` / `36 px` compact) whose icon scales `1.1x` over `350 ms ease::SWATCH`
//!   on hover, with labels shown in a floating gliding tooltip pill (`280 ms ease::POP` enter,
//!   `320 ms ease::SWATCH` tool-to-tool glide, `180 ms ease::CLOSE` exit).
//! - When `selected` moves, the slime blob stretches in 3 stages matching `toolbar/engine.ts`:
//!   leading edge reaches destination in `200 ms` while the cross-axis squeezes to `0.84`, trailing
//!   edge catches up from `160 ms` over `420 ms` (`ease::SWATCH`), and the cross-axis relaxes
//!   elastically from `180..680 ms`. Re-clicking the active item squishes the blob (`550 ms`).
//! - First paint snaps, resize snaps, reduced motion snaps, and `0` frames are requested at rest
//!   (`motion::testing::assert_idle`).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Corner, ElementId, FocusHandle, FontWeight, IntoElement, KeyDownEvent,
    MouseButton, Pixels, Point, RenderOnce, SharedString, Size, Window, anchored, canvas, deferred,
    div, fill, point, prelude::*, px, size,
};
use mk_icons::{Icon, icon};
use mk_theme::{Radius, Theme, motion::ease};

use crate::elevation;
use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{self, DISABLED_OPACITY, Interaction, Lerp, Tween, state_layer};

type IndexFn = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

/// Total duration of the 3-stage elastic slime transition between toolbar items (`680 ms`).
pub const TOOLBAR_SLIME_DURATION: Duration = Duration::from_millis(680);

/// Delay before the trailing edge starts catching up to the leading edge (`160 ms`).
pub const TOOLBAR_SLIME_LAG: Duration = Duration::from_millis(160);

/// Duration of the blob squish bounce when re-clicking the active item (`550 ms`).
pub const TOOLBAR_SQUISH_DURATION: Duration = Duration::from_millis(550);

const SLIME_LEAD_MS: f32 = 200.0;
const SLIME_TRAIL_DELAY_MS: f32 = 160.0;
const SLIME_TRAIL_DUR_MS: f32 = 420.0;
const SLIME_SQUEEZE_MS: f32 = 180.0;
const SLIME_RELAX_DUR_MS: f32 = 500.0;
const ICON_HOVER_DURATION: Duration = Duration::from_millis(350);
const TIP_ENTER_DURATION: Duration = Duration::from_millis(280);
const TIP_GLIDE_DURATION: Duration = Duration::from_millis(320);
const TIP_EXIT_DURATION: Duration = Duration::from_millis(180);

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

    /// Adds a leading icon to the item.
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

/// GSAP `elastic.out(amplitude, period)` at `t` (`0..=1`): the shared exact curve of
/// `motion::elastic_out`. Overshoots and rings around 1 before settling.
pub(crate) fn elastic_out(amplitude: f32, period: f32, t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    crate::motion::elastic_out(amplitude, period).solve(t)
}

/// Computes the `(min, max)` coordinates along the toolbar axis during a 3-stage slime
/// transition from `from` to `to` at `elapsed_ms`.
///
/// When moving forward (`to.0 > from.0`), the leading edge (`max`) advances over `200 ms`
/// (`power2.in`) while the trailing edge (`min`) waits `TOOLBAR_SLIME_LAG` (`160 ms`) before
/// catching up over `420 ms` (`ease::SWATCH`), stretching the blob before settling by `580 ms`
/// (with elastic cross-axis relax completing at `TOOLBAR_SLIME_DURATION` = `680 ms`).
///
/// Under [`motion::reduced_motion()`] or once `elapsed_ms >= TOOLBAR_SLIME_DURATION`, returns `to`
/// unchanged.
///
/// ```
/// use mk_ui::toolbar::{TOOLBAR_SLIME_DURATION, slime_bounds_at};
///
/// assert_eq!(slime_bounds_at((0.0, 40.0), (80.0, 120.0), 0.0), (0.0, 40.0));
/// let (min, max) = slime_bounds_at((0.0, 40.0), (80.0, 120.0), 180.0);
/// assert!(max - min > 40.0);
/// assert_eq!(
///     slime_bounds_at((0.0, 40.0), (80.0, 120.0), TOOLBAR_SLIME_DURATION.as_secs_f32() * 1000.0),
///     (80.0, 120.0)
/// );
/// ```
pub fn slime_bounds_at(from: (f32, f32), to: (f32, f32), elapsed_ms: f32) -> (f32, f32) {
    let total_ms = TOOLBAR_SLIME_DURATION.as_secs_f32() * 1000.0;

    if motion::reduced_motion()
        || elapsed_ms >= total_ms
        || ((from.0 - to.0).abs() < f32::EPSILON && (from.1 - to.1).abs() < f32::EPSILON)
    {
        return to;
    }
    if elapsed_ms <= 0.0 {
        return from;
    }

    let lead_t = (elapsed_ms / SLIME_LEAD_MS).clamp(0.0, 1.0);
    let trail_t = ((elapsed_ms - SLIME_TRAIL_DELAY_MS) / SLIME_TRAIL_DUR_MS).clamp(0.0, 1.0);
    let lead_p = crate::motion::gsap::POWER2_IN.solve(lead_t);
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

/// Cross-axis scale multiplier during a slime move (`1.0 -> 0.84` squeeze over `180 ms`, then
/// elastic relax back to `1.0` at `680 ms`).
pub fn slime_cross_scale_at(from_span: f32, target_span: f32, elapsed_ms: f32) -> f32 {
    let total_ms = TOOLBAR_SLIME_DURATION.as_secs_f32() * 1000.0;
    if motion::reduced_motion()
        || (from_span - target_span).abs() <= 0.5
        || elapsed_ms <= 0.0
        || elapsed_ms >= total_ms
    {
        return 1.0;
    }
    if elapsed_ms < SLIME_SQUEEZE_MS {
        1.0 - 0.16 * crate::motion::gsap::POWER2_IN.solve(elapsed_ms / SLIME_SQUEEZE_MS)
    } else {
        let t = ((elapsed_ms - SLIME_SQUEEZE_MS) / SLIME_RELAX_DUR_MS).clamp(0.0, 1.0);
        // `elastic.out(1, 0.45)` (`toolbar/engine.ts:105`).
        0.84 + 0.16 * elastic_out(1.0, 0.45, t)
    }
}

/// Blob squish scale multiplier when clicking the already-selected tool (`1.0 -> 0.88` in `100 ms`
/// then elastic rebound back to `1.0` at `550 ms`).
pub fn slime_squish_scale_at(elapsed_ms: f32) -> f32 {
    let total_ms = TOOLBAR_SQUISH_DURATION.as_secs_f32() * 1000.0;
    if motion::reduced_motion() || elapsed_ms <= 0.0 || elapsed_ms >= total_ms {
        return 1.0;
    }
    if elapsed_ms < 100.0 {
        1.0 - 0.12 * crate::motion::gsap::POWER2_OUT.solve(elapsed_ms / 100.0)
    } else {
        let t = ((elapsed_ms - 100.0) / 450.0).clamp(0.0, 1.0);
        // `elastic.out(1, 0.4)` (`toolbar/engine.ts:113`).
        0.88 + 0.12 * elastic_out(1.0, 0.4, t)
    }
}

#[derive(Clone, Copy, Default)]
struct PressEntry {
    pressed_at: Option<Instant>,
    last_size: Option<Size<Pixels>>,
}

struct ToolbarState {
    last_selected: Option<usize>,
    last_explicit_at: Option<Instant>,
    changed_at_set: bool,
    from_rect: Option<Bounds<Pixels>>,
    current_rect: Option<Bounds<Pixels>>,
    target_rect: Option<Bounds<Pixels>>,
    started_at: Option<Instant>,
    squish_started_at: Option<Instant>,
    root_bounds: Option<Bounds<Pixels>>,
    item_bounds: Vec<Option<Bounds<Pixels>>>,
    presses: Vec<PressEntry>,
    icon_hover_scales: Vec<Tween<f32>>,
    hovered_ix: Option<usize>,
    tip_active_ix: Option<usize>,
    tip_label: Option<SharedString>,
    tip_pos: Tween<f32>,
    tip_appear: Tween<f32>,
}

impl Default for ToolbarState {
    fn default() -> Self {
        Self {
            last_selected: None,
            last_explicit_at: None,
            changed_at_set: false,
            from_rect: None,
            current_rect: None,
            target_rect: None,
            started_at: None,
            squish_started_at: None,
            root_bounds: None,
            item_bounds: Vec::new(),
            presses: Vec::new(),
            icon_hover_scales: Vec::new(),
            hovered_ix: None,
            tip_active_ix: None,
            tip_label: None,
            tip_pos: Tween::new(0.0),
            tip_appear: Tween::new(0.0),
        }
    }
}

/// An inverted high-contrast rail of tools with a 3-stage elastic slime indicator, re-click blob
/// squish, hover icon zoom (`1.1x`), and a gliding floating tooltip pill (matching web
/// `toolbar.css` + `toolbar/engine.ts`).
///
/// Supports [`ToolbarOrientation::Horizontal`] and [`ToolbarOrientation::Vertical`], compact
/// density, inline labels (`show_labels(true)`), `press_squash` feedback, roving keyboard
/// navigation (`ArrowLeft`/`ArrowRight` or `ArrowUp`/`ArrowDown`, `Home`/`End`, `Enter`/`Space`),
/// and `0` frames at rest.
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
    tips: bool,
    show_labels: bool,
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
            tips: true,
            show_labels: false,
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

    /// Uses tighter sizing (`36 px` iconic / `28 px` labeled vs `44 px` / `32 px`).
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

    /// Shows a floating pill tooltip beside/above the hovered or keyboard-focused tool (`true` by
    /// default). Applies whenever items provide non-empty labels.
    pub fn tips(mut self, tips: bool) -> Self {
        self.tips = tips;
        self
    }

    /// Forces inline text labels beside icons instead of round icon buttons + floating tooltip pill
    /// (`false` by default).
    pub fn show_labels(mut self, show_labels: bool) -> Self {
        self.show_labels = show_labels;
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
            let pinch = slime_cross_scale_at(fx.0, tx.0, elapsed_ms);
            let h = (base_h * pinch).max(0.0);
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
            let pinch = slime_cross_scale_at(fy.0, ty.0, elapsed_ms);
            let w = (base_w * pinch).max(0.0);
            let x = base_x + (base_w - w) * 0.5;
            Bounds::new(
                Point::new(px(x), px(y0)),
                size(px(w), px((y1 - y0).max(0.0))),
            )
        }
    }
}

fn scale_bounds_centered(rect: Bounds<Pixels>, scale: f32) -> Bounds<Pixels> {
    if (scale - 1.0).abs() <= 0.0005 {
        return rect;
    }
    let w = (f32::from(rect.size.width) * scale).max(0.0);
    let h = (f32::from(rect.size.height) * scale).max(0.0);
    let cx = f32::from(rect.origin.x) + f32::from(rect.size.width) * 0.5;
    let cy = f32::from(rect.origin.y) + f32::from(rect.size.height) * 0.5;
    Bounds::new(
        point(px(cx - w * 0.5), px(cy - h * 0.5)),
        size(px(w), px(h)),
    )
}

fn item_center_rel(
    root: Bounds<Pixels>,
    item: Bounds<Pixels>,
    orientation: ToolbarOrientation,
) -> f32 {
    match orientation {
        ToolbarOrientation::Horizontal => {
            f32::from(item.origin.x - root.origin.x) + f32::from(item.size.width) * 0.5
        }
        ToolbarOrientation::Vertical => {
            f32::from(item.origin.y - root.origin.y) + f32::from(item.size.height) * 0.5
        }
    }
}

impl RenderOnce for Toolbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;

        // Web `toolbar.css` inverted palette: rail is mix(text 86%, bg), blob is bg, icons flip.
        let rail_bg = Lerp::lerp(c.bg, c.text, 0.86);
        let on_rail = c.bg;
        let blob_bg = c.bg;
        let on_blob = c.text;
        let hover_bg = state_layer(on_rail, rail_bg, Interaction::Hover);
        let press_bg = state_layer(on_rail, rail_bg, Interaction::Press);

        let id = self.id;
        let len = self.items.len();
        let at = motion::now();
        let iconic_mode =
            !self.show_labels && len > 0 && self.items.iter().all(|item| item.icon.is_some());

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
            while st.icon_hover_scales.len() < len {
                st.icon_hover_scales.push(Tween::new(1.0));
            }
            st.icon_hover_scales.truncate(len);
            if st.hovered_ix.is_some_and(|i| i >= len || self.disabled) {
                st.hovered_ix = None;
            }
            st.changed_at_set = self.changed_at_set;

            if self.changed_at_set {
                if self.changed_at != st.last_explicit_at {
                    st.last_explicit_at = self.changed_at;
                    if let Some(t) = self.changed_at {
                        if st.last_selected != valid_sel {
                            st.from_rect = st.current_rect.or(st.target_rect);
                            st.target_rect = None;
                            st.started_at = Some(t);
                            st.squish_started_at = None;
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
                        st.squish_started_at = None;
                    }
                    (Some(_), None) => {
                        st.last_selected = None;
                        st.started_at = None;
                        st.from_rect = None;
                        st.current_rect = None;
                        st.target_rect = None;
                        st.squish_started_at = None;
                    }
                    (Some(_), Some(_)) => {}
                }
            }
        }

        let item_h = if iconic_mode {
            if self.compact { 36.0 } else { 44.0 }
        } else if self.compact {
            28.0
        } else {
            32.0
        };
        let icon_sz = if iconic_mode {
            if self.compact { 16.0 } else { 20.0 }
        } else {
            16.0
        };
        let pad_x = if self.compact { 8.0 } else { 12.0 };
        let pad_rail = if self.compact { 4.0 } else { 6.0 };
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

        // Determine active floating tooltip target (pointer hover, or keyboard focus when navigating).
        let kbd_focus_ix = (focus::input_modality() == focus::InputModality::Keyboard)
            .then(|| {
                focus_handles
                    .iter()
                    .position(|fh| fh.as_ref().is_some_and(|h| h.is_focused(window)))
            })
            .flatten();
        let active_tip_ix = if self.tips && !self.disabled {
            state.borrow().hovered_ix.or(kbd_focus_ix).filter(|&ix| {
                self.items
                    .get(ix)
                    .is_some_and(|item| !item.disabled && !item.label.is_empty())
            })
        } else {
            None
        };

        let tip_render: Option<(f32, f32, SharedString)> = {
            let mut st = state.borrow_mut();
            if !self.tips || self.disabled {
                st.tip_active_ix = None;
                st.tip_label = None;
                st.tip_appear.set(0.0);
                None
            } else {
                let root_b = st.root_bounds;
                match (st.tip_active_ix, active_tip_ix) {
                    (None, Some(next)) => {
                        let label = self.items[next].label.clone();
                        st.tip_active_ix = Some(next);
                        st.tip_label = Some(label);
                        if let (Some(rb), Some(ib)) =
                            (root_b, st.item_bounds.get(next).copied().flatten())
                        {
                            st.tip_pos.set(item_center_rel(rb, ib, self.orientation));
                        }
                        st.tip_appear.to_at(1.0, TIP_ENTER_DURATION, ease::POP, at);
                    }
                    (Some(prev), Some(next)) if prev != next => {
                        let label = self.items[next].label.clone();
                        st.tip_active_ix = Some(next);
                        st.tip_label = Some(label);
                        if let (Some(rb), Some(ib)) =
                            (root_b, st.item_bounds.get(next).copied().flatten())
                        {
                            let center = item_center_rel(rb, ib, self.orientation);
                            st.tip_pos
                                .to_at(center, TIP_GLIDE_DURATION, ease::SWATCH, at);
                        }
                        if (st.tip_appear.target() - 1.0).abs() > 0.01 {
                            st.tip_appear.to_at(1.0, TIP_ENTER_DURATION, ease::POP, at);
                        }
                    }
                    (Some(_), None) => {
                        st.tip_active_ix = None;
                        st.tip_appear.to_at(0.0, TIP_EXIT_DURATION, ease::CLOSE, at);
                    }
                    (Some(cur), Some(_)) => {
                        // Sync position if layout shifted while keeping same hovered tool.
                        if !st.tip_pos.is_running_at(at)
                            && let (Some(rb), Some(ib)) =
                                (root_b, st.item_bounds.get(cur).copied().flatten())
                        {
                            st.tip_pos.set(item_center_rel(rb, ib, self.orientation));
                        }
                    }
                    (None, None) => {}
                }

                let appear = st.tip_appear.tick(window).clamp(0.0, 1.0);
                let pos = st.tip_pos.tick(window);
                if st.tip_active_ix.is_none() && appear <= 0.001 && !st.tip_appear.is_running_at(at)
                {
                    st.tip_label = None;
                    None
                } else {
                    st.tip_label.clone().map(|lbl| (appear, pos, lbl))
                }
            }
        };

        let on_change = self.on_change;
        let orientation = self.orientation;
        let ring_color = self.theme.focus_ring();
        let current_selected = self.selected;

        let item_elements: Vec<_> = self
            .items
            .into_iter()
            .enumerate()
            .map(|(ix, item)| {
                let item_disabled = self.disabled || item.disabled;
                let selected = ix == current_selected && !self.disabled;
                let interactive = !item_disabled && on_change.is_some();
                let focusable = self.focusable && interactive;
                let fg = if selected { on_blob } else { on_rail };
                let eid = item_element_id(&id, ix);
                let focus = focus_handles[ix].clone();

                let (press_entry, icon_scale) = {
                    let st = state.borrow();
                    let pe = st.presses[ix];
                    let sc = if item_disabled || !iconic_mode {
                        1.0
                    } else {
                        st.icon_hover_scales[ix].tick(window)
                    };
                    (pe, sc)
                };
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

                let icon_only = iconic_mode || (item.label.is_empty() && item.icon.is_some());
                let mut el = div()
                    .id(eid.clone())
                    .relative()
                    .block_mouse_except_scroll()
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
                        d.hover(move |s| s.bg(hover_bg))
                            .active(move |s| s.bg(press_bg))
                    })
                    .when_some(item.icon, |d, ic| {
                        let rendered_sz = icon_sz * icon_scale;
                        d.child(
                            div()
                                .size(px(icon_sz))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon(ic, rendered_sz, fg)),
                        )
                    })
                    .when(!iconic_mode && !item.label.is_empty(), |d| {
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
                    let st_hov = state.clone();
                    let st_down = state.clone();
                    el = el
                        .on_hover(move |inside, window, _| {
                            let mut st = st_hov.borrow_mut();
                            let mut changed = false;
                            if *inside {
                                if st.hovered_ix != Some(ix) {
                                    st.hovered_ix = Some(ix);
                                    changed = true;
                                }
                            } else if st.hovered_ix == Some(ix) {
                                st.hovered_ix = None;
                                changed = true;
                            }
                            if iconic_mode && let Some(tw) = st.icon_hover_scales.get_mut(ix) {
                                let target = if *inside { 1.1 } else { 1.0 };
                                if (tw.target() - target).abs() > 0.001 {
                                    tw.to_at(
                                        target,
                                        ICON_HOVER_DURATION,
                                        ease::SWATCH,
                                        motion::now(),
                                    );
                                    changed = true;
                                }
                            }
                            if changed {
                                window.refresh();
                            }
                        })
                        .on_mouse_down(MouseButton::Left, move |_, window, _| {
                            st_down.borrow_mut().presses[ix].pressed_at = Some(motion::now());
                            window.refresh();
                        });
                }

                if interactive && let Some(cb) = on_change.clone() {
                    let st_click = state.clone();
                    el = el.on_click(move |_, window, cx| {
                        if ix == current_selected && !motion::reduced_motion() {
                            st_click.borrow_mut().squish_started_at = Some(motion::now());
                            window.refresh();
                        }
                        cb(ix, window, cx);
                    });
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

        let slime_state = state.clone();
        let slime_layer = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let at = motion::now();
                let mut st = slime_state.borrow_mut();
                st.root_bounds = Some(bounds);
                let target_rel = st
                    .last_selected
                    .and_then(|ix| st.item_bounds.get(ix).copied().flatten())
                    .map(|b| Bounds::new(b.origin - bounds.origin, b.size));

                let Some(target) = target_rel else {
                    st.current_rect = None;
                    st.target_rect = None;
                    st.from_rect = None;
                    st.started_at = None;
                    st.squish_started_at = None;
                    return;
                };

                // If the target item resized/relayouted while keeping the same selection, snap.
                if st.target_rect.is_some_and(|prev_t| prev_t != target) {
                    st.started_at = None;
                    st.from_rect = None;
                }
                st.target_rect = Some(target);

                let mut rect = if motion::reduced_motion() {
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

                if let Some(sq_start) = st.squish_started_at {
                    let total_sq_ms = TOOLBAR_SQUISH_DURATION.as_secs_f32() * 1000.0;
                    let sq_ms = at.saturating_duration_since(sq_start).as_secs_f32() * 1000.0;
                    if motion::reduced_motion() || sq_ms >= total_sq_ms {
                        st.squish_started_at = None;
                    } else if st.started_at.is_none() {
                        motion::request_frame(window);
                        rect = scale_bounds_centered(rect, slime_squish_scale_at(sq_ms));
                    }
                }

                st.current_rect = Some(rect);
                let on_window = Bounds::new(bounds.origin + rect.origin, rect.size);
                window.paint_quad(fill(on_window, blob_bg).corner_radii(px(Radius::FULL)));
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let floating_tip = tip_render.and_then(|(appear, center_rel, label)| {
            let root_b = state.borrow().root_bounds?;
            if appear <= 0.001 {
                return None;
            }
            let vp = window.viewport_size();
            let scale = 0.9 + 0.1 * appear;
            let slide_nudge = (1.0 - appear) * 8.0;
            let (anchor, pos) = match orientation {
                ToolbarOrientation::Horizontal => {
                    let x = (f32::from(root_b.origin.x) + center_rel - 40.0)
                        .clamp(8.0, (f32::from(vp.width) - 120.0).max(8.0));
                    let y = (f32::from(root_b.origin.y) - 10.0 + slide_nudge).max(36.0);
                    (Corner::BottomLeft, point(px(x), px(y)))
                }
                ToolbarOrientation::Vertical => {
                    let x = (f32::from(root_b.right()) + 10.0 - slide_nudge)
                        .min((f32::from(vp.width) - 120.0).max(8.0));
                    let y = (f32::from(root_b.origin.y) + center_rel - 14.0)
                        .clamp(8.0, (f32::from(vp.height) - 36.0).max(8.0));
                    (Corner::TopLeft, point(px(x), px(y)))
                }
            };
            let pill = div()
                .h(px(28.0))
                .px(px(12.0))
                .rounded_full()
                .bg(rail_bg)
                .text_color(on_rail)
                .font_family(ty.ui_family)
                .text_size(px(ty.ui_size_sm))
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .opacity(appear)
                .shadow(elevation::shadow(&self.theme))
                .flex()
                .items_center()
                .justify_center()
                .when((scale - 1.0).abs() > 0.01, |d| d.px(px(12.0 * scale)))
                .child(label);
            Some(deferred(anchored().position(pos).anchor(anchor).child(pill)).with_priority(8))
        });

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
            .gap(px(4.0))
            .p(px(pad_rail))
            .rounded_full()
            .bg(rail_bg)
            .shadow(elevation::shadow(&self.theme))
            .font_family(ty.ui_family)
            .text_size(px(text_size))
            .font_weight(FontWeight::MEDIUM)
            .when(self.disabled, |d| d.opacity(DISABLED_OPACITY))
            .child(slime_layer)
            .children(item_elements)
            .children(floating_tip);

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
    fn elastic_out_is_the_shared_gsap_curve() {
        for i in 0..=20 {
            let t = i as f32 / 20.0;
            assert!(
                (elastic_out(1.0, 0.45, t) - crate::motion::ELASTIC_WEB.solve(t)).abs() < 1e-6,
                "t={t}"
            );
        }
        let peak = (1..100)
            .map(|i| elastic_out(1.0, 0.45, i as f32 / 100.0))
            .fold(f32::MIN, f32::max);
        assert!((peak - 1.237).abs() < 0.01, "peak {peak}");
    }

    #[test]
    fn elastic_out_matches_gsap_samples() {
        // GSAP `elastic.out(1, 0.45)`: 0.45 / 4 = 0.1125 is where the sine starts, so
        // f(t) = 2^(-10t) · sin((t - 0.1125) · 2π / 0.45) + 1.
        assert_eq!(elastic_out(1.0, 0.45, 0.0), 0.0);
        assert_eq!(elastic_out(1.0, 0.45, 1.0), 1.0);
        let t = 0.3_f32;
        let expected = 2f32.powf(-3.0) * ((t - 0.1125) * std::f32::consts::TAU / 0.45).sin() + 1.0;
        assert!((elastic_out(1.0, 0.45, t) - expected).abs() < 1e-5);
        // It overshoots and rings before settling.
        let peak = (1..100)
            .map(|i| elastic_out(1.0, 0.4, i as f32 / 100.0))
            .fold(f32::MIN, f32::max);
        assert!(peak > 1.0);
        assert!((elastic_out(1.0, 0.4, 0.99) - 1.0).abs() < 0.01);
    }

    #[test]
    fn slime_bounds_forward_backward_stretch_and_settle() {
        let _r = reduced_motion_override(false);
        let from = (0.0, 40.0);
        let to = (80.0, 120.0);

        // At start (<= 0 ms): stays at `from`.
        assert_eq!(slime_bounds_at(from, to, 0.0), from);

        // At lag (160 ms): leading edge (`max`) moved ahead, trailing edge (`min`) still at 0.0 -> stretched!
        let (min_lag, max_lag) = slime_bounds_at(from, to, 160.0);
        assert!(
            (min_lag - 0.0).abs() < 1e-4,
            "trailing still anchored: {min_lag}"
        );
        assert!(max_lag > 40.0, "leading edge advanced: {max_lag}");
        assert!(max_lag - min_lag > 40.0, "pill stretches forward");

        // Mid-flight (240 ms): wider than resting 40 px while cross-axis squeezes to ~0.84..1.0.
        let (min_mid, max_mid) = slime_bounds_at(from, to, 240.0);
        assert!(
            max_mid - min_mid > 40.0,
            "stretched mid-flight: {min_mid}..{max_mid}"
        );
        assert!(slime_cross_scale_at(from.0, to.0, 180.0) < 0.86);

        // Backward: left edge leads, right edge lags -> also stretches!
        let (bmin, bmax) = slime_bounds_at(to, from, 160.0);
        assert!(bmin < 80.0, "left edge moved left: {bmin}");
        assert!(
            (bmax - 120.0).abs() < 1e-4,
            "right edge still anchored: {bmax}"
        );
        assert!(bmax - bmin > 40.0, "pill stretches backward");

        // At and past duration (680 ms): exact `to` and relaxed cross scale `1.0`.
        assert_eq!(slime_bounds_at(from, to, 680.0), to);
        assert_eq!(slime_bounds_at(from, to, 900.0), to);
        assert!((slime_cross_scale_at(from.0, to.0, 680.0) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn slime_bounds_reduced_motion_snaps() {
        let _r = reduced_motion_override(true);
        let from = (0.0, 40.0);
        let to = (80.0, 120.0);
        assert_eq!(slime_bounds_at(from, to, 0.0), to);
        assert_eq!(slime_bounds_at(from, to, 120.0), to);
        assert_eq!(slime_bounds_at(to, from, 50.0), from);
        assert_eq!(slime_cross_scale_at(from.0, to.0, 100.0), 1.0);
        assert_eq!(slime_squish_scale_at(100.0), 1.0);
    }

    struct ToolbarHost {
        selected: usize,
        orientation: ToolbarOrientation,
        disabled: bool,
        disable_middle: bool,
        show_labels: bool,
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
                .show_labels(self.show_labels)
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
            show_labels: false,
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
    fn reclicking_active_tool_squishes_blob_and_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let last = Rc::new(Cell::new(None));
        let (_view, vcx) = testing::open_window(cx, |_, _| ToolbarHost {
            selected: 0,
            orientation: ToolbarOrientation::Vertical,
            disabled: false,
            disable_middle: false,
            show_labels: false,
            last_changed: last.clone(),
        });
        assert_idle(vcx);

        let mid = FrameProbe::start();
        testing::click_id(vcx, "tb-test-0");
        assert_eq!(last.get(), Some(0));
        advance(Duration::from_millis(80));
        render_frame(vcx);
        assert!(mid.requested() > 0, "re-click squish animates blob");

        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn hover_tip_appears_glides_between_tools_and_exits_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_view, vcx) = testing::open_window(cx, |_, _| ToolbarHost {
            selected: 0,
            orientation: ToolbarOrientation::Vertical,
            disabled: false,
            disable_middle: false,
            show_labels: false,
            last_changed: Rc::new(Cell::new(None)),
        });
        assert_idle(vcx);

        let b0 = testing::bounds_of(vcx, "tb-test-0").expect("tool 0");
        let b2 = testing::bounds_of(vcx, "tb-test-2").expect("tool 2");

        // Hover first tool -> tip appears with 280 ms ease::POP + icon zoom 350 ms ease::SWATCH.
        let p_in = FrameProbe::start();
        vcx.simulate_mouse_move(b0.center(), None, gpui::Modifiers::none());
        render_frame(vcx);
        assert!(
            p_in.requested() > 0,
            "hover enter requests frames for tip + icon zoom"
        );
        settle(vcx);
        assert_idle(vcx);

        // Glide to another tool -> 320 ms ease::SWATCH glide along rail axis.
        let p_glide = FrameProbe::start();
        vcx.simulate_mouse_move(b2.center(), None, gpui::Modifiers::none());
        render_frame(vcx);
        assert!(p_glide.requested() > 0, "hovering another tool glides tip");
        settle(vcx);
        assert_idle(vcx);

        // Leave toolbar -> 180 ms exit fade, unmounts with 0 idle frames.
        let p_out = FrameProbe::start();
        vcx.simulate_mouse_move(point(px(400.0), px(220.0)), None, gpui::Modifiers::none());
        render_frame(vcx);
        assert!(p_out.requested() > 0, "mouse leave animates tip exit");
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
            show_labels: false,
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
            show_labels: false,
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
            show_labels: false,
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
            show_labels: true,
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
        for show_labels in [false, true] {
            for orientation in [ToolbarOrientation::Horizontal, ToolbarOrientation::Vertical] {
                let (_view, vcx) = testing::open_window(cx, move |_, _| ToolbarHost {
                    selected: 1,
                    orientation,
                    disabled: false,
                    disable_middle: false,
                    show_labels,
                    last_changed: Rc::new(Cell::new(None)),
                });
                let frame = measure(vcx, 480.0, 260.0);
                let mut bad = Vec::new();
                let at = |msg: &str| {
                    format!("toolbar ({orientation:?}, show_labels={show_labels}): {msg}")
                };
                check_texts(&at, &frame.texts, true, &mut bad);
                audit_scene(&at, &frame, "stage", &["stage"], &mut bad);
                assert!(bad.is_empty(), "layout audit failures:\n{}", bad.join("\n"));
            }
        }
    }
}
