//! Inverse-glass tooltip surface, directional arrow, and hover/focus wrapper.
//!
//! Web parity (`tooltip.css`, `tooltip/engine.ts`, `docs/referencia-gpui-kit.md` §2.10):
//! - Radius `8 px` (`Radius::XS`), padding `.4rem × .65rem`, `DM Sans` `13 px` (`.8125rem`)
//!   `MEDIUM` at 1.35 line height, at most `288 px` (`18rem`) wide.
//! - Inverse glass fill (`MkRoles::glass_inverse` at `GLASS_INVERSE_ALPHA` 0.86), `on_glass_inverse`
//!   text, 1 px inner border (`bg` at 30 %), shadow `0 8 24 -10` at 45 %. GPUI has no
//!   per-element `backdrop-filter: blur`, so the 86 % inverse tint + 30 % specular inner border
//!   preserves contrast without blur.
//! - `12 × 6 px` directional arrow drawn **outside** the bubble edge via `canvas` + `PathBuilder`
//!   in the same `glass_inverse` colour so translucent fill never doubles at the seam.
//! - [`TooltipTimer`] + [`TooltipWrap`] add the web timing: 400 ms hover delay, keyboard focus
//!   shows it at once, 100 ms close delay, a 400 ms warm window for instant reopen between
//!   triggers, epoch cancellation and `Esc` dismiss; edges flip via
//!   [`crate::positioner::Positioned`] (`offset: 8 px`, `margin: 8 px`).
//! - 150 ms soft fade-in on mount/open, `0` frames at rest (`motion::testing::assert_idle`), and
//!   instant appearance under `reduced_motion()`.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AnyView, App, BorderStyle, Bounds, ContentMask, Context, Corners, DispatchPhase,
    Div, Edges, Element, ElementId, FocusHandle, FontWeight, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, Modifiers, MouseButton, MouseExitEvent, MouseMoveEvent, PathBuilder,
    Pixels, Point, Render, RenderOnce, SharedString, Style, Subscription, Task, Window, canvas,
    deferred, div, point, prelude::*, px, quad, size,
};
use mk_theme::palette::GLASS_INVERSE_ALPHA;
use mk_theme::{Radius, Rgba, Theme, rgb};

use crate::focus::{self, FocusNext, FocusPrev};
use crate::motion;
use crate::overlay::shadow;
use crate::positioner::{Align, Positioned, ResolvedPosition, Side};

/// Longest hint shown on one line, in characters.
const SINGLE_LINE_CHARS: usize = 60;
/// Widest a wrapping hint grows by default (`max-width: 18rem`), in px.
const MAX_W: f32 = 288.0;
/// Text size (`.8125rem`) and line height (`1.35`).
const TEXT_SIZE: f32 = 13.0;
const LINE_HEIGHT: f32 = 13.0 * 1.35;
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
/// Cold entrance duration (`220 ms`, `ease::POP`, matching web `tooltip/engine.ts`).
const TOOLTIP_POP: Duration = Duration::from_millis(220);
/// Warm entrance duration when another tooltip hid within `< 400 ms` (`100 ms` fade).
const TOOLTIP_WARM_FADE: Duration = Duration::from_millis(100);
/// Exit fade duration (`120 ms`, `power2.in`, matching web `tooltip/engine.ts`).
const TOOLTIP_EXIT: Duration = Duration::from_millis(120);
/// Smooth text swap durations: `100 ms` fade-out old + `160 ms` fade-in new.
const TEXT_SWAP_OUT: Duration = Duration::from_millis(100);
const TEXT_SWAP_IN: Duration = Duration::from_millis(160);
const TEXT_SWAP_TOTAL: Duration = Duration::from_millis(260);
/// Distance (px) the bubble travels from the trigger side during cold `POP` entrance.
const POP_TRAVEL: f32 = 4.0;
/// Starting scale during cold `POP` entrance.
const POP_START_SCALE: f32 = 0.85;
/// Ending scale during `120 ms` exit.
const EXIT_END_SCALE: f32 = 0.96;

#[derive(Clone, Debug)]
struct TextSwap {
    old: SharedString,
    new: SharedString,
    started_at: Instant,
}

impl TextSwap {
    fn resolve(&self, at: Instant) -> Option<(&SharedString, f32)> {
        if motion::reduced_motion() {
            return None;
        }
        let elapsed = at.saturating_duration_since(self.started_at);
        if elapsed >= TEXT_SWAP_TOTAL {
            return None;
        }
        if elapsed < TEXT_SWAP_OUT {
            let t = (elapsed.as_secs_f32() / TEXT_SWAP_OUT.as_secs_f32()).clamp(0.0, 1.0);
            let alpha = (1.0 - t * t).clamp(0.0, 1.0);
            Some((&self.old, alpha))
        } else {
            let t = ((elapsed - TEXT_SWAP_OUT).as_secs_f32() / TEXT_SWAP_IN.as_secs_f32())
                .clamp(0.0, 1.0);
            let inv = 1.0 - t;
            let alpha = (1.0 - inv * inv).clamp(0.0, 1.0);
            Some((&self.new, alpha))
        }
    }
}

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
        .px(px(10.4))
        .py(px(6.4))
        .rounded(px(Radius::XS))
        .bg(bg)
        .border_1()
        .border_color(border)
        .shadow(shadow::TOOLTIP.layers(1.0))
        .text_color(fg)
        .font_family(ty.ui_family)
        .text_size(px(TEXT_SIZE))
        .line_height(px(LINE_HEIGHT))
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
    warm: bool,
    text_swap: Option<TextSwap>,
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
            let at = motion::now();
            let warm = TooltipTimer::last_hidden_at()
                .and_then(|closed| at.checked_duration_since(closed))
                .is_some_and(|elapsed| elapsed < TooltipTimer::DEFAULT_GRACE);
            cx.new(|_| Tooltip {
                text: text.clone(),
                theme,
                mounted_at: Some(at),
                warm,
                text_swap: None,
            })
            .into()
        }
    }

    /// Updates the bubble text; if not reduced-motion, cross-fades smoothly (`100 ms` out, `160 ms` in).
    pub fn set_text(&mut self, next: impl Into<SharedString>, cx: &mut Context<Self>) {
        let next = next.into();
        if self.text == next {
            return;
        }
        let prev = std::mem::replace(&mut self.text, next.clone());
        if motion::reduced_motion() {
            self.text_swap = None;
        } else {
            self.text_swap = Some(TextSwap {
                old: prev,
                new: next,
                started_at: motion::now(),
            });
        }
        cx.notify();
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
        let at = motion::now();
        let dur = if self.warm {
            TOOLTIP_WARM_FADE
        } else {
            TOOLTIP_POP
        };
        let p = match self.mounted_at {
            Some(start) => motion::progress(start, dur, at),
            None => 1.0,
        };
        let entering = p < 1.0;
        if !entering {
            self.mounted_at = None;
        }
        let (display_text, text_alpha, swapping) = match &self.text_swap {
            Some(swap) => match swap.resolve(at) {
                Some((t, a)) => (t.clone(), a, true),
                None => {
                    self.text_swap = None;
                    (self.text.clone(), 1.0, false)
                }
            },
            None => (self.text.clone(), 1.0, false),
        };
        if entering || swapping {
            motion::request_frame(window);
        }
        let alpha = if self.warm {
            let inv = 1.0 - p.clamp(0.0, 1.0);
            (1.0 - inv * inv).clamp(0.0, 1.0)
        } else {
            motion::ease::POP.solve(p).clamp(0.0, 1.0).powi(2)
        };
        bubble_box(
            &self.theme,
            &display_text,
            None,
            (alpha * text_alpha).clamp(0.0, 1.0),
        )
    }
}

/// Pure hover/focus timing state machine for tooltips (testable without a window), after the web
/// `tooltip/engine.ts`:
///
/// - hover opens after [`DEFAULT_DELAY`](Self::DEFAULT_DELAY) (400 ms); keyboard focus opens at
///   once;
/// - leaving hides after [`DEFAULT_CLOSE_DELAY`](Self::DEFAULT_CLOSE_DELAY) (100 ms), so the
///   pointer can cross the gap to another trigger; coming back within it keeps it open;
/// - a tooltip opened within the shared warm window ([`DEFAULT_GRACE`](Self::DEFAULT_GRACE)) after
///   another one hid opens at once;
/// - `Esc` dismisses it until both pointer and focus leave.
///
/// Every pending step is returned as `Some((epoch, wait))`: schedule [`fire`](Self::fire) after
/// `wait` with that epoch (stale epochs are ignored).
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
    close_delay: Duration,
    hovered: bool,
    focused: bool,
    phase: TipPhase,
    epoch: u64,
}

/// Where a tooltip is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TipPhase {
    Hidden,
    /// Waiting for the open delay.
    Waiting,
    /// On screen since `at`; `warm` when it skipped the delay.
    Shown {
        at: Instant,
        warm: bool,
    },
    /// Still on screen, hiding when the close delay ends.
    Hiding {
        at: Instant,
        warm: bool,
    },
    /// Hidden by `Esc` until pointer and focus leave.
    Dismissed,
}

impl TooltipTimer {
    /// Default hover open delay (`400 ms`, web `delay`).
    pub const DEFAULT_DELAY: Duration = Duration::from_millis(400);
    /// Default warm window after closing during which the next tooltip opens at once (`< 400 ms`).
    pub const DEFAULT_GRACE: Duration = Duration::from_millis(400);
    /// Default delay before hiding once pointer and focus left (`100 ms`, web `closeDelay`).
    pub const DEFAULT_CLOSE_DELAY: Duration = Duration::from_millis(100);

    pub fn new() -> Self {
        Self {
            delay: Self::DEFAULT_DELAY,
            grace: Self::DEFAULT_GRACE,
            close_delay: Self::DEFAULT_CLOSE_DELAY,
            hovered: false,
            focused: false,
            phase: TipPhase::Hidden,
            epoch: 0,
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

    /// Delay before hiding (`Duration::ZERO` hides at once).
    pub fn with_close_delay(mut self, close_delay: Duration) -> Self {
        self.close_delay = close_delay;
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

    pub fn close_delay(&self) -> Duration {
        self.close_delay
    }

    pub fn is_visible(&self) -> bool {
        matches!(self.phase, TipPhase::Shown { .. } | TipPhase::Hiding { .. })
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
        match self.phase {
            TipPhase::Shown { at, .. } | TipPhase::Hiding { at, .. } => Some(at),
            _ => None,
        }
    }

    /// Whether the tooltip opened within the warm window (`< grace` after another tooltip hid).
    pub fn is_warm(&self) -> bool {
        matches!(
            self.phase,
            TipPhase::Shown { warm: true, .. } | TipPhase::Hiding { warm: true, .. }
        )
    }

    /// Timestamp when the most recent tooltip closed on this thread.
    pub fn last_hidden_at() -> Option<Instant> {
        LAST_HIDDEN_AT.with(Cell::get)
    }

    /// Clears the thread-local grace timestamp (primarily for deterministic tests).
    pub fn clear_last_hidden() {
        LAST_HIDDEN_AT.with(|c| c.set(None));
    }

    /// Whether `now` falls inside the warm window (`< grace` after the previous tooltip closed).
    pub fn in_warm_window(&self, now: Instant) -> bool {
        Self::last_hidden_at()
            .and_then(|closed| now.checked_duration_since(closed))
            .is_some_and(|elapsed| elapsed < self.grace)
    }

    /// Delay required to open at `now`: `Duration::ZERO` with keyboard focus (web: focus shows it
    /// at once) or when another tooltip closed within `< grace`.
    pub fn effective_delay(&self, now: Instant) -> Duration {
        if self.focused || self.delay.is_zero() || self.in_warm_window(now) {
            Duration::ZERO
        } else {
            self.delay
        }
    }

    /// Updates pointer hover state. Returns `Some((epoch, wait))` when [`fire`](Self::fire) must
    /// be scheduled (an open delay or a close delay); `None` when nothing is pending.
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
        if was_active && focused && self.phase == TipPhase::Waiting {
            // Focus arriving while the hover delay runs shows it at once.
            self.epoch = self.epoch.wrapping_add(1);
            self.phase = TipPhase::Shown {
                at: now,
                warm: false,
            };
            return None;
        }
        self.sync_active(was_active, now)
    }

    fn hide_now(&mut self, now: Instant) {
        self.phase = TipPhase::Hidden;
        LAST_HIDDEN_AT.with(|c| c.set(Some(now)));
    }

    fn sync_active(&mut self, was_active: bool, now: Instant) -> Option<(u64, Duration)> {
        let now_active = self.is_active();
        if !was_active && now_active {
            match self.phase {
                TipPhase::Hiding { at, warm } => {
                    // Back within the close delay: stays open.
                    self.epoch = self.epoch.wrapping_add(1);
                    self.phase = TipPhase::Shown { at, warm };
                    None
                }
                TipPhase::Shown { .. } | TipPhase::Dismissed | TipPhase::Waiting => None,
                TipPhase::Hidden => {
                    let wait = self.effective_delay(now);
                    self.epoch = self.epoch.wrapping_add(1);
                    if wait.is_zero() {
                        self.phase = TipPhase::Shown {
                            at: now,
                            warm: !self.focused && self.in_warm_window(now),
                        };
                        None
                    } else {
                        self.phase = TipPhase::Waiting;
                        Some((self.epoch, wait))
                    }
                }
            }
        } else if was_active && !now_active {
            self.epoch = self.epoch.wrapping_add(1);
            match self.phase {
                TipPhase::Shown { at, warm } if !self.close_delay.is_zero() => {
                    self.phase = TipPhase::Hiding { at, warm };
                    Some((self.epoch, self.close_delay))
                }
                TipPhase::Shown { .. } | TipPhase::Hiding { .. } => {
                    self.hide_now(now);
                    None
                }
                TipPhase::Waiting | TipPhase::Dismissed | TipPhase::Hidden => {
                    self.phase = TipPhase::Hidden;
                    None
                }
            }
        } else {
            None
        }
    }

    /// Completes a scheduled step if `epoch` is still current: the open delay (shows it while the
    /// trigger is still active) or the close delay (hides it). Returns `true` when visibility
    /// changed.
    pub fn fire(&mut self, epoch: u64, now: Instant) -> bool {
        if epoch != self.epoch {
            return false;
        }
        match self.phase {
            TipPhase::Waiting if self.is_active() => {
                self.phase = TipPhase::Shown {
                    at: now,
                    warm: false,
                };
                true
            }
            TipPhase::Hiding { .. } if !self.is_active() => {
                self.hide_now(now);
                true
            }
            _ => false,
        }
    }

    /// Dismisses an open tooltip (e.g. via `Esc`), keeping it hidden until pointer and focus leave.
    /// Returns `true` if a visible tooltip was hidden.
    pub fn dismiss(&mut self, now: Instant) -> bool {
        self.epoch = self.epoch.wrapping_add(1);
        let was_visible = self.is_visible();
        if was_visible {
            LAST_HIDDEN_AT.with(|c| c.set(Some(now)));
        }
        self.phase = if self.is_active() {
            TipPhase::Dismissed
        } else {
            TipPhase::Hidden
        };
        was_visible
    }

    /// Resets state (e.g. when disabled) without updating the global grace timestamp.
    pub fn reset(&mut self) {
        self.hovered = false;
        self.focused = false;
        self.phase = TipPhase::Hidden;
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
    closing_at: Option<Instant>,
    shown_text: Option<SharedString>,
    text_swap: Option<TextSwap>,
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
            closing_at: None,
            shown_text: None,
            text_swap: None,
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
                    let now = motion::now();
                    if s.timer.fire(epoch, now) {
                        // The open delay ended (shown) or the close delay did (hidden).
                        s.closing_at =
                            (!s.timer.is_visible() && !motion::reduced_motion()).then_some(now);
                        s.sync_esc(cx);
                        cx.notify();
                    }
                });
            }));
        } else {
            self.scheduled_task = None;
            let now_visible = self.timer.is_visible();
            if now_visible {
                self.closing_at = None;
            } else if was_visible && !motion::reduced_motion() {
                self.closing_at = Some(motion::now());
            }
            self.sync_esc(cx);
            if was_visible != now_visible {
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
                                if !motion::reduced_motion() {
                                    s.closing_at = Some(motion::now());
                                }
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
        self.closing_at = None;
        self.text_swap = None;
        self.scheduled_task = None;
        self.esc_sub = None;
        self.resolved.set(None);
    }
}

struct TooltipBubbleElement {
    inner: AnyElement,
    theme: Theme,
    anchor: Bounds<Pixels>,
    resolved: Rc<Cell<Option<ResolvedPosition>>>,
    fallback_side: Side,
    bubble_alpha: f32,
    text_alpha: f32,
    scale: f32,
    travel: f32,
}

impl IntoElement for TooltipBubbleElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

struct TooltipBubblePrepaint {
    rect: Bounds<Pixels>,
    side: Side,
}

impl Element for TooltipBubbleElement {
    type RequestLayoutState = LayoutId;
    type PrepaintState = TooltipBubblePrepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let inner_id = self.inner.request_layout(window, cx);
        let style = Style::default();
        let layout_id = window.request_layout(style, [inner_id], cx);
        (layout_id, inner_id)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _inner_id: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let side = self.resolved.get().map_or(self.fallback_side, |r| r.side);
        let (dx, dy) = if self.travel.abs() > 0.001 {
            match side {
                Side::Top => (0.0, self.travel),
                Side::Bottom => (0.0, -self.travel),
                Side::Left => (self.travel, 0.0),
                Side::Right => (-self.travel, 0.0),
            }
        } else {
            (0.0, 0.0)
        };
        let shifted = Bounds::new(
            point(bounds.origin.x + px(dx), bounds.origin.y + px(dy)),
            bounds.size,
        );
        let rect = if (self.scale - 1.0).abs() > 0.001 {
            let sw = shifted.size.width * self.scale;
            let sh = shifted.size.height * self.scale;
            let ox = match side {
                Side::Left => shifted.right() - sw,
                Side::Right => shifted.left(),
                Side::Top | Side::Bottom => shifted.center().x - sw * 0.5,
            };
            let oy = match side {
                Side::Top => shifted.bottom() - sh,
                Side::Bottom => shifted.top(),
                Side::Left | Side::Right => shifted.center().y - sh * 0.5,
            };
            Bounds::new(point(ox, oy), size(sw, sh))
        } else {
            shifted
        };
        let delta = rect.center() - bounds.center();
        window.with_content_mask(Some(ContentMask { bounds: rect }), |window| {
            window.with_element_offset(point(delta.x.round(), delta.y.round()), |window| {
                self.inner.prepaint(window, cx);
            });
        });
        TooltipBubblePrepaint { rect, side }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _inner_id: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let alpha = self.bubble_alpha.clamp(0.0, 1.0);
        if alpha <= 0.001 {
            return;
        }
        let rect = prepaint.rect;
        let (mut bg, _, mut border) = bubble_colors(&self.theme);
        bg.a *= alpha;
        border.a *= alpha;
        let radii = Corners::all(px(Radius::XS)).clamp_radii_for_quad_size(rect.size);
        let shadows = shadow::TOOLTIP.layers(alpha);
        window.paint_shadows(rect, radii, &shadows);
        window.paint_quad(quad(
            rect,
            radii,
            bg,
            Edges::all(px(1.0)),
            border,
            BorderStyle::Solid,
        ));
        if self.resolved.get().is_some() {
            paint_arrow(rect, prepaint.side, Some(self.anchor.center()), bg, window);
        }
        if self.text_alpha > 0.001 {
            window.with_content_mask(Some(ContentMask { bounds: rect }), |window| {
                self.inner.paint(window, cx);
            });
        }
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

        let at = motion::now();
        let (visible, overlay_visible, display_text, text_alpha, swapping) =
            state.update(cx, |s, _| {
                let is_open = !self.disabled && s.timer.is_visible();
                let mut closing = false;
                if let Some(closed_at) = s.closing_at {
                    if is_open
                        || self.disabled
                        || motion::reduced_motion()
                        || motion::progress(closed_at, TOOLTIP_EXIT, at) >= 1.0
                    {
                        s.closing_at = None;
                    } else {
                        closing = true;
                    }
                }
                if !is_open && !closing {
                    s.shown_text = Some(self.text.clone());
                    s.text_swap = None;
                } else {
                    match &s.shown_text {
                        Some(prev) if prev != &self.text => {
                            let old = prev.clone();
                            s.shown_text = Some(self.text.clone());
                            if !motion::reduced_motion() && is_open {
                                s.text_swap = Some(TextSwap {
                                    old,
                                    new: self.text.clone(),
                                    started_at: at,
                                });
                            } else {
                                s.text_swap = None;
                            }
                        }
                        None => {
                            s.shown_text = Some(self.text.clone());
                        }
                        _ => {}
                    }
                }
                let (txt, t_alpha, swap_running) = match &s.text_swap {
                    Some(swap) => match swap.resolve(at) {
                        Some((t, a)) => (t.clone(), a, true),
                        None => {
                            s.text_swap = None;
                            (self.text.clone(), 1.0, false)
                        }
                    },
                    None => (self.text.clone(), 1.0, false),
                };
                (is_open, is_open || closing, txt, t_alpha, swap_running)
            });

        #[cfg(test)]
        crate::render_log::note(&format!("{}-bubble", self.id), overlay_visible);
        let track = state.read(cx).trigger_bounds.clone();
        let hover_state = state.clone();
        let disabled = self.disabled;
        // Hover is decided by the pointer position over the trigger's bounds, in the capture
        // phase: a button child occludes its ancestors' hitboxes (so `on_hover` on this wrapper
        // would never fire over it) and may stop the event before it bubbles.
        let measure_canvas = canvas(
            move |b, window, _| {
                let prev = track.replace(b);
                if overlay_visible && prev != b {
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

        let overlay = overlay_visible.then(|| {
            let s = state.read(cx);
            let anchor = s.trigger_bounds.get();
            let resolved_cell = s.resolved.clone();
            let (bubble_alpha, scale, travel, anim_running) = if visible {
                let warm = s.timer.is_warm();
                let dur = if warm { TOOLTIP_WARM_FADE } else { TOOLTIP_POP };
                let p = match s.timer.shown_at() {
                    Some(start) => motion::progress(start, dur, at),
                    None => 1.0,
                };
                if warm {
                    let inv = 1.0 - p.clamp(0.0, 1.0);
                    ((1.0 - inv * inv).clamp(0.0, 1.0), 1.0, 0.0, p < 1.0)
                } else if p >= 1.0 {
                    (1.0, 1.0, 0.0, false)
                } else {
                    let e = motion::ease::POP.solve(p);
                    let alpha = e.clamp(0.0, 1.0).powi(2);
                    let scale = POP_START_SCALE + (1.0 - POP_START_SCALE) * e;
                    let travel = POP_TRAVEL * (1.0 - e);
                    (alpha, scale, travel, true)
                }
            } else if let Some(closed_at) = s.closing_at {
                let p = motion::progress(closed_at, TOOLTIP_EXIT, at);
                if p >= 1.0 {
                    (0.0, EXIT_END_SCALE, 0.0, false)
                } else {
                    let e = crate::motion::gsap::POWER2_IN.solve(p);
                    (
                        (1.0 - e).clamp(0.0, 1.0),
                        1.0 - (1.0 - EXIT_END_SCALE) * e,
                        0.0,
                        true,
                    )
                }
            } else {
                (1.0, 1.0, 0.0, false)
            };

            if anim_running || swapping {
                motion::request_frame(window);
            }

            let (_, fg, _) = bubble_colors(&self.theme);
            let ty = self.theme.typography;
            let short = self.max_width.is_none()
                && !display_text.contains('\n')
                && display_text.chars().count() <= SINGLE_LINE_CHARS;
            let limit = self.max_width.unwrap_or(MAX_W);
            let combined_text_alpha = (bubble_alpha * text_alpha).clamp(0.0, 1.0);
            let bubble_id = SharedString::from(format!("{}-bubble", self.id));
            let text_inner = div()
                .debug_selector(move || bubble_id.to_string())
                .when(short, |d| d.whitespace_nowrap())
                .when(!short, |d| d.max_w(px(limit)))
                .px(px(10.0))
                .py(px(6.0))
                .text_color(fg)
                .font_family(ty.ui_family)
                .text_size(px(ty.ui_size_sm))
                .line_height(px(16.0))
                .font_weight(FontWeight::MEDIUM)
                .when(combined_text_alpha < 1.0, |d| {
                    d.opacity(combined_text_alpha)
                })
                .child(display_text)
                .into_any_element();

            let bubble = TooltipBubbleElement {
                inner: text_inner,
                theme: self.theme,
                anchor,
                resolved: resolved_cell.clone(),
                fallback_side: self.side,
                bubble_alpha,
                text_alpha,
                scale,
                travel,
            };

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

        // Leaving starts the 100 ms close delay (web `closeDelay`); it hides when it fires.
        let (close_epoch, close_wait) =
            timer.set_hovered(false, t0 + ms(600)).expect("close delay");
        assert_eq!(close_wait, TooltipTimer::DEFAULT_CLOSE_DELAY);
        assert!(timer.is_visible());
        assert!(timer.fire(close_epoch, t0 + ms(700)));
        assert!(!timer.is_visible());
        assert_eq!(TooltipTimer::last_hidden_at(), Some(t0 + ms(700)));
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
        let a = TooltipTimer::new();
        let b = TooltipTimer::new();
        let mut c = TooltipTimer::new();

        let mut a = a.with_close_delay(Duration::ZERO);
        let mut b = b.with_close_delay(Duration::ZERO);
        let (ep, _) = a.set_hovered(true, t0).expect("initial delay");
        assert!(a.fire(ep, t0 + ms(400)));
        a.set_hovered(false, t0 + ms(1000));

        // 150 ms after closing (< 400 ms warm window): opens immediately with no timer.
        assert!(b.set_hovered(true, t0 + ms(1150)).is_none());
        assert!(b.is_visible());
        assert!(b.is_warm());
        b.set_hovered(false, t0 + ms(1200));

        // 400 ms after closing (not < 400 ms): full 400 ms delay is restored.
        let (_, delay) = c
            .set_hovered(true, t0 + ms(1600))
            .expect("warm window expired -> needs delay");
        assert_eq!(delay, TooltipTimer::DEFAULT_DELAY);
        assert!(!c.is_visible());
    }

    #[test]
    fn timer_focus_and_escape_dismiss_behavior() {
        TooltipTimer::clear_last_hidden();
        let t0 = Instant::now();
        let mut timer = TooltipTimer::new();

        // Keyboard focus shows it at once (web: focus opens without the delay).
        assert!(timer.set_focused(true, t0).is_none());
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
        assert!(probe.requested() > 0, "220 ms pop should request frames");

        settle(vcx);
        assert_idle(vcx);

        // Moving off waits the 100 ms close delay, then the 120 ms exit fade settles to 0 frames.
        vcx.simulate_mouse_move(point(px(2.0), px(2.0)), None, Modifiers::none());
        render_frame(vcx);
        assert!(
            crate::render_log::visible("wrap-bubble"),
            "still open during the close delay"
        );
        let exit_probe = FrameProbe::start();
        advance(TooltipTimer::DEFAULT_CLOSE_DELAY);
        vcx.executor()
            .advance_clock(TooltipTimer::DEFAULT_CLOSE_DELAY);
        vcx.run_until_parked();
        render_frame(vcx);
        assert!(
            exit_probe.requested() > 0,
            "120 ms exit should request frames"
        );
        settle(vcx);
        assert!(!crate::render_log::visible("wrap-bubble"));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn tooltip_wrap_text_swap_animates_smoothly_and_settles_idle(cx: &mut TestAppContext) {
        TooltipTimer::clear_last_hidden();
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();

        struct Host {
            text: SharedString,
        }
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let theme = Theme::dark();
                div().size_full().p(px(80.0)).child(
                    TooltipWrap::new(
                        "swap-wrap",
                        &theme,
                        self.text.clone(),
                        Button::tonal("swap-btn", &theme, "Acción"),
                    )
                    .delay(Duration::ZERO),
                )
            }
        }

        let (view, vcx) = open_window(cx, |_, _| Host {
            text: SharedString::from("Primero"),
        });
        let center = bounds_of(vcx, "swap-wrap").unwrap().center();
        vcx.simulate_mouse_move(center, None, Modifiers::none());
        render_frame(vcx);
        settle(vcx);
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.text = SharedString::from("Segundo");
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "text swap should animate");
        settle(vcx);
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
