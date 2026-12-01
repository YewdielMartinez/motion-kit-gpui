//! Inverse-glass tooltip surface, directional arrow, and hover/focus wrapper.
//!
//! Web parity (`tooltip.css`, `docs/teoria-de-diseno.md` §6.2 & §12 #11, `docs/referencia-gpui-kit.md` §2.10):
//! - Radius `8 px` (`Radius::XS`), padding `6 × 10 px`, `DM Sans` `12 px` (`ui_size_sm`) `MEDIUM`.
//! - Inverse glass fill (`MkRoles::glass_inverse` at `GLASS_INVERSE_ALPHA` 0.86), `on_glass_inverse`
//!   text, 1 px inner border (`bg` at 30 %), and `--mk-shadow` (`elevation::shadow`). GPUI has no
//!   per-element `backdrop-filter: blur`, so the 86 % inverse tint + 30 % specular inner border
//!   preserves contrast without blur.
//! - `12 × 6 px` directional arrow drawn **outside** the bubble edge via `canvas` + `PathBuilder`
//!   in the same `glass_inverse` colour so translucent fill never doubles at the seam.
//! - [`TooltipTimer`] + [`TooltipWrap`] add controlled hover/focus timing (400 ms delay, 300 ms
//!   grace window for instant reopen between triggers, epoch cancellation, `Esc` dismiss) and
//!   automatic edge flipping via [`crate::positioner::Positioned`] (`offset: 8 px`, `margin: 8 px`).
//! - 150 ms soft fade-in on mount/open, `0` frames at rest (`motion::testing::assert_idle`), and
//!   instant appearance under `reduced_motion()`.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AnyView, App, Bounds, Context, DispatchPhase, Div, ElementId, FocusHandle,
    FontWeight, IntoElement, Modifiers, MouseButton, MouseExitEvent, MouseMoveEvent, PathBuilder,
    Pixels, Point, Render, RenderOnce, SharedString, Subscription, Task, Window, canvas, deferred,
    div, point, prelude::*, px,
};
use mk_theme::palette::GLASS_INVERSE_ALPHA;
use mk_theme::{Radius, Rgba, Theme, rgb};

use crate::focus::{self, FocusNext, FocusPrev};
use crate::motion::{self, ease, elevation};
use crate::positioner::{Align, Positioned, ResolvedPosition, Side};

/// Longest hint shown on one line, in characters.
const SINGLE_LINE_CHARS: usize = 60;
/// Widest a wrapping hint grows by default, in px.
const MAX_W: f32 = 360.0;
/// Arrow width along the bubble edge, in px.
const ARROW_W: f32 = 12.0;
/// Arrow depth perpendicular to the bubble edge, in px.
const ARROW_H: f32 = 6.0;
/// Gap between the arrow tip and the trigger bounds, in px.
const ARROW_GAP: f32 = 2.0;
/// Total offset passed to `Positioned` (`6 px` arrow + `2 px` gap).
const TOOLTIP_OFFSET: f32 = ARROW_H + ARROW_GAP;
/// Minimum clearance from viewport edges, in px.
const VIEWPORT_MARGIN: f32 = 8.0;
/// Opacity fade-in duration (`150 ms`, matching `teoria-de-diseno.md` §12 #11 and `REDUCED_FADE`).
const TOOLTIP_FADE: Duration = Duration::from_millis(150);

thread_local! {
    static LAST_HIDDEN_AT: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn bubble_colors(theme: &Theme) -> (Rgba, Rgba, Rgba) {
    let roles = theme.mk_roles();
    let mut bg = rgb(roles.glass_inverse);
    bg.a = GLASS_INVERSE_ALPHA;
    let fg = rgb(roles.on_glass_inverse);
    let border = Rgba {
        a: 0.30,
        ..theme.colors.bg
    };
    (bg, fg, border)
}

fn bubble_box(theme: &Theme, text: &SharedString, max_width: Option<f32>, opacity: f32) -> Div {
    let (bg, fg, border) = bubble_colors(theme);
    let ty = theme.typography;
    // A hint is one line as long as it is short (unless an explicit `max_width` was requested):
    // the bubble sizes itself from its text, and longer text wraps at words inside `MAX_W`.
    let short =
        max_width.is_none() && !text.contains('\n') && text.chars().count() <= SINGLE_LINE_CHARS;
    let limit = max_width.unwrap_or(MAX_W);
    div()
        .relative()
        .when(short, |d| d.whitespace_nowrap())
        .when(!short, |d| d.max_w(px(limit)))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(Radius::XS))
        .bg(bg)
        .border_1()
        .border_color(border)
        .shadow(elevation::shadow(theme))
        .text_color(fg)
        .font_family(ty.ui_family)
        .text_size(px(ty.ui_size_sm))
        .line_height(px(16.0))
        .font_weight(FontWeight::MEDIUM)
        .when(opacity < 1.0, |d| d.opacity(opacity))
        .child(text.clone())
}

fn paint_arrow(
    bounds: Bounds<Pixels>,
    side: Side,
    anchor_center: Option<Point<Pixels>>,
    color: Rgba,
    window: &mut Window,
) {
    let half = px(ARROW_W * 0.5);
    let depth = px(ARROW_H);
    let safe_pad = px(Radius::XS + ARROW_W * 0.5);

    let clamp_x = |target: Pixels| {
        if bounds.size.width >= safe_pad * 2.0 {
            target.clamp(bounds.left() + safe_pad, bounds.right() - safe_pad)
        } else {
            bounds.center().x
        }
    };
    let clamp_y = |target: Pixels| {
        if bounds.size.height >= safe_pad * 2.0 {
            target.clamp(bounds.top() + safe_pad, bounds.bottom() - safe_pad)
        } else {
            bounds.center().y
        }
    };

    let tri: [Point<Pixels>; 3] = match side {
        // Bubble is above the trigger -> arrow at bottom pointing down.
        Side::Top => {
            let cx = clamp_x(anchor_center.map_or(bounds.center().x, |p| p.x));
            let y = bounds.bottom();
            [
                point(cx - half, y),
                point(cx + half, y),
                point(cx, y + depth),
            ]
        }
        // Bubble is below the trigger -> arrow at top pointing up.
        Side::Bottom => {
            let cx = clamp_x(anchor_center.map_or(bounds.center().x, |p| p.x));
            let y = bounds.top();
            [
                point(cx - half, y),
                point(cx, y - depth),
                point(cx + half, y),
            ]
        }
        // Bubble is left of the trigger -> arrow at right pointing right.
        Side::Left => {
            let cy = clamp_y(anchor_center.map_or(bounds.center().y, |p| p.y));
            let x = bounds.right();
            [
                point(x, cy - half),
                point(x + depth, cy),
                point(x, cy + half),
            ]
        }
        // Bubble is right of the trigger -> arrow at left pointing left.
        Side::Right => {
            let cy = clamp_y(anchor_center.map_or(bounds.center().y, |p| p.y));
            let x = bounds.left();
            [
                point(x, cy - half),
                point(x, cy + half),
                point(x - depth, cy),
            ]
        }
    };

    let mut builder = PathBuilder::fill();
    builder.add_polygon(&tri, true);
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

/// A small hint bubble. Multi-line text is supported (`\n`), which is how the usage pill lists
/// its breakdown.
///
/// Use [`Tooltip::text`] as the argument of gpui's `.tooltip(..)`:
///
/// ```ignore
/// div().id("x").tooltip(Tooltip::text(&theme, "Rama main · limpia"))
/// ```
///
/// For controlled hover/focus timing, automatic viewport flipping, and directional arrows, use
/// [`Tooltip::wrap`] / [`TooltipWrap`].
pub struct Tooltip {
    text: SharedString,
    theme: Theme,
    mounted_at: Option<Instant>,
}

impl Tooltip {
    /// Builder closure for `.tooltip(..)`.
    pub fn text(
        theme: &Theme,
        text: impl Into<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let text: SharedString = text.into();
        let theme = *theme;
        move |_window, cx| {
            cx.new(|_| Tooltip {
                text: text.clone(),
                theme,
                mounted_at: Some(motion::now()),
            })
            .into()
        }
    }

    /// The bubble as a plain element, for galleries and docs (not hover-driven).
    pub fn bubble(theme: &Theme, text: impl Into<SharedString>) -> impl IntoElement {
        bubble_box(theme, &text.into(), None, 1.0)
    }

    /// Plain bubble with a `12 × 6 px` arrow on the edge facing the trigger for `side`
    /// (`Side::Top` draws the arrow on the bottom pointing down, `Bottom` on the top pointing up,
    /// `Left` on the right pointing right, `Right` on the left pointing left).
    ///
    /// ```ignore
    /// Tooltip::bubble_on_side(&theme, "Copiar", Side::Top)
    /// ```
    pub fn bubble_on_side(
        theme: &Theme,
        text: impl Into<SharedString>,
        side: Side,
    ) -> impl IntoElement {
        let text: SharedString = text.into();
        let (bg, _, _) = bubble_colors(theme);
        let arrow = canvas(
            |_, _, _| (),
            move |bounds, (), window, _| paint_arrow(bounds, side, None, bg, window),
        )
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full();
        let bubble = bubble_box(theme, &text, None, 1.0).child(arrow);
        let wrap = div().flex_none();
        match side {
            Side::Top => wrap.pb(px(ARROW_H)),
            Side::Bottom => wrap.pt(px(ARROW_H)),
            Side::Left => wrap.pr(px(ARROW_H)),
            Side::Right => wrap.pl(px(ARROW_H)),
        }
        .child(bubble)
    }

    /// Wraps `child` in a [`TooltipWrap`] with hover + keyboard focus timing and edge flipping.
    ///
    /// ```ignore
    /// Tooltip::wrap("save-tip", &theme, "Guardar (Ctrl+S)", button).side(Side::Top)
    /// ```
    pub fn wrap(
        id: impl Into<SharedString>,
        theme: &Theme,
        text: impl Into<SharedString>,
        child: impl IntoElement,
    ) -> TooltipWrap {
        TooltipWrap::new(id, theme, text, child)
    }
}

impl Render for Tooltip {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let p = match self.mounted_at {
            Some(start) => motion::progress(start, TOOLTIP_FADE, motion::now()),
            None => 1.0,
        };
        if p < 1.0 {
            motion::request_frame(window);
        } else {
            self.mounted_at = None;
        }
        let alpha = ease::FLOW.solve(p).clamp(0.0, 1.0);
        bubble_box(&self.theme, &self.text, None, alpha)
    }
}

/// Pure hover/focus timing state machine for tooltips (testable without a window).
///
/// Tracks hover and focus state, epoch-based cancellation of pending timers, and a shared grace
/// window (`300 ms` by default) after any tooltip closes so moving across adjacent controls opens
/// subsequent tooltips immediately.
///
/// ```
/// use std::time::{Duration, Instant};
/// use mk_ui::TooltipTimer;
///
/// TooltipTimer::clear_last_hidden();
/// let t0 = Instant::now();
/// let mut timer = TooltipTimer::new();
/// let pending = timer.set_hovered(true, t0);
/// assert!(pending.is_some());
/// let (epoch, delay) = pending.unwrap();
/// assert_eq!(delay, TooltipTimer::DEFAULT_DELAY);
/// assert!(timer.fire(epoch, t0 + delay));
/// assert!(timer.is_visible());
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TooltipTimer {
    delay: Duration,
    grace: Duration,
    hovered: bool,
    focused: bool,
    visible: bool,
    dismissed: bool,
    epoch: u64,
    shown_at: Option<Instant>,
}

impl TooltipTimer {
    /// Default hover/focus open delay (`400 ms`).
    pub const DEFAULT_DELAY: Duration = Duration::from_millis(400);
    /// Default grace window after closing during which the next tooltip opens at once (`300 ms`).
    pub const DEFAULT_GRACE: Duration = Duration::from_millis(300);

    pub fn new() -> Self {
        Self {
            delay: Self::DEFAULT_DELAY,
            grace: Self::DEFAULT_GRACE,
            hovered: false,
            focused: false,
            visible: false,
            dismissed: false,
            epoch: 0,
            shown_at: None,
        }
    }

    pub fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    pub fn with_grace(mut self, grace: Duration) -> Self {
        self.grace = grace;
        self
    }

    pub fn set_delay(&mut self, delay: Duration) {
        self.delay = delay;
    }

    pub fn set_grace(&mut self, grace: Duration) {
        self.grace = grace;
    }

    pub fn delay(&self) -> Duration {
        self.delay
    }

    pub fn grace(&self) -> Duration {
        self.grace
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn is_active(&self) -> bool {
        self.hovered || self.focused
    }

    pub fn is_hovered(&self) -> bool {
        self.hovered
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn shown_at(&self) -> Option<Instant> {
        self.shown_at
    }

    /// Timestamp when the most recent tooltip closed on this thread.
    pub fn last_hidden_at() -> Option<Instant> {
        LAST_HIDDEN_AT.with(Cell::get)
    }

    /// Clears the thread-local grace timestamp (primarily for deterministic tests).
    pub fn clear_last_hidden() {
        LAST_HIDDEN_AT.with(|c| c.set(None));
    }

    /// Delay required to open at `now`: `Duration::ZERO` when another tooltip closed within `grace`.
    pub fn effective_delay(&self, now: Instant) -> Duration {
        if self.delay.is_zero() {
            return Duration::ZERO;
        }
        let in_grace = Self::last_hidden_at()
            .and_then(|closed| now.checked_duration_since(closed))
            .is_some_and(|elapsed| elapsed <= self.grace);
        if in_grace { Duration::ZERO } else { self.delay }
    }

    /// Updates pointer hover state. Returns `Some((epoch, delay))` if an async timer should be
    /// scheduled; returns `None` when opened immediately (zero delay / grace) or deactivated.
    pub fn set_hovered(&mut self, hovered: bool, now: Instant) -> Option<(u64, Duration)> {
        if self.hovered == hovered {
            return None;
        }
        let was_active = self.is_active();
        self.hovered = hovered;
        self.sync_active(was_active, now)
    }

    /// Updates keyboard focus state. Same contract as [`TooltipTimer::set_hovered`].
    pub fn set_focused(&mut self, focused: bool, now: Instant) -> Option<(u64, Duration)> {
        if self.focused == focused {
            return None;
        }
        let was_active = self.is_active();
        self.focused = focused;
        self.sync_active(was_active, now)
    }

    fn sync_active(&mut self, was_active: bool, now: Instant) -> Option<(u64, Duration)> {
        let now_active = self.is_active();
        if !was_active && now_active {
            if self.visible || self.dismissed {
                return None;
            }
            let wait = self.effective_delay(now);
            self.epoch = self.epoch.wrapping_add(1);
            if wait.is_zero() {
                self.visible = true;
                self.shown_at = Some(now);
                None
            } else {
                Some((self.epoch, wait))
            }
        } else if was_active && !now_active {
            self.dismissed = false;
            self.epoch = self.epoch.wrapping_add(1);
            if self.visible {
                self.visible = false;
                self.shown_at = None;
                LAST_HIDDEN_AT.with(|c| c.set(Some(now)));
            }
            None
        } else {
            None
        }
    }

    /// Completes a scheduled delay if `epoch` is still current and the trigger remains active.
    pub fn fire(&mut self, epoch: u64, now: Instant) -> bool {
        if epoch == self.epoch && self.is_active() && !self.visible && !self.dismissed {
            self.visible = true;
            self.shown_at = Some(now);
            true
        } else {
            false
        }
    }

    /// Dismisses an open tooltip (e.g. via `Esc`), keeping it hidden until pointer and focus leave.
    /// Returns `true` if a visible tooltip was hidden.
    pub fn dismiss(&mut self, now: Instant) -> bool {
        self.epoch = self.epoch.wrapping_add(1);
        self.dismissed = self.is_active();
        if self.visible {
            self.visible = false;
            self.shown_at = None;
            LAST_HIDDEN_AT.with(|c| c.set(Some(now)));
            true
        } else {
            false
        }
    }

    /// Resets state (e.g. when disabled) without updating the global grace timestamp.
    pub fn reset(&mut self) {
        self.hovered = false;
        self.focused = false;
        self.visible = false;
        self.dismissed = false;
        self.shown_at = None;
        self.epoch = self.epoch.wrapping_add(1);
    }
}

impl Default for TooltipTimer {
    fn default() -> Self {
        Self::new()
    }
}

struct TooltipWrapState {
    timer: TooltipTimer,
    disabled: bool,
    focus_handle: FocusHandle,
    trigger_bounds: Rc<Cell<Bounds<Pixels>>>,
    resolved: Rc<Cell<Option<ResolvedPosition>>>,
    bound_handle: Option<FocusHandle>,
    focus_subs: Option<(Subscription, Subscription)>,
    esc_sub: Option<Subscription>,
    scheduled_task: Option<Task<()>>,
}

impl TooltipWrapState {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            timer: TooltipTimer::new(),
            disabled: false,
            focus_handle: cx.focus_handle().tab_stop(false),
            trigger_bounds: Rc::new(Cell::new(Bounds::default())),
            resolved: Rc::new(Cell::new(None)),
            bound_handle: None,
            focus_subs: None,
            esc_sub: None,
            scheduled_task: None,
        }
    }

    fn on_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.disabled && hovered {
            return;
        }
        let was_visible = self.timer.is_visible();
        let pending = self.timer.set_hovered(hovered, motion::now());
        self.apply_pending(was_visible, pending, cx);
    }

    fn on_focused(&mut self, focused: bool, cx: &mut Context<Self>) {
        if self.disabled && focused {
            return;
        }
        let was_visible = self.timer.is_visible();
        let pending = self.timer.set_focused(focused, motion::now());
        self.apply_pending(was_visible, pending, cx);
    }

    fn apply_pending(
        &mut self,
        was_visible: bool,
        pending: Option<(u64, Duration)>,
        cx: &mut Context<Self>,
    ) {
        if let Some((epoch, wait)) = pending {
            self.scheduled_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |s, cx| {
                    if s.timer.fire(epoch, motion::now()) {
                        s.sync_esc(cx);
                        cx.notify();
                    }
                });
            }));
        } else {
            self.scheduled_task = None;
            self.sync_esc(cx);
            if was_visible != self.timer.is_visible() {
                cx.notify();
            }
        }
    }

    fn sync_esc(&mut self, cx: &mut Context<Self>) {
        if self.timer.is_visible() {
            if self.esc_sub.is_none() {
                let weak = cx.weak_entity();
                self.esc_sub = Some(cx.intercept_keystrokes(move |ev, _, cx| {
                    if ev.keystroke.key == "escape"
                        && ev.keystroke.modifiers == Modifiers::default()
                    {
                        let _ = weak.update(cx, |s, cx| {
                            if s.timer.dismiss(motion::now()) {
                                s.scheduled_task = None;
                                s.esc_sub = None;
                                cx.notify();
                                cx.stop_propagation();
                            }
                        });
                    }
                }));
            }
        } else {
            self.esc_sub = None;
        }
    }

    fn ensure_focus_subs(
        &mut self,
        handle: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.bound_handle.as_ref() == Some(handle) {
            return;
        }
        let weak_in = cx.weak_entity();
        let sub_in = window.on_focus_in(handle, cx, move |_, cx| {
            let _ = weak_in.update(cx, |s, cx| s.on_focused(true, cx));
        });
        let weak_out = cx.weak_entity();
        let sub_out = window.on_focus_out(handle, cx, move |_, _, cx| {
            let _ = weak_out.update(cx, |s, cx| s.on_focused(false, cx));
        });
        self.bound_handle = Some(handle.clone());
        self.focus_subs = Some((sub_in, sub_out));
    }

    fn reset(&mut self) {
        self.timer.reset();
        self.scheduled_task = None;
        self.esc_sub = None;
        self.resolved.set(None);
    }
}

/// Hover + keyboard focus tooltip wrapper with automatic positioning, edge flipping, grace window,
/// `Esc` dismissal, and a `12 × 6 px` directional arrow.
///
/// ```ignore
/// TooltipWrap::new("help-tip", &theme, "Abrir ayuda", icon_button)
///     .side(Side::Bottom)
///     .align(Align::Center)
/// ```
#[derive(IntoElement)]
pub struct TooltipWrap {
    id: SharedString,
    theme: Theme,
    text: SharedString,
    child: AnyElement,
    side: Side,
    align: Align,
    delay: Duration,
    grace: Duration,
    max_width: Option<f32>,
    disabled: bool,
    focusable: bool,
    focus_handle: Option<FocusHandle>,
}

impl TooltipWrap {
    /// Creates a tooltip wrapper around `child` (`Side::Top`, `Align::Center`, 400 ms delay).
    pub fn new(
        id: impl Into<SharedString>,
        theme: &Theme,
        text: impl Into<SharedString>,
        child: impl IntoElement,
    ) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            text: text.into(),
            child: child.into_any_element(),
            side: Side::Top,
            align: Align::Center,
            delay: TooltipTimer::DEFAULT_DELAY,
            grace: TooltipTimer::DEFAULT_GRACE,
            max_width: None,
            disabled: false,
            focusable: false,
            focus_handle: None,
        }
    }

    /// Preferred side relative to the trigger (default [`Side::Top`]); flips automatically near
    /// viewport edges.
    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    /// Cross-axis alignment along the trigger (default [`Align::Center`]).
    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    /// Delay before opening on hover or focus (default `400 ms`).
    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// Grace window after closing during which the next tooltip opens immediately (default `300 ms`).
    pub fn grace(mut self, grace: Duration) -> Self {
        self.grace = grace;
        self
    }

    /// Maximum bubble width in px before wrapping (default `360 px`).
    pub fn max_width(mut self, max_width: f32) -> Self {
        self.max_width = Some(max_width);
        self
    }

    /// Disables the tooltip (pointer/focus events are ignored and any open tooltip closes).
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Makes the wrapper itself a keyboard tab stop (for non-interactive children). Interactive
    /// children like `Button` already provide their own tab stop and do not need this.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Watches an explicit [`FocusHandle`] for keyboard focus instead of the internal wrapper handle.
    pub fn focus_handle(mut self, handle: FocusHandle) -> Self {
        self.focus_handle = Some(handle);
        self
    }
}

impl RenderOnce for TooltipWrap {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let state_id = ElementId::NamedChild(
            Box::new(ElementId::from(self.id.clone())),
            SharedString::new_static("tt-state"),
        );
        let state = window.use_keyed_state(state_id, cx, |_, cx| TooltipWrapState::new(cx));

        let focusable = self.focusable && !self.disabled;
        let active_handle = {
            let s = state.read(cx);
            match &self.focus_handle {
                Some(h) => h.clone(),
                None => s.focus_handle.clone().tab_stop(focusable),
            }
        };

        let needs_sync = {
            let s = state.read(cx);
            s.disabled != self.disabled
                || s.timer.delay() != self.delay
                || s.timer.grace() != self.grace
                || (self.disabled && (s.timer.is_active() || s.timer.is_visible()))
                || (!self.disabled && s.bound_handle.as_ref() != Some(&active_handle))
        };
        if needs_sync {
            state.update(cx, |s, cx| {
                s.disabled = self.disabled;
                s.timer.set_delay(self.delay);
                s.timer.set_grace(self.grace);
                if self.disabled {
                    s.reset();
                } else {
                    s.ensure_focus_subs(&active_handle, window, cx);
                }
            });
        }

        let visible = !self.disabled && state.read(cx).timer.is_visible();
        #[cfg(test)]
        crate::render_log::note(&format!("{}-bubble", self.id), visible);
        let track = state.read(cx).trigger_bounds.clone();
        let hover_state = state.clone();
        let disabled = self.disabled;
        // Hover is decided by the pointer position over the trigger's bounds, in the capture
        // phase: a button child occludes its ancestors' hitboxes (so `on_hover` on this wrapper
        // would never fire over it) and may stop the event before it bubbles.
        let measure_canvas = canvas(
            move |b, window, _| {
                let prev = track.replace(b);
                if visible && prev != b {
                    window.on_next_frame(|window, _| window.refresh());
                }
            },
            move |bounds, (), window, _| {
                if disabled {
                    return;
                }
                let moved = hover_state.clone();
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let inside = bounds.contains(&ev.position);
                    moved.update(cx, |s, cx| {
                        if s.timer.is_hovered() != inside {
                            s.on_hovered(inside, cx);
                        }
                    });
                });
                let exited = hover_state;
                window.on_mouse_event(move |_: &MouseExitEvent, _, _, cx| {
                    exited.update(cx, |s, cx| {
                        if s.timer.is_hovered() {
                            s.on_hovered(false, cx);
                        }
                    });
                });
            },
        )
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full();

        let overlay = visible.then(|| {
            let s = state.read(cx);
            let anchor = s.trigger_bounds.get();
            let resolved_cell = s.resolved.clone();
            let p = match s.timer.shown_at() {
                Some(start) => motion::progress(start, TOOLTIP_FADE, motion::now()),
                None => 1.0,
            };
            if p < 1.0 {
                motion::request_frame(window);
            }
            let alpha = ease::FLOW.solve(p).clamp(0.0, 1.0);
            let (bg, _, _) = bubble_colors(&self.theme);
            let resolved_for_arrow = resolved_cell.clone();
            let arrow = canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    if let Some(res) = resolved_for_arrow.get() {
                        paint_arrow(bounds, res.side, Some(anchor.center()), bg, window);
                    }
                },
            )
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size_full();

            let bubble_id = SharedString::from(format!("{}-bubble", self.id));
            let bubble = bubble_box(&self.theme, &self.text, self.max_width, alpha)
                .debug_selector(move || bubble_id.to_string())
                .child(arrow);

            deferred(
                Positioned::new(anchor)
                    .preferred_side(self.side)
                    .align(self.align)
                    .offset(px(TOOLTIP_OFFSET))
                    .margin(px(VIEWPORT_MARGIN))
                    .on_position(move |res| resolved_cell.set(Some(res)))
                    .child(bubble),
            )
            .with_priority(1)
        });

        let mut root = div()
            .id(ElementId::from(self.id.clone()))
            .debug_selector({
                let id = self.id.clone();
                move || id.to_string()
            })
            .flex()
            .flex_col()
            .flex_none()
            .relative();

        if !self.disabled {
            root = root
                .track_focus(&active_handle)
                .tab_stop(focusable)
                .when(focusable, |d| {
                    d.tab_index(0)
                        .on_action(|_: &FocusNext, window, _| window.focus_next())
                        .on_action(|_: &FocusPrev, window, _| window.focus_prev())
                        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                });
        }

        root.child(self.child)
            .child(measure_canvas)
            .when(focusable, |d| {
                d.child(focus::ring_element(
                    active_handle,
                    self.id.to_string(),
                    Radius::XS,
                    self.theme.focus_ring(),
                ))
            })
            .children(overlay)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext, Window, div, px};
    use mk_theme::Theme;

    use super::*;
    use crate::button::Button;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{bounds_of, open_window, press};

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn timer_waits_for_delay_then_fires_and_records_last_hidden() {
        TooltipTimer::clear_last_hidden();
        let t0 = Instant::now();
        let mut timer = TooltipTimer::new();

        let (epoch, delay) = timer
            .set_hovered(true, t0)
            .expect("first hover schedules delay");
        assert_eq!(delay, TooltipTimer::DEFAULT_DELAY);
        assert!(!timer.is_visible());

        assert!(timer.fire(epoch, t0 + delay));
        assert!(timer.is_visible());
        assert_eq!(timer.shown_at(), Some(t0 + delay));

        assert!(timer.set_hovered(false, t0 + ms(600)).is_none());
        assert!(!timer.is_visible());
        assert_eq!(TooltipTimer::last_hidden_at(), Some(t0 + ms(600)));
    }

    #[test]
    fn timer_epoch_cancels_stale_pending_show() {
        TooltipTimer::clear_last_hidden();
        let t0 = Instant::now();
        let mut timer = TooltipTimer::new();

        let (ep1, _) = timer.set_hovered(true, t0).expect("first schedule");
        timer.set_hovered(false, t0 + ms(100));
        // Leaving before opening must not start a grace window.
        assert_eq!(TooltipTimer::last_hidden_at(), None);
        assert!(!timer.fire(ep1, t0 + ms(400)));
        assert!(!timer.is_visible());

        let (ep2, _) = timer
            .set_hovered(true, t0 + ms(150))
            .expect("second schedule");
        assert_ne!(ep1, ep2);
        assert!(
            !timer.fire(ep1, t0 + ms(550)),
            "stale epoch must be ignored"
        );
        assert!(timer.fire(ep2, t0 + ms(550)));
        assert!(timer.is_visible());
    }

    #[test]
    fn timer_grace_period_opens_next_tooltip_immediately_and_restores_delay_after_expiry() {
        TooltipTimer::clear_last_hidden();
        let t0 = Instant::now();
        let mut a = TooltipTimer::new();
        let mut b = TooltipTimer::new();
        let mut c = TooltipTimer::new();

        let (ep, _) = a.set_hovered(true, t0).expect("initial delay");
        assert!(a.fire(ep, t0 + ms(400)));
        a.set_hovered(false, t0 + ms(1000));

        // 150 ms after closing (within 300 ms grace): opens immediately with no timer.
        assert!(b.set_hovered(true, t0 + ms(1150)).is_none());
        assert!(b.is_visible());
        b.set_hovered(false, t0 + ms(1200));

        // 400 ms after closing (beyond 300 ms grace): full 400 ms delay is restored.
        let (_, delay) = c
            .set_hovered(true, t0 + ms(1600))
            .expect("grace expired -> needs delay");
        assert_eq!(delay, TooltipTimer::DEFAULT_DELAY);
        assert!(!c.is_visible());
    }

    #[test]
    fn timer_focus_and_escape_dismiss_behavior() {
        TooltipTimer::clear_last_hidden();
        let t0 = Instant::now();
        let mut timer = TooltipTimer::new();

        let (ep, _) = timer.set_focused(true, t0).expect("focus schedules");
        assert!(timer.fire(ep, t0 + ms(400)));
        assert!(timer.is_visible());

        // Hover enters and focus leaves while still hovered -> remains visible.
        assert!(timer.set_hovered(true, t0 + ms(450)).is_none());
        assert!(timer.set_focused(false, t0 + ms(500)).is_none());
        assert!(timer.is_visible());

        // Esc dismisses and stays dismissed until hover leaves.
        assert!(timer.dismiss(t0 + ms(600)));
        assert!(!timer.is_visible());
        assert!(timer.set_focused(true, t0 + ms(650)).is_none());
        assert!(!timer.is_visible());

        timer.set_hovered(false, t0 + ms(700));
        timer.set_focused(false, t0 + ms(700));
        assert!(timer.set_hovered(true, t0 + ms(1200)).is_some());
    }

    #[gpui::test]
    fn tooltip_wrap_opens_after_hover_delay_and_settles_idle(cx: &mut TestAppContext) {
        TooltipTimer::clear_last_hidden();
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();

        struct Host;
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let theme = Theme::dark();
                div()
                    .size_full()
                    .p(px(80.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        TooltipWrap::new(
                            "wrap",
                            &theme,
                            "Guardar cambios",
                            Button::tonal("btn", &theme, "Guardar"),
                        )
                        .side(Side::Top),
                    )
            }
        }

        let (_view, vcx) = open_window(cx, |_, _| Host);
        assert_idle(vcx);

        let center = bounds_of(vcx, "wrap").unwrap().center();
        vcx.simulate_mouse_move(center, None, Modifiers::none());
        render_frame(vcx);
        assert!(
            !crate::render_log::visible("wrap-bubble"),
            "tooltip must wait for delay"
        );

        advance(ms(200));
        vcx.executor().advance_clock(ms(200));
        vcx.run_until_parked();
        render_frame(vcx);
        assert!(!crate::render_log::visible("wrap-bubble"));

        advance(ms(250));
        vcx.executor().advance_clock(ms(250));
        vcx.run_until_parked();
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            crate::render_log::visible("wrap-bubble"),
            "tooltip should open after 400 ms delay"
        );
        assert!(probe.requested() > 0, "150 ms fade should request frames");

        settle(vcx);
        assert_idle(vcx);

        // Moving off closes the tooltip and leaves 0 frames at rest.
        vcx.simulate_mouse_move(point(px(2.0), px(2.0)), None, Modifiers::none());
        render_frame(vcx);
        assert!(!crate::render_log::visible("wrap-bubble"));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn tooltip_wrap_flips_near_top_edge(cx: &mut TestAppContext) {
        TooltipTimer::clear_last_hidden();
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();

        struct Host;
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let theme = Theme::light();
                div().size_full().p(px(8.0)).child(
                    TooltipWrap::new(
                        "top-edge",
                        &theme,
                        "Voltea hacia abajo",
                        Button::tonal("edge-btn", &theme, "Arriba"),
                    )
                    .side(Side::Top)
                    .delay(Duration::ZERO),
                )
            }
        }

        let (_view, vcx) = open_window(cx, |_, _| Host);
        let anchor = bounds_of(vcx, "top-edge").unwrap();
        vcx.simulate_mouse_move(anchor.center(), None, Modifiers::none());
        render_frame(vcx);

        let bubble = bounds_of(vcx, "top-edge-bubble").expect("zero-delay tooltip opens at once");
        assert!(
            bubble.top() >= anchor.bottom(),
            "preferred Side::Top at top edge must flip to Bottom: anchor={anchor:?}, bubble={bubble:?}"
        );
        assert_idle(vcx);
    }

    #[gpui::test]
    fn tooltip_wrap_opens_on_keyboard_focus_and_dismisses_on_escape(cx: &mut TestAppContext) {
        TooltipTimer::clear_last_hidden();
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();

        struct Host;
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let theme = Theme::dark();
                div().size_full().p(px(80.0)).child(
                    TooltipWrap::new(
                        "kbd-wrap",
                        &theme,
                        "Atajo de teclado",
                        Button::tonal("kbd-btn", &theme, "Acción").on_click(|_, _, _| {}),
                    )
                    .side(Side::Bottom),
                )
            }
        }

        let (_view, vcx) = open_window(cx, |_, _| Host);
        press(vcx, "tab");
        advance(ms(450));
        vcx.executor().advance_clock(ms(450));
        vcx.run_until_parked();
        render_frame(vcx);
        assert!(
            crate::render_log::visible("kbd-wrap-bubble"),
            "keyboard focus should open wrapped tooltip"
        );

        press(vcx, "escape");
        render_frame(vcx);
        assert!(
            !crate::render_log::visible("kbd-wrap-bubble"),
            "Esc should dismiss tooltip"
        );
        assert_idle(vcx);
    }

    #[gpui::test]
    fn tooltip_wrap_reduced_motion_requests_zero_frames(cx: &mut TestAppContext) {
        TooltipTimer::clear_last_hidden();
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();

        struct Host;
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let theme = Theme::oled();
                div().size_full().p(px(80.0)).child(
                    TooltipWrap::new(
                        "rm-wrap",
                        &theme,
                        "Instantáneo",
                        Button::tonal("rm-btn", &theme, "OK"),
                    )
                    .delay(Duration::ZERO),
                )
            }
        }

        let (_view, vcx) = open_window(cx, |_, _| Host);
        let center = bounds_of(vcx, "rm-wrap").unwrap().center();
        let probe = FrameProbe::start();
        vcx.simulate_mouse_move(center, None, Modifiers::none());
        render_frame(vcx);
        probe.assert_none("reduced motion tooltip should request zero frames");
        assert!(crate::render_log::visible("rm-wrap-bubble"));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn tooltip_bubbles_and_wrap_pass_layout_audit(cx: &mut TestAppContext) {
        TooltipTimer::clear_last_hidden();
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();

        struct Host;
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let theme = Theme::dark();
                let root = div()
                    .size_full()
                    .p(px(24.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap(px(16.0))
                            .child(Tooltip::bubble(&theme, "Copiar código"))
                            .child(Tooltip::bubble_on_side(&theme, "Arriba", Side::Top))
                            .child(Tooltip::bubble_on_side(&theme, "Abajo", Side::Bottom))
                            .child(Tooltip::bubble_on_side(&theme, "Izquierda", Side::Left))
                            .child(Tooltip::bubble_on_side(&theme, "Derecha", Side::Right)),
                    )
                    .child(
                        TooltipWrap::new(
                            "audit-wrap",
                            &theme,
                            "Ayuda contextual",
                            Button::tonal("audit-btn", &theme, "Probar"),
                        )
                        .side(Side::Bottom)
                        .delay(Duration::ZERO),
                    );
                mark(root, BoxKind::Region, "root", false)
            }
        }

        let (_view, vcx) = open_window(cx, |_, _| Host);
        let check = |vcx: &mut gpui::VisualTestContext| {
            let frame = measure(vcx, 640.0, 400.0);
            let mut bad = Vec::new();
            let at = |what: &str| what.to_string();
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "root", &[], &mut bad);
            assert!(bad.is_empty(), "{bad:?}");
        };
        check(vcx);

        let center = bounds_of(vcx, "audit-wrap").unwrap().center();
        vcx.simulate_mouse_move(center, None, Modifiers::none());
        render_frame(vcx);
        assert!(crate::render_log::visible("audit-wrap-bubble"));
        check(vcx);
    }
}
