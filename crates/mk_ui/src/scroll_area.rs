//! `ScrollArea`: scrollable container with custom overlay scrollbars, edge fades, and a floating
//! back-to-top button.
//!
//! # Differences from the web
//!
//! - The web kit hides the native scrollbar via CSS and fades edges with a `mask-image` gradient;
//!   GPUI has no element mask, so [`ScrollArea::fade_edges`] paints subtle `linear_gradient` quads
//!   from `theme.colors.bg` (or a custom [`ScrollArea::fade_color`]) to transparent at each edge
//!   that still has scrollable overflow.
//! - Thumb drag uses direct `MouseDownEvent` / `MouseMoveEvent` / `MouseUpEvent` tracking on the
//!   overlay hitboxes so dragging responds immediately from the first pixel with zero drag
//!   threshold.
//! - Clicking [`ScrollArea::to_top`] glides `offset.y` smoothly back to `px(0.0)` with [`Tween`]
//!   (`ease::SIGNATURE`, `600 ms`) or jumps at once under [`motion::reduced_motion`];
//!   wheel scrolling, clicking, key presses, or dragging interrupts the glide immediately.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, BorderStyle, Bounds, Corners, CursorStyle, DispatchPhase, Div, ElementId,
    Hitbox, HitboxBehavior, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseExitEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, RenderOnce, Rgba, ScrollWheelEvent,
    SharedString, Size, StyleRefinement, Styled, Window, canvas, div, linear_color_stop,
    linear_gradient, point, prelude::*, px, quad, size, transparent_black,
};
use mk_icons::{Icon, icon};
use mk_theme::{Theme, motion::ease};

use crate::button::{is_squashing, press_state};
use crate::focus;
use crate::motion::{self, Enter, Exit, Interaction, Tween, elevation, state_layer};

pub use gpui::ScrollHandle;

const RAIL_HIT_THICKNESS: f32 = 14.0;
const TRACK_THICKNESS: f32 = 10.0;
const TRACK_INSET_EDGE: f32 = 2.0;
const THUMB_REST_THICKNESS: f32 = 6.0;
const THUMB_HOVER_THICKNESS: f32 = 10.0;
const RAIL_END_INSET: f32 = 6.0;
const CORNER_GAP: f32 = 14.0;
const MIN_THUMB: f32 = 24.0;
const FADE_DEPTH: f32 = 24.0;
const DEFAULT_TO_TOP_THRESHOLD: f32 = 120.0;
const TO_TOP_SIZE: f32 = 40.0;
const BAR_FADE_DURATION: Duration = Duration::from_millis(200);
const THUMB_SWELL_DURATION: Duration = Duration::from_millis(350);
const GLIDE_DURATION: Duration = Duration::from_millis(600);

/// Which axes a [`ScrollArea`] allows scrolling along.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollAxis {
    /// Vertical scrolling only (default).
    #[default]
    Vertical,
    /// Horizontal scrolling only.
    Horizontal,
    /// Both vertical and horizontal scrolling.
    Both,
}

/// Computes `(thumb_offset, thumb_len)` in pixels along a scrollbar track of length `track_len`.
///
/// Returns `None` when there is no scrollable overflow (`content <= viewport + 0.5`) or when the
/// track/viewport geometry is non-positive. When overflowing, `thumb_len` is clamped to
/// `min_thumb.min(track_len)..=track_len` and `thumb_offset` stays within `0.0..=(track_len - thumb_len)`.
///
/// ```
/// use mk_ui::scroll_area::scrollbar_thumb_metrics;
///
/// assert_eq!(scrollbar_thumb_metrics(200.0, 200.0, 0.0, 200.0, 24.0), None);
/// let (offset, len) = scrollbar_thumb_metrics(200.0, 1000.0, 400.0, 200.0, 24.0).unwrap();
/// assert!((len - 40.0).abs() < 1e-4);
/// assert!((offset - 80.0).abs() < 1e-4);
/// ```
pub fn scrollbar_thumb_metrics(
    viewport: f32,
    content: f32,
    scroll_offset: f32,
    track_len: f32,
    min_thumb: f32,
) -> Option<(f32, f32)> {
    if !viewport.is_finite()
        || !content.is_finite()
        || !track_len.is_finite()
        || viewport <= 0.0
        || track_len <= 0.0
        || content <= viewport + 0.5
    {
        return None;
    }

    let max_scroll = (content - viewport).max(0.0);
    let safe_offset = if scroll_offset.is_finite() {
        scroll_offset.clamp(0.0, max_scroll)
    } else {
        0.0
    };
    let min_clamped = if min_thumb.is_finite() {
        min_thumb.clamp(0.0, track_len)
    } else {
        0.0
    };
    let raw_thumb = track_len * (viewport / content);
    let thumb_len = raw_thumb.clamp(min_clamped, track_len);
    let available_track = (track_len - thumb_len).max(0.0);
    let progress = if max_scroll > 0.0 {
        (safe_offset / max_scroll).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let thumb_offset = (available_track * progress).clamp(0.0, available_track);
    Some((thumb_offset, thumb_len))
}

/// Computes a new scroll offset in `0.0..=max_scroll` when clicking or dragging at `pointer_pos`
/// (relative to the start of the track).
///
/// Centers the thumb of length `thumb_len` under `pointer_pos` and clamps the result.
///
/// ```
/// use mk_ui::scroll_area::scroll_offset_from_track;
///
/// assert!((scroll_offset_from_track(100.0, 40.0, 200.0, 800.0) - 400.0).abs() < 1e-4);
/// assert_eq!(scroll_offset_from_track(0.0, 40.0, 200.0, 800.0), 0.0);
/// assert_eq!(scroll_offset_from_track(200.0, 40.0, 200.0, 800.0), 800.0);
/// ```
pub fn scroll_offset_from_track(
    pointer_pos: f32,
    thumb_len: f32,
    track_len: f32,
    max_scroll: f32,
) -> f32 {
    if !pointer_pos.is_finite()
        || !thumb_len.is_finite()
        || !track_len.is_finite()
        || !max_scroll.is_finite()
        || max_scroll <= 0.0
        || track_len <= thumb_len + f32::EPSILON
    {
        return 0.0;
    }
    let usable = track_len - thumb_len;
    let share = ((pointer_pos - thumb_len * 0.5) / usable).clamp(0.0, 1.0);
    (share * max_scroll).clamp(0.0, max_scroll)
}

/// Returns `(leading_depth, trailing_depth)` in `0.0..=max_depth` for edge fades based on
/// current positive `scroll_offset` and `max_scroll`.
pub(crate) fn edge_fade_depths(scroll_offset: f32, max_scroll: f32, max_depth: f32) -> (f32, f32) {
    if !scroll_offset.is_finite()
        || !max_scroll.is_finite()
        || !max_depth.is_finite()
        || max_scroll <= 0.5
        || max_depth <= 0.0
    {
        return (0.0, 0.0);
    }
    let clamped = scroll_offset.clamp(0.0, max_scroll);
    let leading = if clamped > 0.5 {
        clamped.clamp(0.0, max_depth)
    } else {
        0.0
    };
    let remaining = max_scroll - clamped;
    let trailing = if remaining > 0.5 {
        remaining.clamp(0.0, max_depth)
    } else {
        0.0
    };
    (leading, trailing)
}

/// One arrow-key step, px.
const KEY_LINE_STEP: f32 = 40.0;
/// `PageUp` / `PageDown` move this share of the visible height (a little overlap keeps context).
const KEY_PAGE_SHARE: f32 = 0.9;

/// Where a scroll key takes the offset, or `None` when the key is not a scroll key for `axis` (or
/// carries `Ctrl`/`Alt`/`Cmd`). `offset` is gpui's (zero or negative); the result is clamped to
/// `0..=-max`. Arrows scroll 40 px, `PageUp`/`PageDown` (and `Space`/`Shift+Space`) 90 % of
/// `viewport`, `Home`/`End` jump to the ends (of the vertical axis, or of the horizontal one for
/// [`ScrollAxis::Horizontal`]). The result can equal `offset` (already at the end): the key is
/// still consumed.
///
/// ```
/// use gpui::{Modifiers, point, px, size};
/// use mk_ui::scroll_area::{ScrollAxis, key_scroll_target};
///
/// let target = key_scroll_target(
///     "pagedown",
///     Modifiers::none(),
///     point(px(0.0), px(0.0)),
///     size(px(300.0), px(200.0)),
///     size(px(0.0), px(1000.0)),
///     ScrollAxis::Vertical,
/// );
/// assert_eq!(target, Some(point(px(0.0), px(-180.0))));
/// ```
pub fn key_scroll_target(
    key: &str,
    modifiers: gpui::Modifiers,
    offset: Point<Pixels>,
    viewport: Size<Pixels>,
    max_offset: Size<Pixels>,
    axis: ScrollAxis,
) -> Option<Point<Pixels>> {
    if modifiers.control || modifiers.alt || modifiers.platform {
        return None;
    }
    let vertical = matches!(axis, ScrollAxis::Vertical | ScrollAxis::Both);
    let horizontal = matches!(axis, ScrollAxis::Horizontal | ScrollAxis::Both);
    let page_y = f32::from(viewport.height) * KEY_PAGE_SHARE;
    let page_x = f32::from(viewport.width) * KEY_PAGE_SHARE;
    let (mut x, mut y) = (f32::from(offset.x), f32::from(offset.y));
    let max_x = f32::from(max_offset.width).max(0.0);
    let max_y = f32::from(max_offset.height).max(0.0);
    // Offsets are <= 0: content moves up/left while the view goes down/right.
    match key {
        "down" if vertical => y -= KEY_LINE_STEP,
        "up" if vertical => y += KEY_LINE_STEP,
        "pagedown" if vertical => y -= page_y,
        "pageup" if vertical => y += page_y,
        "space" if vertical && !modifiers.shift => y -= page_y,
        "space" if vertical => y += page_y,
        "home" if vertical => y = 0.0,
        "end" if vertical => y = -max_y,
        "right" if horizontal => x -= KEY_LINE_STEP,
        "left" if horizontal => x += KEY_LINE_STEP,
        "pagedown" if horizontal => x -= page_x,
        "pageup" if horizontal => x += page_x,
        "home" if horizontal => x = 0.0,
        "end" if horizontal => x = -max_x,
        _ => return None,
    }
    Some(point(px(x.clamp(-max_x, 0.0)), px(y.clamp(-max_y, 0.0))))
}

/// Applies [`key_scroll_target`] to `handle`; `true` when `key` is a scroll key (the caller should
/// stop propagating it). Hosts that own their key handling call it from their own `on_key_down`.
pub fn scroll_by_key(
    handle: &ScrollHandle,
    key: &str,
    modifiers: gpui::Modifiers,
    axis: ScrollAxis,
) -> bool {
    let Some(target) = key_scroll_target(
        key,
        modifiers,
        handle.offset(),
        handle.bounds().size,
        handle.max_offset(),
        axis,
    ) else {
        return false;
    };
    if target != handle.offset() {
        handle.set_offset(target);
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DragAxis {
    Vertical,
    Horizontal,
}

#[derive(Clone, Copy, Debug)]
struct DragSession {
    axis: DragAxis,
    grab_offset: f32,
    track_start: f32,
    track_len: f32,
    thumb_len: f32,
    max_scroll: f32,
}

pub(crate) struct ScrollUiState {
    area_hovered: bool,
    v_rail_hovered: bool,
    h_rail_hovered: bool,
    drag: Option<DragSession>,
    bar_opacity: Tween<f32>,
    v_rail_opacity: Tween<f32>,
    h_rail_opacity: Tween<f32>,
    v_thumb_thickness: Tween<f32>,
    h_thumb_thickness: Tween<f32>,
    to_top_visible: bool,
    to_top_entered_at: Option<Instant>,
    to_top_leaving_at: Option<Instant>,
    scroll_tween: Option<Tween<f32>>,
    scroll_tween_last_y: Option<f32>,
}

impl ScrollUiState {
    pub(crate) fn new(always_show: bool) -> Self {
        Self {
            area_hovered: false,
            v_rail_hovered: false,
            h_rail_hovered: false,
            drag: None,
            bar_opacity: Tween::new(if always_show { 1.0 } else { 0.0 }),
            v_rail_opacity: Tween::new(0.0),
            h_rail_opacity: Tween::new(0.0),
            v_thumb_thickness: Tween::new(THUMB_REST_THICKNESS),
            h_thumb_thickness: Tween::new(THUMB_REST_THICKNESS),
            to_top_visible: false,
            to_top_entered_at: None,
            to_top_leaving_at: None,
            scroll_tween: None,
            scroll_tween_last_y: None,
        }
    }

    fn sync_targets(&mut self, always_show: bool) {
        let dragging_v = self.drag.is_some_and(|d| d.axis == DragAxis::Vertical);
        let dragging_h = self.drag.is_some_and(|d| d.axis == DragAxis::Horizontal);
        let show_bars = always_show
            || self.area_hovered
            || self.v_rail_hovered
            || self.h_rail_hovered
            || self.drag.is_some();
        let target_opacity = if show_bars { 1.0 } else { 0.0 };
        if always_show {
            self.bar_opacity.set(1.0);
        } else {
            self.bar_opacity
                .to(target_opacity, BAR_FADE_DURATION, ease::FLOW);
        }
        let v_active = self.v_rail_hovered || dragging_v;
        let h_active = self.h_rail_hovered || dragging_h;
        self.v_rail_opacity.to(
            if v_active { 1.0 } else { 0.0 },
            BAR_FADE_DURATION,
            ease::FLOW,
        );
        self.h_rail_opacity.to(
            if h_active { 1.0 } else { 0.0 },
            BAR_FADE_DURATION,
            ease::FLOW,
        );
        let target_v = if v_active {
            THUMB_HOVER_THICKNESS
        } else {
            THUMB_REST_THICKNESS
        };
        self.v_thumb_thickness
            .to(target_v, THUMB_SWELL_DURATION, ease::SWATCH);
        let target_h = if h_active {
            THUMB_HOVER_THICKNESS
        } else {
            THUMB_REST_THICKNESS
        };
        self.h_thumb_thickness
            .to(target_h, THUMB_SWELL_DURATION, ease::SWATCH);
    }
}

#[derive(Clone, Copy, Debug)]
struct AxisBarMetrics {
    rail_bounds: Bounds<Pixels>,
    track_start: f32,
    track_len: f32,
    thumb_offset: f32,
    thumb_len: f32,
    max_scroll: f32,
}

fn compute_bars(
    vp_bounds: Bounds<Pixels>,
    max_offset: Size<Pixels>,
    offset: Point<Pixels>,
    axis: ScrollAxis,
) -> (Option<AxisBarMetrics>, Option<AxisBarMetrics>) {
    let vp_w = f32::from(vp_bounds.size.width);
    let vp_h = f32::from(vp_bounds.size.height);
    let max_x = f32::from(max_offset.width);
    let max_y = f32::from(max_offset.height);

    let wants_v =
        matches!(axis, ScrollAxis::Vertical | ScrollAxis::Both) && max_y > 0.5 && vp_h > 0.0;
    let wants_h =
        matches!(axis, ScrollAxis::Horizontal | ScrollAxis::Both) && max_x > 0.5 && vp_w > 0.0;

    let v_bar = if wants_v {
        let track_start = f32::from(vp_bounds.top()) + RAIL_END_INSET;
        let end_inset = if wants_h { CORNER_GAP } else { RAIL_END_INSET };
        let track_len = (f32::from(vp_bounds.bottom()) - end_inset - track_start).max(0.0);
        let scroll_y = (-f32::from(offset.y)).clamp(0.0, max_y);
        scrollbar_thumb_metrics(vp_h, vp_h + max_y, scroll_y, track_len, MIN_THUMB).map(
            |(thumb_offset, thumb_len)| AxisBarMetrics {
                rail_bounds: Bounds::new(
                    point(vp_bounds.right() - px(RAIL_HIT_THICKNESS), px(track_start)),
                    size(px(RAIL_HIT_THICKNESS), px(track_len)),
                ),
                track_start,
                track_len,
                thumb_offset,
                thumb_len,
                max_scroll: max_y,
            },
        )
    } else {
        None
    };

    let h_bar = if wants_h {
        let track_start = f32::from(vp_bounds.left()) + RAIL_END_INSET;
        let end_inset = if wants_v { CORNER_GAP } else { RAIL_END_INSET };
        let track_len = (f32::from(vp_bounds.right()) - end_inset - track_start).max(0.0);
        let scroll_x = (-f32::from(offset.x)).clamp(0.0, max_x);
        scrollbar_thumb_metrics(vp_w, vp_w + max_x, scroll_x, track_len, MIN_THUMB).map(
            |(thumb_offset, thumb_len)| AxisBarMetrics {
                rail_bounds: Bounds::new(
                    point(px(track_start), vp_bounds.bottom() - px(RAIL_HIT_THICKNESS)),
                    size(px(track_len), px(RAIL_HIT_THICKNESS)),
                ),
                track_start,
                track_len,
                thumb_offset,
                thumb_len,
                max_scroll: max_x,
            },
        )
    } else {
        None
    };

    (v_bar, h_bar)
}

fn split_viewport_style(base_style: &mut StyleRefinement) -> StyleRefinement {
    StyleRefinement {
        display: base_style.display.take(),
        padding: std::mem::take(&mut base_style.padding),
        gap: std::mem::take(&mut base_style.gap),
        align_items: base_style.align_items.take(),
        align_content: base_style.align_content.take(),
        justify_content: base_style.justify_content.take(),
        flex_direction: base_style.flex_direction.take(),
        flex_wrap: base_style.flex_wrap.take(),
        text: base_style.text.take(),
        ..Default::default()
    }
}

struct OverlayPrepaint {
    vp_bounds: Bounds<Pixels>,
    max_offset: Size<Pixels>,
    offset: Point<Pixels>,
    v_bar: Option<AxisBarMetrics>,
    h_bar: Option<AxisBarMetrics>,
    v_hitbox: Option<Hitbox>,
    h_hitbox: Option<Hitbox>,
}

/// Scrollable container with custom overlay scrollbars, optional edge fades, and an optional
/// floating back-to-top button.
///
/// ```
/// use gpui::{div, px, ParentElement, Styled};
/// use mk_theme::Theme;
/// use mk_ui::scroll_area::{ScrollArea, ScrollAxis};
///
/// let theme = Theme::dark();
/// let area = ScrollArea::new("logs", &theme)
///     .h(px(240.0))
///     .axis(ScrollAxis::Vertical)
///     .fade_edges(true)
///     .to_top(true)
///     .child(div().child("Line 1"))
///     .child(div().child("Line 2"));
/// # let _ = area;
/// ```
#[derive(IntoElement)]
pub struct ScrollArea {
    base: Div,
    id: ElementId,
    theme: Theme,
    scroll_handle: Option<ScrollHandle>,
    axis: ScrollAxis,
    fade_edges: bool,
    fade_color: Option<Rgba>,
    to_top: bool,
    to_top_threshold: Pixels,
    always_show_scrollbar: bool,
    keyboard: bool,
    tab_stop: bool,
    focus: Option<gpui::FocusHandle>,
    children: Vec<AnyElement>,
}

impl ScrollArea {
    /// Creates a vertical [`ScrollArea`] using `theme` colors.
    pub fn new(id: impl Into<ElementId>, theme: &Theme) -> Self {
        Self {
            base: div(),
            id: id.into(),
            theme: *theme,
            scroll_handle: None,
            axis: ScrollAxis::Vertical,
            fade_edges: false,
            fade_color: None,
            to_top: false,
            to_top_threshold: px(DEFAULT_TO_TOP_THRESHOLD),
            always_show_scrollbar: false,
            keyboard: false,
            tab_stop: false,
            focus: None,
            children: Vec::new(),
        }
    }

    /// Attaches an external [`ScrollHandle`] so the caller can read or drive scroll offsets.
    pub fn track_scroll(mut self, handle: ScrollHandle) -> Self {
        self.scroll_handle = Some(handle);
        self
    }

    /// Which axes are scrollable (`Vertical` by default).
    pub fn axis(mut self, axis: ScrollAxis) -> Self {
        self.axis = axis;
        self
    }

    /// Paints subtle gradients at edges that have more scrollable content (`false` by default).
    pub fn fade_edges(mut self, fade: bool) -> Self {
        self.fade_edges = fade;
        self
    }

    /// Overrides the opaque stop color used by [`fade_edges`](Self::fade_edges) (defaults to
    /// `theme.colors.bg`).
    pub fn fade_color(mut self, color: Rgba) -> Self {
        self.fade_color = Some(color);
        self
    }

    /// Shows a floating circular `Icon::ToTop` button once vertical scroll exceeds
    /// [`to_top_threshold`](Self::to_top_threshold) (`false` by default).
    pub fn to_top(mut self, show: bool) -> Self {
        self.to_top = show;
        self
    }

    /// Vertical scroll distance in pixels required to reveal the back-to-top button (default `120 px`).
    pub fn to_top_threshold(mut self, threshold: Pixels) -> Self {
        self.to_top_threshold = threshold.max(px(0.0));
        self
    }

    /// Keeps overlay scrollbars visible even when the pointer is not hovering (`false` by default).
    pub fn always_show_scrollbar(mut self, always: bool) -> Self {
        self.always_show_scrollbar = always;
        self
    }

    /// Makes the area keyboard-scrollable: it can take focus (a press on empty space of the area
    /// focuses it; a press on a control inside does not) and, while it is the focused element,
    /// `Up`/`Down` (and `Left`/`Right` on a horizontal axis) scroll a line, `PageUp`/`PageDown`
    /// (and `Space`/`Shift+Space`) a page, `Home`/`End` jump to the ends. The focused area shows an
    /// inset ring after keyboard input. `false` by default: a scrolling sidebar must not steal the
    /// terminal's focus on a click.
    pub fn keyboard(mut self, on: bool) -> Self {
        self.keyboard = on;
        self
    }

    /// With [`keyboard`](Self::keyboard): also reachable with `Tab` (`false` by default).
    pub fn tab_stop(mut self, on: bool) -> Self {
        self.tab_stop = on;
        self
    }

    /// Uses the host's own `FocusHandle` for the keyboard scrolling instead of an internal one
    /// (implies [`keyboard`](Self::keyboard)): the keys act while that handle is the focused element.
    pub fn track_focus(mut self, handle: &gpui::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self.keyboard = true;
        self
    }
}

impl Styled for ScrollArea {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl ParentElement for ScrollArea {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ScrollArea {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = self.theme;
        let c = theme.colors;
        let axis = self.axis;
        let always_show = self.always_show_scrollbar;

        let handle = match self.scroll_handle {
            Some(h) => h,
            None => {
                let handle_key = ElementId::NamedChild(
                    Box::new(self.id.clone()),
                    SharedString::new_static("scroll-handle"),
                );
                window
                    .use_keyed_state(handle_key, cx, |_, _| ScrollHandle::new())
                    .read(cx)
                    .clone()
            }
        };

        let handle_for_keys = handle.clone();
        let focus_handle = if self.keyboard {
            Some(match self.focus.clone() {
                Some(h) => h,
                None => {
                    let tab_stop = self.tab_stop;
                    let key = ElementId::NamedChild(
                        Box::new(self.id.clone()),
                        SharedString::new_static("scroll-focus"),
                    );
                    window
                        .use_keyed_state(key, cx, move |_, cx| {
                            cx.focus_handle().tab_index(0).tab_stop(tab_stop)
                        })
                        .read(cx)
                        .clone()
                }
            })
        } else {
            None
        };
        let state_key = ElementId::NamedChild(
            Box::new(self.id.clone()),
            SharedString::new_static("scroll-ui-state"),
        );
        let ui_state =
            window.use_keyed_state(state_key, cx, |_, _| ScrollUiState::new(always_show));

        // Advance active smooth scroll-to-top tween, cancelling if an external wheel/drag moved it.
        let current_y = f32::from(handle.offset().y);
        let tween_step = ui_state.update(cx, |s, _| {
            if let Some(tw) = &s.scroll_tween {
                let external_move = s
                    .scroll_tween_last_y
                    .is_some_and(|last| (current_y - last).abs() > 1.0);
                if external_move {
                    s.scroll_tween = None;
                    s.scroll_tween_last_y = None;
                    None
                } else {
                    let next = tw.tick(window);
                    let running = tw.is_running();
                    if running {
                        s.scroll_tween_last_y = Some(next);
                    } else {
                        s.scroll_tween = None;
                        s.scroll_tween_last_y = None;
                    }
                    Some((next, running))
                }
            } else {
                None
            }
        });
        if let Some((next_y, running)) = tween_step {
            let target_y = if running { next_y } else { 0.0 };
            let cur = handle.offset();
            handle.set_offset(point(cur.x, px(target_y)));
        }

        let effective_y = -f32::from(handle.offset().y);
        let show_to_top = self.to_top
            && matches!(axis, ScrollAxis::Vertical | ScrollAxis::Both)
            && effective_y > f32::from(self.to_top_threshold);

        let (to_top_mounted, to_top_entered_at, to_top_leaving_at, has_h_overflow) = ui_state
            .update(cx, |s, _| {
                if always_show && s.bar_opacity.target() < 1.0 {
                    s.bar_opacity.set(1.0);
                }
                if show_to_top && (!s.to_top_visible || s.to_top_leaving_at.is_some()) {
                    s.to_top_visible = true;
                    s.to_top_leaving_at = None;
                    s.to_top_entered_at = if motion::reduced_motion() {
                        None
                    } else {
                        Some(motion::now())
                    };
                } else if !show_to_top && s.to_top_visible {
                    s.to_top_entered_at = None;
                    if motion::reduced_motion() {
                        s.to_top_visible = false;
                        s.to_top_leaving_at = None;
                    } else if s.to_top_leaving_at.is_none() {
                        s.to_top_leaving_at = Some(motion::now());
                    }
                }
                if s.to_top_leaving_at.is_some() && motion::exit_done(s.to_top_leaving_at) {
                    s.to_top_visible = false;
                    s.to_top_leaving_at = None;
                }
                let has_h = matches!(axis, ScrollAxis::Horizontal | ScrollAxis::Both)
                    && f32::from(handle.max_offset().width) > 0.5;
                (
                    s.to_top_visible,
                    s.to_top_entered_at,
                    s.to_top_leaving_at,
                    has_h,
                )
            });

        let vp_style = split_viewport_style(self.base.style());
        // The viewport carries the padding, and a box can never be smaller than its own padding.
        // When the column gives the area no room at all (a big `flex_none` sibling), the viewport
        // would overflow the clipped outer box: its wheel hitbox is cut away and nothing scrolls.
        // Make the outer box at least as big as that padding so the viewport always fits in it.
        {
            let rem = window.rem_size();
            let to_px = |l: &Option<gpui::DefiniteLength>| match l {
                Some(gpui::DefiniteLength::Absolute(a)) => f32::from(a.to_pixels(rem)),
                _ => 0.0,
            };
            let pad_y = to_px(&vp_style.padding.top) + to_px(&vp_style.padding.bottom);
            let pad_x = to_px(&vp_style.padding.left) + to_px(&vp_style.padding.right);
            let min = &mut self.base.style().min_size;
            let user_px = |l: &Option<gpui::Length>| match l {
                Some(gpui::Length::Definite(gpui::DefiniteLength::Absolute(a))) => {
                    f32::from(a.to_pixels(rem))
                }
                _ => 0.0,
            };
            if pad_y > 0.0 {
                min.height = Some(px(user_px(&min.height).max(pad_y)).into());
            }
            if pad_x > 0.0 {
                min.width = Some(px(user_px(&min.width).max(pad_x)).into());
            }
        }
        let vp_id = ElementId::NamedChild(
            Box::new(self.id.clone()),
            SharedString::new_static("viewport"),
        );
        let mut viewport = div()
            .id(vp_id)
            .flex_1()
            .size_full()
            .min_h_0()
            .min_w_0()
            .track_scroll(&handle);
        *viewport.style() = merge_viewport_style(viewport.style(), vp_style);
        let viewport = match axis {
            ScrollAxis::Vertical => viewport.overflow_x_hidden().overflow_y_scroll(),
            ScrollAxis::Horizontal => viewport.overflow_x_scroll().overflow_y_hidden(),
            ScrollAxis::Both => viewport.overflow_scroll(),
        }
        .children(self.children);

        let overlay = scroll_overlay(
            handle.clone(),
            ui_state.clone(),
            OverlayCfg {
                axis,
                always_show,
                fade: self.fade_edges.then(|| self.fade_color.unwrap_or(c.bg)),
                colors: c,
                focus: focus_handle.clone().map(|h| (h, theme.focus_ring())),
            },
        );

        let to_top_btn = to_top_mounted.then(|| {
            build_to_top_button(
                &self.id,
                &theme,
                has_h_overflow,
                to_top_entered_at,
                to_top_leaving_at,
                handle,
                ui_state,
                window,
                cx,
            )
        });

        let key_handle = handle_for_keys;
        self.base
            .id(self.id)
            .relative()
            .overflow_hidden()
            .flex()
            .flex_col()
            .when_some(focus_handle, |d, fh| {
                let fh_key = fh.clone();
                d.track_focus(&fh)
                    .on_action(|_: &focus::FocusNext, window, _| window.focus_next())
                    .on_action(|_: &focus::FocusPrev, window, _| window.focus_prev())
                    .on_key_down(move |ev, window, cx| {
                        // Only while the area itself is the focused element: a text field
                        // inside keeps its own keys.
                        if fh_key.is_focused(window)
                            && scroll_by_key(
                                &key_handle,
                                &ev.keystroke.key,
                                ev.keystroke.modifiers,
                                axis,
                            )
                        {
                            cx.stop_propagation();
                            window.refresh();
                        }
                    })
            })
            .child(viewport)
            .child(overlay)
            .when_some(to_top_btn, |d, btn| d.child(btn))
    }
}

/// The scrollbar of `ScrollArea` on its own, for any scrolling box that exposes a [`ScrollHandle`]
/// (a `div().overflow_y_scroll().track_scroll(&handle)`, or the `base_handle` of a
/// `UniformListScrollHandle`): same rails, thumb, hover swell and drag as the area's. It paints
/// nothing and takes no layout space when the content fits.
///
/// Put it as a child of a `relative()` box that clips the scrolling one; it covers that box
/// (`absolute`, inset 0). [`VirtualList`](crate::VirtualList) already does this.
///
/// ```ignore
/// div().relative().h(px(300.0))
///     .child(div().id("log").size_full().overflow_y_scroll().track_scroll(&handle).children(rows))
///     .child(Scrollbar::new("log-bar", &theme, handle.clone()))
/// ```
#[derive(IntoElement)]
pub struct Scrollbar {
    id: ElementId,
    theme: Theme,
    handle: ScrollHandle,
    axis: ScrollAxis,
    always_show: bool,
}

impl Scrollbar {
    /// A vertical scrollbar over the box scrolled by `handle`.
    pub fn new(id: impl Into<ElementId>, theme: &Theme, handle: ScrollHandle) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            handle,
            axis: ScrollAxis::Vertical,
            always_show: false,
        }
    }

    /// Which axes get a bar (`Vertical` by default).
    pub fn axis(mut self, axis: ScrollAxis) -> Self {
        self.axis = axis;
        self
    }

    /// Keeps the bar visible without hover (`false` by default).
    pub fn always_show(mut self, always: bool) -> Self {
        self.always_show = always;
        self
    }
}

impl RenderOnce for Scrollbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = ElementId::NamedChild(
            Box::new(self.id),
            SharedString::new_static("scrollbar-state"),
        );
        let always = self.always_show;
        let state = window.use_keyed_state(key, cx, move |_, _| ScrollUiState::new(always));
        state.update(cx, |s, _| {
            if always && s.bar_opacity.target() < 1.0 {
                s.bar_opacity.set(1.0);
            }
        });
        scroll_overlay(
            self.handle,
            state,
            OverlayCfg {
                axis: self.axis,
                always_show: always,
                fade: None,
                colors: self.theme.colors,
                focus: None,
            },
        )
    }
}

/// Everything the scrollbar overlay needs besides the handle and its state.
#[derive(Clone)]
pub(crate) struct OverlayCfg {
    pub axis: ScrollAxis,
    pub always_show: bool,
    /// Edge-fade color (`None`: no fades).
    pub fade: Option<Rgba>,
    pub colors: mk_theme::Colors,
    /// Keyboard focus to mark with an inset ring (`None`: no ring) and the ring color.
    pub focus: Option<(gpui::FocusHandle, Rgba)>,
}

/// The overlay layer of a scrolling box: scrollbars (drag, track click, hover), edge fades and the
/// keyboard-focus ring. Place it as the last child of a `relative` box that has the same
/// `handle` on its scroll viewport. Shared by [`ScrollArea`], [`Scrollbar`] and `VirtualList`.
pub(crate) fn scroll_overlay(
    handle: ScrollHandle,
    state: gpui::Entity<ScrollUiState>,
    cfg: OverlayCfg,
) -> impl IntoElement {
    let OverlayCfg {
        axis,
        always_show,
        fade,
        colors: c,
        focus,
    } = cfg;
    let fade_edges = fade.is_some();
    let fade_rgb = fade.unwrap_or(c.bg);
    let handle_prepaint = handle.clone();
    let handle_paint = handle;
    let state_paint = state;
    canvas(
        move |_, window, _| {
            let vp_bounds = handle_prepaint.bounds();
            let max_offset = handle_prepaint.max_offset();
            let offset = handle_prepaint.offset();
            let (v_bar, h_bar) = compute_bars(vp_bounds, max_offset, offset, axis);
            let v_hitbox = v_bar.map(|b| {
                window.insert_hitbox(b.rail_bounds, HitboxBehavior::BlockMouseExceptScroll)
            });
            let h_hitbox = h_bar.map(|b| {
                window.insert_hitbox(b.rail_bounds, HitboxBehavior::BlockMouseExceptScroll)
            });
            OverlayPrepaint {
                vp_bounds,
                max_offset,
                offset,
                v_bar,
                h_bar,
                v_hitbox,
                h_hitbox,
            }
        },
        move |bounds, prepaint, window, cx| {
            if let Some((fh, ring)) = &focus {
                window.on_mouse_event(|_: &MouseDownEvent, phase, window, _| {
                    if phase == DispatchPhase::Capture
                        && focus::set_input_modality(focus::InputModality::Pointer)
                    {
                        window.refresh();
                    }
                });
                if focus::ring_visible(fh.is_focused(window), focus::input_modality(), false) {
                    // Inset: the box clips what is drawn outside it.
                    window.paint_quad(quad(
                        bounds,
                        Corners::all(px(8.0)),
                        transparent_black(),
                        gpui::Edges::all(px(2.0)),
                        *ring,
                        BorderStyle::Solid,
                    ));
                }
            }
            if let Some(hb) = &prepaint.v_hitbox {
                window.set_cursor_style(CursorStyle::PointingHand, hb);
            }
            if let Some(hb) = &prepaint.h_hitbox {
                window.set_cursor_style(CursorStyle::PointingHand, hb);
            }
            if fade_edges {
                paint_edge_fades(
                    window,
                    prepaint.vp_bounds,
                    prepaint.max_offset,
                    prepaint.offset,
                    axis,
                    fade_rgb,
                );
            }

            let (
                alpha,
                v_rail_alpha,
                h_rail_alpha,
                v_thick,
                h_thick,
                dragging_axis,
                v_hovered,
                h_hovered,
            ) = state_paint.update(cx, |s, _| {
                let a = if always_show {
                    1.0
                } else {
                    s.bar_opacity.tick(window)
                };
                let vr = s.v_rail_opacity.tick(window).clamp(0.0, 1.0);
                let hr = s.h_rail_opacity.tick(window).clamp(0.0, 1.0);
                let vt = s.v_thumb_thickness.tick(window);
                let ht = s.h_thumb_thickness.tick(window);
                (
                    a,
                    vr,
                    hr,
                    vt,
                    ht,
                    s.drag.map(|d| d.axis),
                    s.v_rail_hovered,
                    s.h_rail_hovered,
                )
            });

            if alpha > 0.005 {
                paint_scrollbars(
                    window,
                    prepaint.vp_bounds,
                    prepaint.v_bar,
                    prepaint.h_bar,
                    &c,
                    alpha,
                    v_rail_alpha,
                    h_rail_alpha,
                    v_thick,
                    h_thick,
                    dragging_axis,
                    v_hovered,
                    h_hovered,
                );
            }

            // Register mouse listeners on the window for immediate drag, track click, and hover.
            let st_down = state_paint.clone();
            let h_down = handle_paint.clone();
            let v_bar = prepaint.v_bar;
            let h_bar = prepaint.h_bar;
            let v_hb_down = prepaint.v_hitbox.clone();
            let h_hb_down = prepaint.h_hitbox.clone();
            window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || ev.button != MouseButton::Left {
                    return;
                }
                if let (Some(bar), Some(hb)) = (v_bar, &v_hb_down)
                    && hb.is_hovered(window)
                {
                    let py = f32::from(ev.position.y) - bar.track_start;
                    let in_thumb = py >= bar.thumb_offset && py <= bar.thumb_offset + bar.thumb_len;
                    let grab_offset = if in_thumb {
                        py - bar.thumb_offset
                    } else {
                        let new_scroll = scroll_offset_from_track(
                            py,
                            bar.thumb_len,
                            bar.track_len,
                            bar.max_scroll,
                        );
                        let cur = h_down.offset();
                        h_down.set_offset(point(cur.x, px(-new_scroll)));
                        bar.thumb_len * 0.5
                    };
                    st_down.update(cx, |s, _| {
                        s.scroll_tween = None;
                        s.scroll_tween_last_y = None;
                        s.v_rail_hovered = true;
                        s.drag = Some(DragSession {
                            axis: DragAxis::Vertical,
                            grab_offset,
                            track_start: bar.track_start,
                            track_len: bar.track_len,
                            thumb_len: bar.thumb_len,
                            max_scroll: bar.max_scroll,
                        });
                        s.sync_targets(always_show);
                    });
                    window.prevent_default();
                    cx.stop_propagation();
                    window.refresh();
                    return;
                }
                if let (Some(bar), Some(hb)) = (h_bar, &h_hb_down)
                    && hb.is_hovered(window)
                {
                    let px_pos = f32::from(ev.position.x) - bar.track_start;
                    let in_thumb =
                        px_pos >= bar.thumb_offset && px_pos <= bar.thumb_offset + bar.thumb_len;
                    let grab_offset = if in_thumb {
                        px_pos - bar.thumb_offset
                    } else {
                        let new_scroll = scroll_offset_from_track(
                            px_pos,
                            bar.thumb_len,
                            bar.track_len,
                            bar.max_scroll,
                        );
                        let cur = h_down.offset();
                        h_down.set_offset(point(px(-new_scroll), cur.y));
                        bar.thumb_len * 0.5
                    };
                    st_down.update(cx, |s, _| {
                        s.scroll_tween = None;
                        s.scroll_tween_last_y = None;
                        s.h_rail_hovered = true;
                        s.drag = Some(DragSession {
                            axis: DragAxis::Horizontal,
                            grab_offset,
                            track_start: bar.track_start,
                            track_len: bar.track_len,
                            thumb_len: bar.thumb_len,
                            max_scroll: bar.max_scroll,
                        });
                        s.sync_targets(always_show);
                    });
                    window.prevent_default();
                    cx.stop_propagation();
                    window.refresh();
                }
            });

            let st_move = state_paint.clone();
            let h_move = handle_paint.clone();
            let vp_bounds = prepaint.vp_bounds;
            let has_any_bar = v_bar.is_some() || h_bar.is_some();
            window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let mut changed = false;
                let drag_update = st_move.update(cx, |s, _| {
                    let drag_target = s.drag.map(|session| {
                        let raw_pos = match session.axis {
                            DragAxis::Vertical => f32::from(ev.position.y) - session.track_start,
                            DragAxis::Horizontal => f32::from(ev.position.x) - session.track_start,
                        };
                        let centered = raw_pos - session.grab_offset + session.thumb_len * 0.5;
                        let next = scroll_offset_from_track(
                            centered,
                            session.thumb_len,
                            session.track_len,
                            session.max_scroll,
                        );
                        (session.axis, next)
                    });
                    if has_any_bar {
                        let new_area = vp_bounds.contains(&ev.position);
                        let new_v = v_bar.is_some_and(|b| b.rail_bounds.contains(&ev.position));
                        let new_h = h_bar.is_some_and(|b| b.rail_bounds.contains(&ev.position));
                        if new_area != s.area_hovered
                            || new_v != s.v_rail_hovered
                            || new_h != s.h_rail_hovered
                        {
                            s.area_hovered = new_area;
                            s.v_rail_hovered = new_v;
                            s.h_rail_hovered = new_h;
                            s.sync_targets(always_show);
                            changed = true;
                        }
                    }
                    drag_target
                });
                if let Some((drag_axis, next)) = drag_update {
                    let cur = h_move.offset();
                    match drag_axis {
                        DragAxis::Vertical => h_move.set_offset(point(cur.x, px(-next))),
                        DragAxis::Horizontal => h_move.set_offset(point(px(-next), cur.y)),
                    }
                    changed = true;
                }
                if changed {
                    window.refresh();
                }
            });

            let st_up = state_paint.clone();
            window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || ev.button != MouseButton::Left {
                    return;
                }
                let ended = st_up.update(cx, |s, _| {
                    if s.drag.take().is_some() {
                        s.sync_targets(always_show);
                        true
                    } else {
                        false
                    }
                });
                if ended {
                    window.refresh();
                }
            });

            let st_exit = state_paint.clone();
            window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let left = st_exit.update(cx, |s, _| {
                    if s.drag.is_none() && (s.area_hovered || s.v_rail_hovered || s.h_rail_hovered)
                    {
                        s.area_hovered = false;
                        s.v_rail_hovered = false;
                        s.h_rail_hovered = false;
                        s.sync_targets(always_show);
                        true
                    } else {
                        false
                    }
                });
                if left {
                    window.refresh();
                }
            });

            let st_wheel = state_paint.clone();
            window.on_mouse_event(move |ev: &ScrollWheelEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || !vp_bounds.contains(&ev.position) {
                    return;
                }
                let updated = st_wheel.update(cx, |s, _| {
                    let had_tween = s.scroll_tween.take().is_some();
                    s.scroll_tween_last_y = None;
                    let revealed = if has_any_bar && !s.area_hovered {
                        s.area_hovered = true;
                        s.sync_targets(always_show);
                        true
                    } else {
                        false
                    };
                    had_tween || revealed
                });
                if updated {
                    window.refresh();
                }
            });

            let st_key_cancel = state_paint;
            window.on_key_event(move |_: &KeyDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let cancelled = st_key_cancel.update(cx, |s, _| {
                    let had = s.scroll_tween.take().is_some();
                    s.scroll_tween_last_y = None;
                    had
                });
                if cancelled {
                    window.refresh();
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

fn merge_viewport_style(target: &StyleRefinement, extra: StyleRefinement) -> StyleRefinement {
    let mut merged = target.clone();
    if extra.display.is_some() {
        merged.display = extra.display;
    }
    merged.padding = extra.padding;
    merged.gap = extra.gap;
    if extra.align_items.is_some() {
        merged.align_items = extra.align_items;
    }
    if extra.align_content.is_some() {
        merged.align_content = extra.align_content;
    }
    if extra.justify_content.is_some() {
        merged.justify_content = extra.justify_content;
    }
    if extra.flex_direction.is_some() {
        merged.flex_direction = extra.flex_direction;
    }
    if extra.flex_wrap.is_some() {
        merged.flex_wrap = extra.flex_wrap;
    }
    if extra.text.is_some() {
        merged.text = extra.text;
    }
    merged
}

fn paint_edge_fades(
    window: &mut Window,
    vp_bounds: Bounds<Pixels>,
    max_offset: Size<Pixels>,
    offset: Point<Pixels>,
    axis: ScrollAxis,
    fade_rgb: Rgba,
) {
    let opaque = Rgba { a: 1.0, ..fade_rgb };
    let transparent = Rgba { a: 0.0, ..fade_rgb };

    if matches!(axis, ScrollAxis::Vertical | ScrollAxis::Both) {
        let max_y = f32::from(max_offset.height);
        let scroll_y = (-f32::from(offset.y)).clamp(0.0, max_y);
        let (top_depth, bottom_depth) = edge_fade_depths(scroll_y, max_y, FADE_DEPTH);
        if top_depth > 0.0 {
            window.paint_quad(quad(
                Bounds::new(vp_bounds.origin, size(vp_bounds.size.width, px(top_depth))),
                px(0.0),
                linear_gradient(
                    180.0,
                    linear_color_stop(opaque, 0.0),
                    linear_color_stop(transparent, 1.0),
                ),
                px(0.0),
                transparent_black(),
                BorderStyle::Solid,
            ));
        }
        if bottom_depth > 0.0 {
            window.paint_quad(quad(
                Bounds::new(
                    point(vp_bounds.left(), vp_bounds.bottom() - px(bottom_depth)),
                    size(vp_bounds.size.width, px(bottom_depth)),
                ),
                px(0.0),
                linear_gradient(
                    180.0,
                    linear_color_stop(transparent, 0.0),
                    linear_color_stop(opaque, 1.0),
                ),
                px(0.0),
                transparent_black(),
                BorderStyle::Solid,
            ));
        }
    }

    if matches!(axis, ScrollAxis::Horizontal | ScrollAxis::Both) {
        let max_x = f32::from(max_offset.width);
        let scroll_x = (-f32::from(offset.x)).clamp(0.0, max_x);
        let (left_depth, right_depth) = edge_fade_depths(scroll_x, max_x, FADE_DEPTH);
        if left_depth > 0.0 {
            window.paint_quad(quad(
                Bounds::new(
                    vp_bounds.origin,
                    size(px(left_depth), vp_bounds.size.height),
                ),
                px(0.0),
                linear_gradient(
                    90.0,
                    linear_color_stop(opaque, 0.0),
                    linear_color_stop(transparent, 1.0),
                ),
                px(0.0),
                transparent_black(),
                BorderStyle::Solid,
            ));
        }
        if right_depth > 0.0 {
            window.paint_quad(quad(
                Bounds::new(
                    point(vp_bounds.right() - px(right_depth), vp_bounds.top()),
                    size(px(right_depth), vp_bounds.size.height),
                ),
                px(0.0),
                linear_gradient(
                    90.0,
                    linear_color_stop(transparent, 0.0),
                    linear_color_stop(opaque, 1.0),
                ),
                px(0.0),
                transparent_black(),
                BorderStyle::Solid,
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_scrollbars(
    window: &mut Window,
    vp_bounds: Bounds<Pixels>,
    v_bar: Option<AxisBarMetrics>,
    h_bar: Option<AxisBarMetrics>,
    c: &mk_theme::Colors,
    alpha: f32,
    v_rail_alpha: f32,
    h_rail_alpha: f32,
    v_thick: f32,
    h_thick: f32,
    dragging_axis: Option<DragAxis>,
    v_hovered: bool,
    h_hovered: bool,
) {
    if let Some(bar) = v_bar {
        let dragging = dragging_axis == Some(DragAxis::Vertical);
        let track_alpha = 0.08 * v_rail_alpha * alpha;
        if track_alpha > 0.002 {
            let track_color = Rgba {
                a: track_alpha,
                ..c.text
            };
            let track_left = vp_bounds.right() - px(TRACK_INSET_EDGE + TRACK_THICKNESS);
            window.paint_quad(quad(
                Bounds::new(
                    point(track_left, px(bar.track_start)),
                    size(px(TRACK_THICKNESS), px(bar.track_len)),
                ),
                Corners::all(px(TRACK_THICKNESS * 0.5)),
                track_color,
                px(0.0),
                transparent_black(),
                BorderStyle::Solid,
            ));
        }

        let thumb_color = if dragging {
            Rgba {
                a: 0.90 * alpha,
                ..c.accent
            }
        } else if v_hovered {
            Rgba {
                a: 0.48 * alpha,
                ..c.text
            }
        } else {
            Rgba {
                a: 0.32 * alpha,
                ..c.text
            }
        };
        let center_x = vp_bounds.right() - px(TRACK_INSET_EDGE + TRACK_THICKNESS * 0.5);
        window.paint_quad(quad(
            Bounds::new(
                point(
                    center_x - px(v_thick * 0.5),
                    px(bar.track_start + bar.thumb_offset),
                ),
                size(px(v_thick), px(bar.thumb_len)),
            ),
            Corners::all(px(v_thick * 0.5)),
            thumb_color,
            px(0.0),
            transparent_black(),
            BorderStyle::Solid,
        ));
    }

    if let Some(bar) = h_bar {
        let dragging = dragging_axis == Some(DragAxis::Horizontal);
        let track_alpha = 0.08 * h_rail_alpha * alpha;
        if track_alpha > 0.002 {
            let track_color = Rgba {
                a: track_alpha,
                ..c.text
            };
            let track_top = vp_bounds.bottom() - px(TRACK_INSET_EDGE + TRACK_THICKNESS);
            window.paint_quad(quad(
                Bounds::new(
                    point(px(bar.track_start), track_top),
                    size(px(bar.track_len), px(TRACK_THICKNESS)),
                ),
                Corners::all(px(TRACK_THICKNESS * 0.5)),
                track_color,
                px(0.0),
                transparent_black(),
                BorderStyle::Solid,
            ));
        }

        let thumb_color = if dragging {
            Rgba {
                a: 0.90 * alpha,
                ..c.accent
            }
        } else if h_hovered {
            Rgba {
                a: 0.48 * alpha,
                ..c.text
            }
        } else {
            Rgba {
                a: 0.32 * alpha,
                ..c.text
            }
        };
        let center_y = vp_bounds.bottom() - px(TRACK_INSET_EDGE + TRACK_THICKNESS * 0.5);
        window.paint_quad(quad(
            Bounds::new(
                point(
                    px(bar.track_start + bar.thumb_offset),
                    center_y - px(h_thick * 0.5),
                ),
                size(px(bar.thumb_len), px(h_thick)),
            ),
            Corners::all(px(h_thick * 0.5)),
            thumb_color,
            px(0.0),
            transparent_black(),
            BorderStyle::Solid,
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn build_to_top_button(
    root_id: &ElementId,
    theme: &Theme,
    has_h_overflow: bool,
    entered_at: Option<Instant>,
    leaving_at: Option<Instant>,
    handle: ScrollHandle,
    ui_state: gpui::Entity<ScrollUiState>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let c = theme.colors;
    let to_top_id_str = format!("{root_id}-to-top");
    let to_top_id = ElementId::from(SharedString::from(to_top_id_str.clone()));
    let leaving = leaving_at.is_some();
    let focus_handle = (!leaving).then(|| focus::handle(window, cx, &to_top_id));

    let ps_entity = press_state(window, cx, &to_top_id);
    let ps_val = *ps_entity.read(cx);
    let squashing = is_squashing(ps_val, !leaving);
    let pop_active = !motion::reduced_motion()
        && !leaving
        && entered_at.is_some_and(|start| {
            !Enter::Pop
                .timing()
                .is_done(motion::now().saturating_duration_since(start), 1)
        });

    let bg_rest = c.surface_4;
    let bg_hover = state_layer(c.text, bg_rest, Interaction::Hover);
    let bg_press = state_layer(c.text, bg_rest, Interaction::Press);
    let btn_size = size(px(TO_TOP_SIZE), px(TO_TOP_SIZE));

    let ps_down = ps_entity;
    let mut el = div()
        .id(to_top_id.clone())
        .occlude()
        .when(squashing.is_some() || pop_active, |d| d.size_full())
        .when(squashing.is_none() && !pop_active, |d| {
            d.size(px(TO_TOP_SIZE))
        })
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(bg_rest)
        .border_1()
        .border_color(c.outline_soft)
        .shadow(elevation::shadow(theme))
        .child(icon(Icon::ToTop, 16.0, c.text));

    if !leaving {
        el = el
            .cursor_pointer()
            .hover(move |s| s.bg(bg_hover))
            .active(move |s| s.bg(bg_press))
            .on_click(move |_, window, cx| {
                let cur = handle.offset();
                if motion::reduced_motion() {
                    handle.set_offset(point(cur.x, px(0.0)));
                    ui_state.update(cx, |s, _| {
                        s.scroll_tween = None;
                        s.scroll_tween_last_y = None;
                    });
                    window.refresh();
                } else {
                    let mut tw = Tween::new(f32::from(cur.y));
                    tw.to(0.0, GLIDE_DURATION, ease::SIGNATURE);
                    ui_state.update(cx, |s, _| {
                        s.scroll_tween = Some(tw);
                        s.scroll_tween_last_y = Some(f32::from(cur.y));
                    });
                    window.refresh();
                }
            })
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                ps_down.update(cx, |s, _| {
                    s.pressed_at = Some(motion::now());
                    s.last_size = Some(btn_size);
                });
                window.refresh();
            });
    }

    let el = crate::layout_probe::mark(
        el,
        crate::layout_probe::BoxKind::Widget,
        to_top_id_str,
        false,
    );
    let wired = focus::wire(
        el,
        focus_handle,
        &to_top_id,
        TO_TOP_SIZE * 0.5,
        theme.focus_ring(),
    );
    let pressed = if let Some(sz) = squashing {
        motion::press_squash(wired, sz, ps_val.pressed_at).into_any_element()
    } else {
        wired.into_any_element()
    };
    let animated = if leaving {
        motion::exit(pressed, Exit::Down, leaving_at)
    } else {
        motion::enter_sized(pressed, Enter::Pop, btn_size, 0, entered_at)
    };

    div()
        .absolute()
        .right(px(20.0))
        .bottom(px(if has_h_overflow { 22.0 } else { 16.0 }))
        .child(animated)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{
        AnyElement, Context, Modifiers, MouseButton, Render, TestAppContext, VisualTestContext,
        Window, div, point, px,
    };
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing as mtest;
    use crate::testing;

    type BuildFn = Box<dyn Fn(&mut Window, &mut Context<Host>) -> AnyElement>;

    struct Host {
        build: BuildFn,
    }

    impl Render for Host {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(440.0))
                .h(px(360.0))
                .p(px(20.0))
                .child((self.build)(window, cx))
        }
    }

    fn open_host(
        cx: &mut TestAppContext,
        build: impl Fn(&mut Window, &mut Context<Host>) -> AnyElement + 'static,
    ) -> (gpui::Entity<Host>, &mut VisualTestContext) {
        testing::open_window(cx, |_, _| Host {
            build: Box::new(build),
        })
    }

    #[test]
    fn thumb_metrics_none_without_overflow_and_clamps_with_overflow() {
        assert_eq!(
            scrollbar_thumb_metrics(200.0, 200.0, 0.0, 200.0, 24.0),
            None
        );
        assert_eq!(
            scrollbar_thumb_metrics(200.0, 200.5, 0.0, 200.0, 24.0),
            None
        );
        assert_eq!(scrollbar_thumb_metrics(0.0, 500.0, 0.0, 200.0, 24.0), None);
        assert_eq!(scrollbar_thumb_metrics(200.0, 500.0, 0.0, 0.0, 24.0), None);

        // Proportional thumb and offset.
        let (off0, len) = scrollbar_thumb_metrics(200.0, 1000.0, 0.0, 200.0, 24.0).unwrap();
        assert!((len - 40.0).abs() < 1e-4);
        assert!((off0 - 0.0).abs() < 1e-4);

        let (off_mid, len_mid) =
            scrollbar_thumb_metrics(200.0, 1000.0, 400.0, 200.0, 24.0).unwrap();
        assert!((len_mid - 40.0).abs() < 1e-4);
        assert!((off_mid - 80.0).abs() < 1e-4);

        let (off_end, len_end) =
            scrollbar_thumb_metrics(200.0, 1000.0, 9999.0, 200.0, 24.0).unwrap();
        assert!((len_end - 40.0).abs() < 1e-4);
        assert!((off_end + len_end - 200.0).abs() < 1e-4);

        // Min thumb respected for very large content.
        let (off_min, len_min) =
            scrollbar_thumb_metrics(100.0, 10_000.0, 9900.0, 100.0, 24.0).unwrap();
        assert!((len_min - 24.0).abs() < 1e-4);
        assert!((off_min - 76.0).abs() < 1e-4);
    }

    #[test]
    fn offset_from_track_maps_and_clamps_proportionally() {
        assert_eq!(scroll_offset_from_track(0.0, 40.0, 200.0, 800.0), 0.0);
        assert_eq!(scroll_offset_from_track(20.0, 40.0, 200.0, 800.0), 0.0);
        assert!((scroll_offset_from_track(100.0, 40.0, 200.0, 800.0) - 400.0).abs() < 1e-4);
        assert_eq!(scroll_offset_from_track(180.0, 40.0, 200.0, 800.0), 800.0);
        assert_eq!(scroll_offset_from_track(250.0, 40.0, 200.0, 800.0), 800.0);
        assert_eq!(scroll_offset_from_track(50.0, 40.0, 40.0, 800.0), 0.0);
        assert_eq!(scroll_offset_from_track(50.0, 40.0, 200.0, 0.0), 0.0);
    }

    #[test]
    fn edge_fade_depths_only_fade_when_overflow_remains() {
        assert_eq!(edge_fade_depths(0.0, 0.0, 24.0), (0.0, 0.0));
        assert_eq!(edge_fade_depths(0.0, 400.0, 24.0), (0.0, 24.0));
        assert_eq!(edge_fade_depths(10.0, 400.0, 24.0), (10.0, 24.0));
        assert_eq!(edge_fade_depths(200.0, 400.0, 24.0), (24.0, 24.0));
        assert_eq!(edge_fade_depths(390.0, 400.0, 24.0), (24.0, 10.0));
        assert_eq!(edge_fade_depths(400.0, 400.0, 24.0), (24.0, 0.0));
    }

    #[gpui::test]
    fn track_click_and_immediate_thumb_drag_scroll_and_settle_idle(cx: &mut TestAppContext) {
        let _reduced = mtest::reduced_motion_override(false);
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let handle = ScrollHandle::new();
        let h_view = handle.clone();

        let (_host, vcx) = open_host(cx, move |_, _| {
            ScrollArea::new("sa-drag", &t)
                .track_scroll(h_view.clone())
                .always_show_scrollbar(true)
                .w(px(260.0))
                .h(px(160.0))
                .children((0..30).map(|i| {
                    div()
                        .h(px(30.0))
                        .flex()
                        .items_center()
                        .child(format!("Row {i}"))
                }))
                .into_any_element()
        });

        mtest::assert_idle(vcx);
        assert_eq!(handle.offset().y, px(0.0));

        let vp = handle.bounds();
        assert!(f32::from(handle.max_offset().height) > 500.0);

        // Thumb starts at the top of the vertical rail. Grab it and drag immediately by +40 px.
        let rail_x = vp.right() - px(6.0);
        let thumb_start_y = vp.top() + px(RAIL_END_INSET + 6.0);
        vcx.simulate_mouse_down(
            point(rail_x, thumb_start_y),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.run_until_parked();

        vcx.simulate_mouse_move(
            point(rail_x, thumb_start_y + px(40.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.run_until_parked();
        let after_drag = -f32::from(handle.offset().y);
        assert!(
            after_drag > 100.0,
            "immediate thumb drag should scroll content, got {after_drag}"
        );

        vcx.simulate_mouse_up(
            point(rail_x, thumb_start_y + px(40.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.run_until_parked();
        mtest::settle(vcx);
        mtest::assert_idle(vcx);

        // Clicking directly near the bottom of the rail jumps toward max_offset.
        let track_bottom_click = point(rail_x, vp.bottom() - px(RAIL_END_INSET + 4.0));
        testing::click_at(vcx, track_bottom_click);
        vcx.run_until_parked();
        let after_click = -f32::from(handle.offset().y);
        assert!(
            after_click > after_drag + 100.0,
            "track click near bottom should jump further down ({after_click} vs {after_drag})"
        );

        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn horizontal_track_click_drag_and_hover_widen_settle_idle(cx: &mut TestAppContext) {
        let _reduced = mtest::reduced_motion_override(false);
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let handle = ScrollHandle::new();
        let h_view = handle.clone();

        let (_host, vcx) = open_host(cx, move |_, _| {
            ScrollArea::new("sa-horiz", &t)
                .track_scroll(h_view.clone())
                .axis(ScrollAxis::Horizontal)
                .fade_edges(true)
                .w(px(220.0))
                .h(px(72.0))
                .flex()
                .flex_row()
                .gap(px(8.0))
                .children((0..20).map(|i| {
                    div()
                        .flex_none()
                        .w(px(64.0))
                        .h(px(36.0))
                        .child(format!("Tag {i}"))
                }))
                .into_any_element()
        });

        mtest::assert_idle(vcx);
        let vp = handle.bounds();
        assert!(f32::from(handle.max_offset().width) > 400.0);

        // Hover over the horizontal rail -> bar opacity + thumb widen 6 -> 10 px, then settle idle.
        let rail_y = vp.bottom() - px(6.0);
        let thumb_start_x = vp.left() + px(RAIL_END_INSET + 6.0);
        vcx.simulate_mouse_move(point(thumb_start_x, rail_y), None, Modifiers::none());
        vcx.run_until_parked();
        mtest::settle(vcx);
        mtest::assert_idle(vcx);

        // Immediate horizontal thumb drag.
        vcx.simulate_mouse_down(
            point(thumb_start_x, rail_y),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.run_until_parked();
        vcx.simulate_mouse_move(
            point(thumb_start_x + px(50.0), rail_y),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.run_until_parked();
        let after_drag = -f32::from(handle.offset().x);
        assert!(
            after_drag > 100.0,
            "horizontal thumb drag should scroll content, got {after_drag}"
        );
        vcx.simulate_mouse_up(
            point(thumb_start_x + px(50.0), rail_y),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.run_until_parked();

        // Click near right end of horizontal rail.
        testing::click_at(vcx, point(vp.right() - px(RAIL_END_INSET + 4.0), rail_y));
        vcx.run_until_parked();
        let after_click = -f32::from(handle.offset().x);
        assert!(after_click > after_drag + 50.0);

        // Move pointer away -> bar fades out and settles idle.
        vcx.simulate_mouse_move(point(px(2.0), px(2.0)), None, Modifiers::none());
        vcx.run_until_parked();
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn fade_edges_renders_at_top_middle_and_bottom_and_stays_idle(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let handle = ScrollHandle::new();
        let h_view = handle.clone();

        let (_host, vcx) = open_host(cx, move |_, _| {
            ScrollArea::new("sa-fade", &t)
                .track_scroll(h_view.clone())
                .axis(ScrollAxis::Both)
                .fade_edges(true)
                .w(px(200.0))
                .h(px(140.0))
                .child(div().w(px(480.0)).h(px(520.0)).child("Big surface"))
                .into_any_element()
        });

        mtest::assert_idle(vcx);
        let max_y = f32::from(handle.max_offset().height);
        let max_x = f32::from(handle.max_offset().width);
        assert!(max_y > 300.0 && max_x > 200.0);

        // Middle: both top/bottom and left/right have remaining overflow.
        handle.set_offset(point(px(-100.0), px(-150.0)));
        mtest::render_frame(vcx);
        mtest::assert_idle(vcx);

        // End: reached bottom-right corner.
        handle.set_offset(point(px(-max_x), px(-max_y)));
        mtest::render_frame(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn to_top_appears_above_threshold_glides_home_and_respects_reduced_motion(
        cx: &mut TestAppContext,
    ) {
        let _reduced = mtest::reduced_motion_override(false);
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let handle = ScrollHandle::new();
        let h_view = handle.clone();

        let (_host, vcx) = open_host(cx, move |_, _| {
            ScrollArea::new("sa-top", &t)
                .track_scroll(h_view.clone())
                .fade_edges(true)
                .to_top(true)
                .to_top_threshold(px(120.0))
                .w(px(280.0))
                .h(px(180.0))
                .children((0..30).map(|i| {
                    div()
                        .h(px(30.0))
                        .flex()
                        .items_center()
                        .child(format!("Item {i}"))
                }))
                .into_any_element()
        });

        mtest::assert_idle(vcx);
        assert!(testing::bounds_of(vcx, "sa-top-to-top").is_none());

        // Scroll past 120 px threshold -> to_top button pops in and settles to idle.
        handle.set_offset(point(px(0.0), px(-300.0)));
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
        assert!(
            testing::bounds_of(vcx, "sa-top-to-top").is_some(),
            "to_top button should appear when scrolled past threshold"
        );

        // Click to_top -> smoothly glides back to 0.0 and settles idle.
        testing::click_id(vcx, "sa-top-to-top");
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
        assert!((f32::from(handle.offset().y)).abs() < 0.5);

        // Under reduced_motion, clicking to_top returns to 0.0 immediately with 0 extra frames.
        let _reduced_on = mtest::reduced_motion_override(true);
        handle.set_offset(point(px(0.0), px(-300.0)));
        mtest::render_frame(vcx);
        mtest::assert_idle(vcx);

        let probe = mtest::FrameProbe::start();
        testing::click_id(vcx, "sa-top-to-top");
        assert_eq!(handle.offset().y, px(0.0));
        mtest::assert_idle(vcx);
        probe.assert_none("reduced motion to_top");
    }

    #[gpui::test]
    fn layout_audit_passes_on_vertical_scroll_area(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let mounted = Rc::new(Cell::new(false));
        let mounted_view = mounted.clone();

        let (_host, vcx) = testing::open_window(cx, move |_, _| Host {
            build: Box::new(move |_, _| {
                mounted_view.set(true);
                let root =
                    div()
                        .w(px(360.0))
                        .p(px(16.0))
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            ScrollArea::new("sa-audit", &t)
                                .fade_edges(true)
                                .to_top(true)
                                .always_show_scrollbar(true)
                                .w_full()
                                .h(px(200.0))
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .children((0..12).map(|i| {
                                    div().h(px(28.0)).flex().items_center().child(
                                        div().whitespace_nowrap().child(format!("Entry {i}")),
                                    )
                                })),
                        );
                mark(root, BoxKind::Region, "root", false).into_any_element()
            }),
        });

        assert!(mounted.get());
        let frame = measure(vcx, 440.0, 360.0);
        let mut bad = Vec::new();
        let at = |what: &str| what.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "layout audit failed: {bad:?}");
        mtest::assert_idle(vcx);
    }

    /// Mounts a `flex_1` [`ScrollArea`] (40 rows, 4 px padding) next to `sibling` in a 320 px
    /// column and hands the handle plus the window to `check` once laid out.
    fn in_column(
        cx: &mut TestAppContext,
        sibling: impl Fn() -> AnyElement + 'static,
        check: impl FnOnce(&mut VisualTestContext, &ScrollHandle),
    ) {
        let t = Theme::dark();
        let handle = ScrollHandle::new();
        let h_view = handle.clone();
        let (_host, vcx) = open_host(cx, move |_, _| {
            let area = ScrollArea::new("sa-col", &t)
                .track_scroll(h_view.clone())
                .p(px(4.0))
                .w_full()
                .flex_1()
                .min_h_0()
                .children((0..40).map(|i| div().h(px(24.0)).child(format!("Row {i}"))));
            div()
                .size_full()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(sibling())
                .child(area)
                .into_any_element()
        });
        vcx.run_until_parked();
        check(vcx, &handle);
    }

    #[gpui::test]
    fn flex_1_scroll_area_next_to_a_big_flex_none_sibling_gets_the_leftover_height(
        cx: &mut TestAppContext,
    ) {
        // 320 px column, 200 px sibling, 8 px gap: 112 px for the area.
        in_column(
            cx,
            || {
                div()
                    .flex_none()
                    .h(px(200.0))
                    .child("commit block")
                    .into_any_element()
            },
            |vcx, handle| {
                let h = f32::from(handle.bounds().size.height);
                assert!((h - 112.0).abs() < 1.0, "viewport is {h}px, expected 112");
                assert!(f32::from(handle.max_offset().height) > 500.0);
                testing::wheel_at(vcx, handle.bounds().center(), -100.0);
                assert_eq!(handle.offset().y, px(-100.0));
            },
        );
    }

    #[gpui::test]
    fn flex_1_scroll_area_next_to_a_flex_1_sibling_splits_the_column(cx: &mut TestAppContext) {
        in_column(
            cx,
            || div().flex_1().min_h_0().child("other").into_any_element(),
            |_, handle| {
                let h = f32::from(handle.bounds().size.height);
                assert!((h - 156.0).abs() < 1.0, "viewport is {h}px, expected 156");
            },
        );
    }

    #[gpui::test]
    fn scroll_area_squeezed_to_nothing_by_a_flex_none_sibling_still_takes_the_wheel(
        cx: &mut TestAppContext,
    ) {
        // 320 px column, 312 px sibling, 8 px gap: zero px are left for the area. Its 4 + 4 px
        // padding must not push the viewport out of its clipped outer box (that cut the wheel
        // hitbox away: the list showed an 8 px sliver that ignored the wheel).
        in_column(
            cx,
            || {
                div()
                    .flex_none()
                    .h(px(312.0))
                    .child("commit block")
                    .into_any_element()
            },
            |vcx, handle| {
                let h = f32::from(handle.bounds().size.height);
                assert!(h >= 7.5, "viewport smaller than its padding: {h}px");
                testing::wheel_at(vcx, handle.bounds().center(), -100.0);
                assert_eq!(
                    handle.offset().y,
                    px(-100.0),
                    "the wheel must reach the viewport"
                );
            },
        );
    }

    #[gpui::test]
    fn the_wheel_scrolls_the_area_over_buttons_and_rows(cx: &mut TestAppContext) {
        use crate::{Button, Chip, GhostButton, ListRow, Pill};
        let t = Theme::dark();
        let handle = ScrollHandle::new();
        let h_view = handle.clone();
        let (_host, vcx) = open_host(cx, move |_, _| {
            ScrollArea::new("sa-wheel", &t)
                .track_scroll(h_view.clone())
                .w(px(400.0))
                .h(px(300.0))
                .child(Button::primary("w-primary", &t, "Primary").on_click(|_, _, _| {}))
                .child(GhostButton::new("w-ghost", &t, "Ghost").on_click(|_, _, _| {}))
                .child(Pill::new("w-pill", &t).label("Pill").on_click(|_, _, _| {}))
                .child(Chip::new("w-chip", &t, "Chip").on_click(|_, _, _| {}))
                .child(
                    ListRow::new("w-row", &t)
                        .title("A row")
                        .on_click(|_, _, _| {}),
                )
                .children((0..30).map(|i| div().h(px(30.0)).child(format!("Row {i}"))))
                .into_any_element()
        });
        vcx.run_until_parked();
        for (n, id) in ["w-primary", "w-ghost", "w-pill", "w-chip", "w-row"]
            .into_iter()
            .enumerate()
        {
            let b = testing::bounds_of(vcx, id).unwrap_or_else(|| panic!("no `{id}`"));
            testing::wheel_at(vcx, b.center(), -10.0);
            assert_eq!(
                handle.offset().y,
                px(-10.0 * (n as f32 + 1.0)),
                "the wheel over `{id}` must scroll the enclosing ScrollArea"
            );
        }
    }

    #[gpui::test]
    fn a_passthrough_button_keeps_the_wheel(cx: &mut TestAppContext) {
        use crate::Button;
        let t = Theme::dark();
        let handle = ScrollHandle::new();
        let h_view = handle.clone();
        let (_host, vcx) = open_host(cx, move |_, _| {
            ScrollArea::new("sa-pass", &t)
                .track_scroll(h_view.clone())
                .w(px(400.0))
                .h(px(200.0))
                .child(Button::ghost("p-btn", &t, "Go").passthrough(true))
                .children((0..30).map(|i| div().h(px(30.0)).child(format!("Row {i}"))))
                .into_any_element()
        });
        vcx.run_until_parked();
        let b = testing::bounds_of(vcx, "p-btn").expect("button");
        testing::wheel_at(vcx, b.center(), -50.0);
        assert_eq!(handle.offset().y, px(-50.0));
    }

    #[test]
    fn scroll_keys_map_to_offsets_and_clamp() {
        use gpui::{Modifiers, size};
        let vp = size(px(300.0), px(200.0));
        let max = size(px(500.0), px(1000.0));
        let key = |k: &str, m: Modifiers, off: (f32, f32), axis| {
            key_scroll_target(k, m, point(px(off.0), px(off.1)), vp, max, axis)
                .map(|p| (f32::from(p.x), f32::from(p.y)))
        };
        let none = Modifiers::none();
        let v = ScrollAxis::Vertical;
        assert_eq!(key("down", none, (0.0, 0.0), v), Some((0.0, -40.0)));
        assert_eq!(key("up", none, (0.0, -100.0), v), Some((0.0, -60.0)));
        assert_eq!(key("up", none, (0.0, 0.0), v), Some((0.0, 0.0)));
        assert_eq!(key("pagedown", none, (0.0, 0.0), v), Some((0.0, -180.0)));
        assert_eq!(key("pageup", none, (0.0, -100.0), v), Some((0.0, 0.0)));
        assert_eq!(key("end", none, (0.0, 0.0), v), Some((0.0, -1000.0)));
        assert_eq!(key("home", none, (0.0, -500.0), v), Some((0.0, 0.0)));
        assert_eq!(
            key("pagedown", none, (0.0, -900.0), v),
            Some((0.0, -1000.0))
        );
        assert_eq!(key("space", none, (0.0, 0.0), v), Some((0.0, -180.0)));
        let shift = Modifiers {
            shift: true,
            ..Modifiers::none()
        };
        assert_eq!(key("space", shift, (0.0, -300.0), v), Some((0.0, -120.0)));
        let ctrl = Modifiers {
            control: true,
            ..Modifiers::none()
        };
        assert_eq!(key("end", ctrl, (0.0, 0.0), v), None);
        assert_eq!(key("a", none, (0.0, 0.0), v), None);
        assert_eq!(key("left", none, (0.0, 0.0), v), None);
        let h = ScrollAxis::Horizontal;
        assert_eq!(key("right", none, (0.0, 0.0), h), Some((-40.0, 0.0)));
        assert_eq!(key("down", none, (0.0, 0.0), h), None);
        assert_eq!(key("end", none, (0.0, 0.0), h), Some((-500.0, 0.0)));
        let both = ScrollAxis::Both;
        assert_eq!(key("down", none, (0.0, 0.0), both), Some((0.0, -40.0)));
        assert_eq!(key("right", none, (0.0, 0.0), both), Some((-40.0, 0.0)));
    }

    #[gpui::test]
    fn a_keyboard_area_scrolls_with_page_and_home_end_once_focused(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let handle = ScrollHandle::new();
        let h_view = handle.clone();
        let (_host, vcx) = open_host(cx, move |_, _| {
            ScrollArea::new("sa-keys", &t)
                .track_scroll(h_view.clone())
                .keyboard(true)
                .w(px(300.0))
                .h(px(200.0))
                .children((0..40).map(|i| div().h(px(30.0)).child(format!("Row {i}"))))
                .into_any_element()
        });
        vcx.run_until_parked();
        // Not focused: keys do nothing.
        testing::press(vcx, "pagedown");
        assert_eq!(handle.offset().y, px(0.0), "an unfocused area ignores keys");

        // A press on empty space of the area focuses it.
        let b = handle.bounds();
        testing::click_at(vcx, point(b.left() + px(20.0), b.top() + px(20.0)));
        vcx.run_until_parked();
        testing::press(vcx, "pagedown");
        assert_eq!(handle.offset().y, px(-180.0));
        testing::press(vcx, "down");
        assert_eq!(handle.offset().y, px(-220.0));
        testing::press(vcx, "end");
        assert_eq!(handle.offset().y, -handle.max_offset().height);
        testing::press(vcx, "pageup");
        assert!(handle.offset().y > -handle.max_offset().height);
        testing::press(vcx, "home");
        assert_eq!(handle.offset().y, px(0.0));
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn a_default_area_is_not_a_tab_stop_and_ignores_keys(cx: &mut TestAppContext) {
        let t = Theme::dark();
        let handle = ScrollHandle::new();
        let h_view = handle.clone();
        let (_host, vcx) = open_host(cx, move |_, _| {
            ScrollArea::new("sa-nokeys", &t)
                .track_scroll(h_view.clone())
                .w(px(300.0))
                .h(px(200.0))
                .children((0..40).map(|i| div().h(px(30.0)).child(format!("Row {i}"))))
                .into_any_element()
        });
        vcx.run_until_parked();
        let b = handle.bounds();
        testing::click_at(vcx, point(b.left() + px(20.0), b.top() + px(20.0)));
        testing::press(vcx, "tab pagedown");
        assert_eq!(handle.offset().y, px(0.0));
    }

    #[gpui::test]
    fn the_standalone_scrollbar_draws_over_any_handle_and_drags(cx: &mut TestAppContext) {
        let t = Theme::dark();
        let handle = ScrollHandle::new();
        let h_view = handle.clone();
        let (_host, vcx) = open_host(cx, move |_, _| {
            div()
                .relative()
                .w(px(300.0))
                .h(px(200.0))
                .child(
                    div()
                        .id("plain-scroll")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&h_view)
                        .children((0..40).map(|i| div().h(px(30.0)).child(format!("Row {i}")))),
                )
                .child(Scrollbar::new("plain-bar", &t, h_view.clone()).always_show(true))
                .into_any_element()
        });
        vcx.run_until_parked();
        let vp = handle.bounds();
        let rail_x = vp.right() - px(6.0);
        let y0 = vp.top() + px(RAIL_END_INSET + 6.0);
        vcx.simulate_mouse_down(point(rail_x, y0), MouseButton::Left, Modifiers::none());
        vcx.simulate_mouse_move(
            point(rail_x, y0 + px(40.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.simulate_mouse_up(
            point(rail_x, y0 + px(40.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.run_until_parked();
        assert!(
            -f32::from(handle.offset().y) > 100.0,
            "dragging the standalone thumb scrolls the box"
        );
        // And the wheel still works over the rail.
        let before = handle.offset().y;
        testing::wheel_at(vcx, point(rail_x, vp.top() + px(100.0)), -30.0);
        assert!(
            handle.offset().y < before,
            "the wheel passes through the rail"
        );
    }

    #[gpui::test]
    fn a_virtual_list_has_the_scrollbar_and_the_wheel_works_over_its_rows(cx: &mut TestAppContext) {
        use crate::{ListRow, UniformListScrollHandle, VirtualList};
        let t = Theme::dark();
        let list_handle = UniformListScrollHandle::new();
        let h_view = list_handle.clone();
        let (_host, vcx) = open_host(cx, move |_, _| {
            let t2 = t;
            VirtualList::new("vl-bar", 200, ListRow::HEIGHT, move |range, _, _| {
                range
                    .map(|ix| {
                        ListRow::new(("vl-row", ix), &t2)
                            .title(format!("Item {ix}"))
                            .on_click(|_, _, _| {})
                            .into_any_element()
                    })
                    .collect()
            })
            .theme(&t)
            .track_scroll(h_view.clone())
            .w(px(300.0))
            .h(px(220.0))
            .into_any_element()
        });
        vcx.run_until_parked();
        let base = list_handle.0.borrow().base_handle.clone();
        assert!(f32::from(base.max_offset().height) > 1000.0);
        let vp = base.bounds();

        // The wheel over a row (ListRow blocks hover, not the wheel).
        testing::wheel_at(vcx, point(vp.left() + px(40.0), vp.top() + px(60.0)), -50.0);
        assert_eq!(base.offset().y, px(-50.0));

        // The thumb: grab it at the top of the rail and drag.
        base.set_offset(point(px(0.0), px(0.0)));
        vcx.run_until_parked();
        let rail_x = vp.right() - px(6.0);
        let y0 = vp.top() + px(RAIL_END_INSET + 6.0);
        vcx.simulate_mouse_move(point(rail_x, y0), None, Modifiers::none());
        vcx.simulate_mouse_down(point(rail_x, y0), MouseButton::Left, Modifiers::none());
        vcx.simulate_mouse_move(
            point(rail_x, y0 + px(40.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.simulate_mouse_up(
            point(rail_x, y0 + px(40.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.run_until_parked();
        assert!(
            -f32::from(base.offset().y) > 500.0,
            "dragging the VirtualList thumb scrolls the list ({:?})",
            base.offset()
        );
    }

    #[gpui::test]
    fn a_virtual_list_without_scrollbar_does_not_grab_the_rail(cx: &mut TestAppContext) {
        use crate::{ListRow, UniformListScrollHandle, VirtualList};
        let t = Theme::dark();
        let list_handle = UniformListScrollHandle::new();
        let h_view = list_handle.clone();
        let (_host, vcx) = open_host(cx, move |_, _| {
            VirtualList::new("vl-nobar", 200, ListRow::HEIGHT, |range, _, _| {
                range
                    .map(|ix| div().child(format!("Item {ix}")).into_any_element())
                    .collect()
            })
            .theme(&t)
            .scrollbar(false)
            .track_scroll(h_view.clone())
            .w(px(300.0))
            .h(px(220.0))
            .into_any_element()
        });
        vcx.run_until_parked();
        let base = list_handle.0.borrow().base_handle.clone();
        let vp = base.bounds();
        let rail_x = vp.right() - px(6.0);
        let y0 = vp.top() + px(RAIL_END_INSET + 6.0);
        vcx.simulate_mouse_down(point(rail_x, y0), MouseButton::Left, Modifiers::none());
        vcx.simulate_mouse_move(
            point(rail_x, y0 + px(40.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.simulate_mouse_up(
            point(rail_x, y0 + px(40.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.run_until_parked();
        assert_eq!(base.offset().y, px(0.0));
    }
}
