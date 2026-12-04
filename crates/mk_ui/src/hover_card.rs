//! `HoverCard`: a non-modal preview that opens under the pointer or with keyboard focus.
//!
//! Web parity (`components/hover-card`, `hover-card/engine.ts`, `hover-card.css`):
//!
//! - Pointer hover opens after 120 ms and closes after 140 ms ([`HoverIntent`]); keyboard focus
//!   opens at once and without the entrance animation.
//! - The panel grows out of the trigger's centre: it enters at `scale .7`, `y 8` in 300 ms on
//!   `cubic-bezier(.1,.8,0,1.1)` and folds back at `scale .3` in 220 ms on
//!   `cubic-bezier(.4,0,1,1)` (`hover-card.css:10-22`). GPUI has no per-element blur, so the
//!   opacity enters on `e²` (the kit's blur stand-in, `docs/teoria-de-diseno.md` §8.3); the
//!   surface is the web's **inverse glass** without `backdrop-filter: blur` (a 86 % tint plus a
//!   30 % inner hairline stands in for the bevel).
//! - The panel flips to the other side when its own side has no room and shifts horizontally away
//!   from the edges ([`positioner`](crate::positioner), gap and margin both 12 px), like the web
//!   `data-mk-side` / `--mk-hover-shift`.
//! - The pointer may travel from the trigger into the panel (the web's invisible bridge) and the
//!   panel's content can take focus; it does not trap focus.
//! - `Esc` closes and returns the focus to the trigger.
//! - 0 frames at rest; instant and motionless under [`reduced_motion`](crate::reduced_motion).
//!
//! ```ignore
//! HoverCard::new("preview", &theme, Button::tonal("open", &theme, "Ver estudio").on_click(..))
//!     .side(Side::Top)
//!     .child("Contenido de la vista previa")
//! ```

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, ContentMask, Context, DispatchPhase, Element, ElementId, FocusHandle,
    GlobalElementId, HitboxBehavior, InspectorElementId, IntoElement, LayoutId, Modifiers,
    MouseExitEvent, MouseMoveEvent, Pixels, RenderOnce, SharedString, Style, Subscription, Task,
    Window, deferred, div, point, prelude::*, px, size,
};
use mk_theme::motion::CubicBezier;
use mk_theme::palette::GLASS_INVERSE_ALPHA;
use mk_theme::{Rgba, Theme, rgb};

use crate::focus::{FocusNext, FocusPrev};
use crate::motion::{self, HoverIntent};
use crate::overlay::morph_surface::{SurfaceAlphas, SurfaceLook, paint_surface};
use crate::positioner::{Align, Positioned, Side};

/// Hover open delay (`hover-card/engine.ts:40`).
pub const HOVER_CARD_OPEN_DELAY: Duration = Duration::from_millis(120);
/// Hover close delay (`hover-card/engine.ts:41`).
pub const HOVER_CARD_CLOSE_DELAY: Duration = Duration::from_millis(140);
/// Entrance length (`hover-card.css:13`, `0.3s`).
pub const HOVER_CARD_ENTER_DURATION: Duration = Duration::from_millis(300);
/// Exit length (`hover-card.css:17`, `0.22s`).
pub const HOVER_CARD_EXIT_DURATION: Duration = Duration::from_millis(220);
/// Scale the panel pops in from (`hover-card.css:13`).
pub const HOVER_CARD_ENTER_SCALE: f32 = 0.7;
/// Scale the panel folds back to (`hover-card.css:17`).
pub const HOVER_CARD_EXIT_SCALE: f32 = 0.3;
/// Entrance drop, in px (`hover-card.css:13`, `translateY(8px)`).
pub const HOVER_CARD_ENTER_TRAVEL: f32 = 8.0;
/// Exit drop, in px (`hover-card.css:17`, `translateY(10px)`).
pub const HOVER_CARD_EXIT_TRAVEL: f32 = 10.0;
/// Distance between trigger and panel (`hover-card.css:6`, `0.75rem`).
pub const HOVER_CARD_GAP: f32 = 12.0;
/// Clearance kept from the viewport edges (`engine.ts:29`, `EDGE`).
pub const HOVER_CARD_EDGE: f32 = 12.0;
/// Panel corner radius (`--mk-radius-lg`).
pub const HOVER_CARD_RADIUS: f32 = 24.0;
/// Panel width (`min(19rem, ...)`, `hover-card.css:6`).
pub const HOVER_CARD_WIDTH: f32 = 304.0;
/// Panel padding (`1.25rem`, `hover-card.css:6`).
pub const HOVER_CARD_PADDING: f32 = 20.0;

/// Entrance curve `cubic-bezier(.1,.8,0,1.1)`.
pub const HOVER_CARD_ENTER_EASE: CubicBezier = CubicBezier::new(0.1, 0.8, 0.0, 1.1);
/// Exit curve `cubic-bezier(.4,0,1,1)`.
pub const HOVER_CARD_EXIT_EASE: CubicBezier = CubicBezier::new(0.4, 0.0, 1.0, 1.0);

/// Where the panel is inside its entrance / exit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoverCardPose {
    pub opacity: f32,
    pub scale: f32,
    /// Distance travelled toward the trigger, in px (always positive; the side decides the sign).
    pub travel: f32,
}

impl HoverCardPose {
    /// Fully open, in place.
    pub const REST: Self = Self {
        opacity: 1.0,
        scale: 1.0,
        travel: 0.0,
    };

    /// Whether this is exactly the resting pose.
    pub fn is_rest(self) -> bool {
        self == Self::REST
    }
}

/// Entrance pose `at`, `started` when the panel opened (web `mk-hover-card-in` / `-down`).
///
/// The opacity enters on `e²` to stand in for the web's `blur(32px) → 0` (GPUI cannot blur an
/// element). The scale and drop follow the same curve, so the slight overshoot of the bezier reads.
pub fn hover_card_enter_pose(started: Instant, at: Instant) -> HoverCardPose {
    let t = motion::progress(started, HOVER_CARD_ENTER_DURATION, at);
    let e = HOVER_CARD_ENTER_EASE.solve(t);
    HoverCardPose {
        opacity: e.clamp(0.0, 1.0).powi(2),
        scale: HOVER_CARD_ENTER_SCALE + (1.0 - HOVER_CARD_ENTER_SCALE) * e,
        travel: HOVER_CARD_ENTER_TRAVEL * (1.0 - e),
    }
}

/// Exit pose `at`, `started` when the close began (web `mk-hover-card-out` / `-out-up`).
pub fn hover_card_exit_pose(started: Instant, at: Instant) -> HoverCardPose {
    let t = motion::progress(started, HOVER_CARD_EXIT_DURATION, at);
    let e = HOVER_CARD_EXIT_EASE.solve(t).clamp(0.0, 1.0);
    HoverCardPose {
        opacity: 1.0 - e,
        scale: 1.0 - (1.0 - HOVER_CARD_EXIT_SCALE) * e,
        travel: HOVER_CARD_EXIT_TRAVEL * e,
    }
}

/// `bounds` expanded by `gap` above and below: the web's invisible bridge
/// (`hover-card.css:15`, `inset: -1rem 0`) that lets the pointer cross the gap.
fn bridge_bounds(bounds: Bounds<Pixels>, gap: f32) -> Bounds<Pixels> {
    Bounds::new(
        point(bounds.origin.x, bounds.origin.y - px(gap)),
        size(bounds.size.width, bounds.size.height + px(gap * 2.0)),
    )
}

fn glass_colors(theme: &Theme) -> (Rgba, Rgba, Rgba) {
    let roles = theme.mk_roles();
    let mut bg = rgb(roles.glass_inverse);
    bg.a = GLASS_INVERSE_ALPHA;
    let fg = rgb(roles.on_glass_inverse);
    // `--mk-glass-bevel`: the inset 1 px highlights are approximated by a 30 % inner hairline of
    // the background colour (GPUI box shadows cannot be inset).
    let border = Rgba {
        a: 0.30,
        ..theme.colors.bg
    };
    (bg, fg, border)
}

struct HoverCardState {
    intent: HoverIntent,
    disabled: bool,
    focus_handle: FocusHandle,
    trigger_focus: Option<FocusHandle>,
    trigger_bounds: Rc<Cell<Bounds<Pixels>>>,
    panel_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    closing_at: Option<Instant>,
    /// The panel was opened by keyboard focus: shown at once, hidden at once (no entrance / exit).
    keyboard_open: bool,
    prev_visible: bool,
    scheduled_task: Option<Task<()>>,
    esc_sub: Option<Subscription>,
    focus_subs: Option<(Subscription, Subscription)>,
}

impl HoverCardState {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            intent: HoverIntent::new(HOVER_CARD_OPEN_DELAY, HOVER_CARD_CLOSE_DELAY),
            disabled: false,
            focus_handle: cx.focus_handle().tab_stop(false),
            trigger_focus: None,
            trigger_bounds: Rc::new(Cell::new(Bounds::default())),
            panel_bounds: Rc::new(Cell::new(None)),
            closing_at: None,
            keyboard_open: false,
            prev_visible: false,
            scheduled_task: None,
            esc_sub: None,
            focus_subs: None,
        }
    }

    fn sync_config(
        &mut self,
        open: Duration,
        close: Duration,
        disabled: bool,
        trigger_focus: Option<FocusHandle>,
        cx: &mut Context<Self>,
    ) {
        self.disabled = disabled;
        self.trigger_focus = trigger_focus;
        self.intent.set_open_delay(open);
        self.intent.set_close_delay(close);
        if disabled && (self.intent.is_active() || self.intent.is_visible()) {
            self.reset();
            cx.notify();
        }
    }

    fn on_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.disabled && hovered {
            return;
        }
        let was_visible = self.intent.is_visible();
        let pending = self.intent.set_hovered(hovered, motion::now());
        self.apply_pending(was_visible, pending, cx);
    }

    fn on_focused(&mut self, focused: bool, cx: &mut Context<Self>) {
        if self.disabled && focused {
            return;
        }
        let was_visible = self.intent.is_visible();
        let pending = self.intent.set_focused(focused, motion::now());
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
                    if s.intent.fire(epoch, motion::now()) {
                        s.commit(was_visible, cx);
                    }
                });
            }));
        } else {
            self.scheduled_task = None;
            self.commit(was_visible, cx);
        }
    }

    /// Applies the visibility change the intent just made: starts or cancels the fold and the `Esc`
    /// listener.
    fn commit(&mut self, was_visible: bool, cx: &mut Context<Self>) {
        let now_visible = self.intent.is_visible();
        if now_visible && !was_visible {
            self.closing_at = None;
            self.keyboard_open = self.intent.is_focused() && !self.intent.is_hovered();
            self.sync_esc(cx);
            cx.notify();
        } else if !now_visible && was_visible {
            // The web folds back into the trigger only when the last input was a pointer; a card
            // opened from the keyboard (or with reduced motion) disappears at once.
            self.closing_at = (!self.keyboard_open && !motion::reduced_motion()).then(motion::now);
            self.sync_esc(cx);
            cx.notify();
        } else if now_visible {
            self.sync_esc(cx);
        }
    }

    fn sync_esc(&mut self, cx: &mut Context<Self>) {
        if self.intent.is_visible() {
            if self.esc_sub.is_some() {
                return;
            }
            let weak = cx.weak_entity();
            self.esc_sub = Some(cx.intercept_keystrokes(move |ev, window, cx| {
                if ev.keystroke.key != "escape" || ev.keystroke.modifiers != Modifiers::default() {
                    return;
                }
                let trigger = weak.upgrade().map(|state| {
                    let state = state.read(cx);
                    state
                        .trigger_focus
                        .clone()
                        .unwrap_or_else(|| state.focus_handle.clone())
                });
                let hidden = weak
                    .update(cx, |s, cx| {
                        if !s.intent.dismiss(motion::now()) {
                            return false;
                        }
                        s.scheduled_task = None;
                        s.esc_sub = None;
                        s.closing_at =
                            (!s.keyboard_open && !motion::reduced_motion()).then(motion::now);
                        s.keyboard_open = false;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if hidden {
                    if let Some(trigger) = trigger {
                        window.focus(&trigger);
                    }
                    cx.stop_propagation();
                }
            }));
        } else {
            self.esc_sub = None;
        }
    }

    fn ensure_focus_subs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.focus_subs.is_some() {
            return;
        }
        let handle = self.focus_handle.clone();
        let weak_in = cx.weak_entity();
        let sub_in = window.on_focus_in(&handle, cx, move |_, cx| {
            let _ = weak_in.update(cx, |s, cx| s.on_focused(true, cx));
        });
        let weak_out = cx.weak_entity();
        let sub_out = window.on_focus_out(&handle, cx, move |_, _, cx| {
            let _ = weak_out.update(cx, |s, cx| s.on_focused(false, cx));
        });
        self.focus_subs = Some((sub_in, sub_out));
    }

    fn reset(&mut self) {
        self.intent.reset();
        self.closing_at = None;
        self.keyboard_open = false;
        self.prev_visible = false;
        self.scheduled_task = None;
        self.esc_sub = None;
        self.panel_bounds.set(None);
    }
}

struct HoverCardPanelElement {
    inner: AnyElement,
    open: bool,
    scale: f32,
    opacity: f32,
    /// Unsigned travel; the resolved side gives it its sign.
    travel: f32,
    anchor_center_x: Pixels,
    side: Rc<Cell<Side>>,
    look: SurfaceLook,
    panel_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

struct HoverCardPanelPrepaint {
    rect: Bounds<Pixels>,
}

impl IntoElement for HoverCardPanelElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for HoverCardPanelElement {
    type RequestLayoutState = LayoutId;
    type PrepaintState = HoverCardPanelPrepaint;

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
        let inner_layout_id = self.inner.request_layout(window, cx);
        let style = Style {
            position: gpui::Position::Absolute,
            display: gpui::Display::Flex,
            ..Style::default()
        };
        let layout_id = window.request_layout(style, [inner_layout_id], cx);
        (layout_id, inner_layout_id)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        inner_layout_id: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.panel_bounds.set(Some(bounds));
        let side = self.side.get();
        let signed_travel = if side == Side::Bottom {
            -self.travel
        } else {
            self.travel
        };

        let w = f32::from(bounds.size.width);
        let h = f32::from(bounds.size.height);
        let ox = f32::from(self.anchor_center_x) - f32::from(bounds.left());
        let oy = if side == Side::Top { h } else { 0.0 };
        let sw = w * self.scale;
        let sh = h * self.scale;
        let rect = Bounds::new(
            point(
                bounds.origin.x + px(ox * (1.0 - self.scale)),
                bounds.origin.y + px(oy * (1.0 - self.scale) + signed_travel),
            ),
            size(px(sw), px(sh)),
        );

        let inner_bounds = window.layout_bounds(*inner_layout_id);
        let delta = rect.center() - inner_bounds.center();
        // While closing, an empty mask keeps the shrinking content's hitboxes from catching clicks.
        let mask = if self.open { rect } else { Bounds::default() };
        if self.open {
            window.insert_hitbox(bounds, HitboxBehavior::BlockMouse);
        }
        window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
            window.with_element_offset(point(delta.x.round(), delta.y.round()), |window| {
                self.inner.prepaint(window, cx);
            });
        });
        HoverCardPanelPrepaint { rect }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _inner_layout_id: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.opacity <= 0.001 {
            return;
        }
        let rect = prepaint.rect;
        let radii = gpui::Corners::all(px(HOVER_CARD_RADIUS)).clamp_radii_for_quad_size(rect.size);
        let inner = &mut self.inner;
        paint_surface(
            window,
            rect,
            radii,
            &self.look,
            SurfaceAlphas {
                surface: self.opacity,
                shadow: self.opacity,
                face: 0.0,
            },
            None,
            |window| inner.paint(window, cx),
        );
    }
}

type ChangeFn = Rc<dyn Fn(bool, &mut Window, &mut App) + 'static>;

/// A trigger plus a non-modal preview panel.
///
/// The caller passes the trigger element and the panel's children; the component owns the hover /
/// focus timing and the entrance / exit. `side` is the preferred side (`Top` by default) and flips
/// when the viewport has no room there.
#[derive(IntoElement)]
pub struct HoverCard {
    id: SharedString,
    theme: Theme,
    trigger: AnyElement,
    side: Side,
    open_delay: Duration,
    close_delay: Duration,
    width: Option<f32>,
    padding: f32,
    disabled: bool,
    focusable: bool,
    trigger_focus: Option<FocusHandle>,
    on_open_change: Option<ChangeFn>,
    children: Vec<AnyElement>,
}

impl HoverCard {
    /// `trigger` is the element the panel grows out of (always rendered).
    pub fn new(id: impl Into<SharedString>, theme: &Theme, trigger: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            trigger: trigger.into_any_element(),
            side: Side::Top,
            open_delay: HOVER_CARD_OPEN_DELAY,
            close_delay: HOVER_CARD_CLOSE_DELAY,
            width: None,
            padding: HOVER_CARD_PADDING,
            disabled: false,
            focusable: false,
            trigger_focus: None,
            on_open_change: None,
            children: Vec::new(),
        }
    }

    /// Preferred side (`Side::Top` / `Side::Bottom`; other sides fall back to `Top`).
    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    /// Delay before the pointer opens the panel (default 120 ms).
    pub fn open_delay(mut self, delay: Duration) -> Self {
        self.open_delay = delay;
        self
    }

    /// Delay before the pointer closes the panel (default 140 ms).
    pub fn close_delay(mut self, delay: Duration) -> Self {
        self.close_delay = delay;
        self
    }

    /// Fixed panel width in px (default 304, capped to the viewport).
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Inner padding in px (default 20).
    pub fn padding(mut self, padding: f32) -> Self {
        self.padding = padding;
        self
    }

    /// Disables hover / focus opening (an open panel closes).
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Makes the wrapper itself a tab stop (for a non-interactive trigger). Interactive triggers
    /// such as [`Button`](crate::Button) are already reachable by `Tab` and open the card when
    /// focused; this is only needed for plain content.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// The handle `Esc` returns the focus to (default: the wrapper's own handle).
    pub fn trigger_focus(mut self, handle: FocusHandle) -> Self {
        self.trigger_focus = Some(handle);
        self
    }

    /// Called when the panel opens (`true`) or starts closing (`false`).
    pub fn on_open_change(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_open_change = Some(Rc::new(f));
        self
    }

    /// The glass panel alone, for galleries and docs (no trigger, no hover).
    ///
    /// ```ignore
    /// HoverCard::preview(&theme).child("Static panel");
    /// ```
    pub fn preview(theme: &Theme) -> HoverCardPreview {
        HoverCardPreview::new(theme)
    }
}

/// The non-interactive inverse-glass panel of a [`HoverCard`] (see [`HoverCard::preview`]).
#[derive(IntoElement)]
pub struct HoverCardPreview {
    theme: Theme,
    width: f32,
    padding: f32,
    children: Vec<AnyElement>,
}

impl HoverCardPreview {
    pub fn new(theme: &Theme) -> Self {
        Self {
            theme: *theme,
            width: HOVER_CARD_WIDTH,
            padding: HOVER_CARD_PADDING,
            children: Vec::new(),
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn padding(mut self, padding: f32) -> Self {
        self.padding = padding;
        self
    }
}

impl ParentElement for HoverCardPreview {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for HoverCardPreview {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let (bg, fg, border) = glass_colors(&self.theme);
        let ty = self.theme.typography;
        let shadows = vec![gpui::BoxShadow {
            color: Rgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.40,
            }
            .into(),
            offset: point(px(0.0), px(12.0)),
            blur_radius: px(32.0),
            spread_radius: px(-12.0),
        }];
        div()
            .w(px(self.width))
            .p(px(self.padding))
            .rounded(px(HOVER_CARD_RADIUS))
            .bg(bg)
            .border_1()
            .border_color(border)
            .shadow(shadows)
            .flex()
            .flex_col()
            .gap(px(12.0))
            .text_color(fg)
            .font_family(ty.ui_family)
            .text_size(px(ty.ui_size_md))
            .children(self.children)
    }
}

impl ParentElement for HoverCard {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for HoverCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let state_id = ElementId::NamedChild(
            Box::new(ElementId::from(self.id.clone())),
            SharedString::new_static("hc-state"),
        );
        let state = window.use_keyed_state(state_id, cx, |_, cx| HoverCardState::new(cx));
        state.update(cx, |s, cx| {
            s.sync_config(
                self.open_delay,
                self.close_delay,
                self.disabled,
                self.trigger_focus.clone(),
                cx,
            );
            if !self.disabled {
                s.ensure_focus_subs(window, cx);
            } else {
                s.focus_subs = None;
            }
        });

        let at = motion::now();
        let side = match self.side {
            Side::Bottom => Side::Bottom,
            _ => Side::Top,
        };
        let focusable = self.focusable && !self.disabled;

        let (
            visible,
            entering,
            closing,
            show,
            open_changed,
            entered_at,
            closing_at,
            trigger_bounds,
            panel_bounds,
            focus_handle,
        ) = state.update(cx, |s, _| {
            if let Some(started) = s.closing_at
                && (motion::reduced_motion()
                    || motion::progress(started, HOVER_CARD_EXIT_DURATION, at) >= 1.0)
            {
                s.closing_at = None;
            }
            let visible = s.intent.is_visible();
            let changed = visible != s.prev_visible;
            s.prev_visible = visible;
            let show = visible || s.closing_at.is_some();
            if !show {
                s.panel_bounds.set(None);
            }
            (
                visible,
                visible && !s.keyboard_open && !motion::reduced_motion(),
                s.closing_at.is_some(),
                show,
                changed,
                s.intent.shown_at(),
                s.closing_at,
                s.trigger_bounds.clone(),
                s.panel_bounds.clone(),
                s.focus_handle.clone(),
            )
        });

        if open_changed && let Some(f) = &self.on_open_change {
            f(visible, window, cx);
        }

        #[cfg(test)]
        crate::render_log::note(&format!("{}-panel", self.id), show);

        let pose = if visible {
            if !entering {
                HoverCardPose::REST
            } else {
                entered_at.map_or(HoverCardPose::REST, |started| {
                    hover_card_enter_pose(started, at)
                })
            }
        } else if let Some(started) = closing_at {
            hover_card_exit_pose(started, at)
        } else {
            HoverCardPose::REST
        };

        let animating = if visible {
            entering && !pose.is_rest()
        } else {
            closing && !motion::reduced_motion()
        };
        if animating {
            motion::request_frame(window);
        }

        let (bg, fg, border) = glass_colors(&self.theme);
        let width = self
            .width
            .unwrap_or(HOVER_CARD_WIDTH)
            .min(f32::from(window.viewport_size().width) - HOVER_CARD_EDGE * 2.0)
            .max(120.0);
        let ty = self.theme.typography;

        let panel = show.then(|| {
            let panel_selector = format!("{}-panel", self.id);
            let body = div()
                .relative()
                .debug_selector(move || panel_selector)
                .w(px(width))
                .p(px(self.padding))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .text_color(fg)
                .font_family(ty.ui_family)
                .text_size(px(ty.ui_size_md))
                .children(self.children);
            let resolved_side: Rc<Cell<Side>> = Rc::new(Cell::new(side));
            let side_cell = resolved_side.clone();
            let anchor_center_x = trigger_bounds.get().center().x;
            let shadows = vec![gpui::BoxShadow {
                color: Rgba {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.40,
                }
                .into(),
                offset: point(px(0.0), px(12.0)),
                blur_radius: px(32.0),
                spread_radius: px(-12.0),
            }];
            let panel_bounds_cell = panel_bounds.clone();
            deferred(
                Positioned::new(trigger_bounds.get())
                    .preferred_side(side)
                    .align(Align::Start)
                    .offset(px(HOVER_CARD_GAP))
                    .margin(px(HOVER_CARD_EDGE))
                    .on_position(move |res| side_cell.set(res.side))
                    .child(HoverCardPanelElement {
                        inner: body.into_any_element(),
                        open: visible,
                        scale: pose.scale,
                        opacity: pose.opacity,
                        travel: pose.travel,
                        anchor_center_x,
                        side: resolved_side,
                        look: SurfaceLook {
                            fill: bg,
                            border: Some(border),
                            shadows,
                            radius: HOVER_CARD_RADIUS,
                        },
                        panel_bounds: panel_bounds_cell,
                    }),
            )
            .with_priority(1)
            .into_any_element()
        });

        let track = trigger_bounds;
        let panel_hit = panel_bounds;
        let hover_state = state.clone();
        let disabled = self.disabled;
        let measure_canvas = gpui::canvas(
            move |b, window, _| {
                let prev = track.replace(b);
                if (visible || closing) && prev != b {
                    window.on_next_frame(|window, _| window.refresh());
                }
            },
            move |bounds, (), window, _| {
                if disabled {
                    return;
                }
                let moved = hover_state.clone();
                let panel_hit = panel_hit.clone();
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let inside = bounds.contains(&ev.position)
                        || panel_hit.get().is_some_and(|b| {
                            bridge_bounds(b, HOVER_CARD_GAP).contains(&ev.position)
                        });
                    moved.update(cx, |s, cx| {
                        if s.intent.is_hovered() != inside {
                            s.on_hovered(inside, cx);
                        }
                    });
                });
                let exited = hover_state;
                window.on_mouse_event(move |_: &MouseExitEvent, _, _, cx| {
                    exited.update(cx, |s, cx| {
                        if s.intent.is_hovered() {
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

        let mut root = div()
            .id(ElementId::from(self.id.clone()))
            .debug_selector({
                let id = self.id.clone();
                move || id.to_string()
            })
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .track_focus(&focus_handle);
        if !self.disabled {
            root = root.tab_stop(focusable);
            if focusable {
                root = root
                    .tab_index(0)
                    .on_action(|_: &FocusNext, window, _| window.focus_next())
                    .on_action(|_: &FocusPrev, window, _| window.focus_prev())
                    .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                        window.prevent_default()
                    });
            }
        }
        root.child(self.trigger)
            .child(measure_canvas)
            .children(panel)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext, Window, div, px};
    use mk_theme::Theme;

    use super::*;
    use crate::button::Button;
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{bounds_of, open_window, press};

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn entrance_pops_from_seventy_percent_and_overshoots() {
        let _r = reduced_motion_override(false);
        let t0 = Instant::now();
        let start = hover_card_enter_pose(t0, t0);
        assert!(start.opacity.abs() < 1e-6);
        assert!((start.scale - HOVER_CARD_ENTER_SCALE).abs() < 1e-6);
        assert!((start.travel - HOVER_CARD_ENTER_TRAVEL).abs() < 1e-6);
        let peak = (0..=300)
            .map(|m| hover_card_enter_pose(t0, t0 + ms(m)).scale)
            .fold(0.0_f32, f32::max);
        assert!(peak >= 1.0, "the bezier overshoots the final scale: {peak}");
        let end = hover_card_enter_pose(t0, t0 + HOVER_CARD_ENTER_DURATION);
        assert_eq!(end, HoverCardPose::REST);
    }

    #[test]
    fn exit_folds_to_thirty_percent_in_220_ms() {
        let _r = reduced_motion_override(false);
        let t0 = Instant::now();
        let end = hover_card_exit_pose(t0, t0 + HOVER_CARD_EXIT_DURATION);
        assert!(end.opacity.abs() < 1e-6);
        assert!((end.scale - HOVER_CARD_EXIT_SCALE).abs() < 1e-6);
        assert!((end.travel - HOVER_CARD_EXIT_TRAVEL).abs() < 1e-6);
        let mid = hover_card_exit_pose(t0, t0 + HOVER_CARD_EXIT_DURATION / 2);
        assert!(mid.opacity > 0.0 && mid.opacity < 1.0);
        assert!(mid.scale > HOVER_CARD_EXIT_SCALE && mid.scale < 1.0);
    }

    #[test]
    fn reduced_motion_is_final_state_at_once() {
        let _r = reduced_motion_override(true);
        let t0 = Instant::now();
        assert_eq!(hover_card_enter_pose(t0, t0), HoverCardPose::REST);
        let gone = hover_card_exit_pose(t0, t0);
        assert_eq!(gone.opacity, 0.0);
        assert!((gone.scale - HOVER_CARD_EXIT_SCALE).abs() < 1e-6);
    }

    #[test]
    fn bridge_expands_above_and_below_only() {
        let b = Bounds::new(point(px(40.0), px(100.0)), size(px(200.0), px(80.0)));
        let bridge = bridge_bounds(b, 12.0);
        assert_eq!(bridge.left(), px(40.0));
        assert_eq!(bridge.top(), px(88.0));
        assert_eq!(bridge.right(), px(240.0));
        assert_eq!(bridge.bottom(), px(192.0));
    }

    struct Host {
        disabled: bool,
        side: Side,
        focusable: bool,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            div().size_full().p(px(120.0)).child(
                HoverCard::new(
                    "hc",
                    &theme,
                    Button::tonal("hc-trigger", &theme, "Ver estudio").on_click(|_, _, _| {}),
                )
                .side(self.side)
                .focusable(self.focusable)
                .disabled(self.disabled)
                .child(div().child("Vista previa del estudio"))
                .child(div().child("Última edición hace 2 h")),
            )
        }
    }

    fn host(
        cx: &mut TestAppContext,
        host: Host,
    ) -> (gpui::Entity<Host>, &mut gpui::VisualTestContext) {
        open_window(cx, |_, _| host)
    }

    #[gpui::test]
    fn pointer_opens_after_120_ms_and_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = host(
            cx,
            Host {
                disabled: false,
                side: Side::Top,
                focusable: false,
            },
        );
        assert_idle(vcx);

        let center = bounds_of(vcx, "hc").unwrap().center();
        vcx.simulate_mouse_move(center, None, Modifiers::none());
        render_frame(vcx);
        assert!(
            !crate::render_log::visible("hc-panel"),
            "the pointer waits for the open delay"
        );

        advance(ms(100));
        vcx.executor().advance_clock(ms(100));
        vcx.run_until_parked();
        render_frame(vcx);
        assert!(!crate::render_log::visible("hc-panel"));

        advance(ms(30));
        vcx.executor().advance_clock(ms(30));
        vcx.run_until_parked();
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(crate::render_log::visible("hc-panel"), "opens after 120 ms");
        assert!(probe.requested() > 0, "the entrance asks for frames");
        settle(vcx);
        assert_idle(vcx);
        let _ = view;
    }

    #[gpui::test]
    fn leaving_closes_after_140_ms_and_folds_to_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_view, vcx) = host(
            cx,
            Host {
                disabled: false,
                side: Side::Bottom,
                focusable: false,
            },
        );
        let center = bounds_of(vcx, "hc").unwrap().center();
        vcx.simulate_mouse_move(center, None, Modifiers::none());
        advance(ms(120));
        vcx.executor().advance_clock(ms(120));
        vcx.run_until_parked();
        render_frame(vcx);
        settle(vcx);
        assert!(crate::render_log::visible("hc-panel"));

        vcx.simulate_mouse_move(point(px(2.0), px(2.0)), None, Modifiers::none());
        render_frame(vcx);
        assert!(
            crate::render_log::visible("hc-panel"),
            "still open while closing"
        );
        advance(ms(140));
        vcx.executor().advance_clock(ms(140));
        vcx.run_until_parked();
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "the fold asks for frames");
        settle(vcx);
        assert!(!crate::render_log::visible("hc-panel"));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn keyboard_focus_opens_without_entrance_and_escape_restores_focus(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_view, vcx) = host(
            cx,
            Host {
                disabled: false,
                side: Side::Top,
                focusable: true,
            },
        );
        assert_idle(vcx);

        press(vcx, "tab");
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            crate::render_log::visible("hc-panel"),
            "focus opens the panel at once"
        );
        assert_eq!(probe.requested(), 0, "a keyboard opening has no entrance");
        assert_idle(vcx);

        press(vcx, "escape");
        render_frame(vcx);
        assert!(
            !crate::render_log::visible("hc-panel"),
            "Escape hides a keyboard card at once"
        );
        assert_idle(vcx);
    }

    #[gpui::test]
    fn disabled_never_opens(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_view, vcx) = host(
            cx,
            Host {
                disabled: true,
                side: Side::Top,
                focusable: false,
            },
        );
        let center = bounds_of(vcx, "hc").unwrap().center();
        vcx.simulate_mouse_move(center, None, Modifiers::none());
        advance(ms(200));
        vcx.executor().advance_clock(ms(200));
        vcx.run_until_parked();
        render_frame(vcx);
        assert!(!crate::render_log::visible("hc-panel"));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_is_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (_view, vcx) = host(
            cx,
            Host {
                disabled: false,
                side: Side::Top,
                focusable: false,
            },
        );
        let center = bounds_of(vcx, "hc").unwrap().center();
        vcx.simulate_mouse_move(center, None, Modifiers::none());
        advance(ms(120));
        vcx.executor().advance_clock(ms(120));
        vcx.run_until_parked();
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(crate::render_log::visible("hc-panel"));
        assert_eq!(probe.requested(), 0, "reduced motion asks for no frames");
        assert_idle(vcx);
    }
}
