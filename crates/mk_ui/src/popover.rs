//! `Popover`: a floating panel with physical origin.
//!
//! It morphs out of the trigger that opens it (via [`motion::Morph`](crate::motion::Morph) and
//! [`positioner`](crate::positioner)), flips and clamps inside the viewport, and costs nothing at
//! rest: the 320 ms open / 240 ms close morph asks for frames only while moving, after which the
//! window is idle again (`0` frames at rest). With reduced motion (see
//! [`crate::set_reduced_motion`]) it opens and closes instantaneously.
//!
//! # Parity with web `@yewdiel21/motion-kit`
//!
//! - Uses `Radius::MD` (`16` px), `surface_2`, `1` px `outline_soft` border, and
//!   [`elevation::shadow`](crate::elevation::shadow).
//! - Open / close morph durations are `320` ms / `240` ms (tuned for responsive desktop
//!   interactions vs web's `450` ms `SIGNATURE` / `350` ms menu timing).
//! - Narrow windows (`< 720` px) with `.sheet_when_narrow(true)` open as a bottom sheet with
//!   `scrim` backdrop and `ease::SHEET` slide-up.
//!
//! # Esc & focus
//!
//! Two paths close an open popover, both ending in `on_dismiss`:
//!
//! * the panel is a key context ([`CONTEXT`]) that handles the [`Cancel`] action (`Esc` is bound
//!   to it by [`init`](crate::init)): it runs when focus is inside the panel and needs no help
//!   from the app;
//! * while open, an interceptor catches `Esc` wherever the focus is (a terminal behind the panel
//!   must not receive it). On by default, `.esc_interceptor(false)` leaves only the focus-scoped
//!   action, for hosts that route `Esc` themselves.
//!
//! When `open` flips back to `false` and focus is inside the panel, focus is restored to the
//! element that held focus before opening.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, BorderStyle, Bounds, BoxShadow, ContentMask, Context, Corners, DispatchPhase,
    Display, Edges, Element, ElementId, FocusHandle, GlobalElementId, HitboxBehavior,
    InspectorElementId, IntoElement, LayoutId, Modifiers, MouseDownEvent, ParentElement, Pixels,
    Point, Position, RenderOnce, Rgba, SharedString, Size, Style, Subscription, Window, actions,
    canvas, deferred, div, point, prelude::*, px, size,
};
use mk_theme::{Radius, Theme, motion::ease};

use crate::motion::{
    Enter, Morph, MorphFrame, Stagger, Tween, elevation, enter_pose, now, reduced_motion,
    request_frame,
};
#[cfg(test)]
use crate::positioner::ResolvedPosition;
use crate::positioner::{Align, PositionRequest, Side, resolve_position};

actions!(
    mk_popover,
    [
        /// `Esc` inside an open popover: dismiss it (runs `on_dismiss`).
        Cancel,
    ]
);

/// Key context of the popover panel.
pub const CONTEXT: &str = "MkPopover";

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys([gpui::KeyBinding::new("escape", Cancel, Some(CONTEXT))]);
}

/// Where the panel opens relative to its trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Placement {
    /// Below the trigger, left edges aligned.
    #[default]
    BottomStart,
    /// Below the trigger, right edges aligned.
    BottomEnd,
    /// Above the trigger, left edges aligned.
    TopStart,
    /// Above the trigger, right edges aligned.
    TopEnd,
}

impl Placement {
    fn to_side_align(self) -> (Side, Align) {
        match self {
            Placement::BottomStart => (Side::Bottom, Align::Start),
            Placement::BottomEnd => (Side::Bottom, Align::End),
            Placement::TopStart => (Side::Top, Align::Start),
            Placement::TopEnd => (Side::Top, Align::End),
        }
    }
}

/// Windows narrower than this (logical px) are "XS": a popover that asked for it opens as a
/// bottom sheet (narrow windows).
pub const SHEET_BELOW_WIDTH: f32 = 720.0;

type DismissFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// A trigger plus a floating panel. The caller owns `open` and flips it from the trigger's
/// click handler and from `on_dismiss` (Esc / click outside).
///
/// ```ignore
/// let this = cx.entity();
/// Popover::new("layout-pop", &theme)
///     .open(self.open)
///     .placement(Placement::BottomEnd)
///     .on_dismiss({
///         let this = this.clone();
///         move |_, cx| this.update(cx, |t, cx| { t.open = false; cx.notify(); })
///     })
///     .trigger(IconButton::new("layout-btn", &theme, Icon::Layout).on_click(/* toggle */))
///     .child("panel content")
/// ```
#[derive(IntoElement)]
pub struct Popover {
    id: SharedString,
    theme: Theme,
    trigger: Option<AnyElement>,
    open: bool,
    placement: Placement,
    width: Option<f32>,
    padding: f32,
    sheet_when_narrow: bool,
    esc_interceptor: bool,
    on_dismiss: Option<DismissFn>,
    children: Vec<AnyElement>,
}

impl Popover {
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            trigger: None,
            open: false,
            placement: Placement::default(),
            width: None,
            padding: 8.0,
            sheet_when_narrow: false,
            esc_interceptor: true,
            on_dismiss: None,
            children: Vec::new(),
        }
    }

    /// The element the panel grows out of (always rendered).
    pub fn trigger(mut self, trigger: impl IntoElement) -> Self {
        self.trigger = Some(trigger.into_any_element());
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// Fixed panel width in px (default: fit content).
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Inner padding in px (default 8).
    pub fn padding(mut self, padding: f32) -> Self {
        self.padding = padding;
        self
    }

    /// In a window narrower than [`SHEET_BELOW_WIDTH`] open as a bottom sheet (full width, docked
    /// to the bottom edge, `ease::SHEET` entrance) instead of next to the trigger.
    pub fn sheet_when_narrow(mut self, on: bool) -> Self {
        self.sheet_when_narrow = on;
        self
    }

    /// Whether an open popover also catches `Esc` wherever the focus is (default `true`). `false`
    /// keeps only the [`Cancel`] action of the panel, which needs focus inside it.
    pub fn esc_interceptor(mut self, on: bool) -> Self {
        self.esc_interceptor = on;
        self
    }

    /// Called on Esc or a mouse press outside both the panel and the trigger.
    pub fn on_dismiss(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(f));
        self
    }
}

impl ParentElement for Popover {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

/// Esc interceptor of an open popover. Dropped (and the subscription with it) as soon as a frame
/// is rendered without the popover being open.
struct EscWatch {
    dismiss: Rc<RefCell<Option<DismissFn>>>,
    _sub: Subscription,
}

impl EscWatch {
    fn new(cx: &mut Context<Self>) -> Self {
        let dismiss: Rc<RefCell<Option<DismissFn>>> = Rc::new(RefCell::new(None));
        let handler = dismiss.clone();
        let sub = cx.intercept_keystrokes(move |ev, window, cx| {
            if ev.keystroke.key == "escape" && ev.keystroke.modifiers == Modifiers::default() {
                let f = handler.borrow().clone();
                if let Some(f) = f {
                    f(window, cx);
                    // The terminal must not also receive this Esc.
                    cx.stop_propagation();
                }
            }
        });
        Self { dismiss, _sub: sub }
    }
}

/// Distance between the trigger and the panel.
const GAP: f32 = 6.0;
/// Viewport margin for positioner clamping.
const MARGIN: f32 = 8.0;
const OPEN_DURATION: Duration = Duration::from_millis(320);
const CLOSE_DURATION: Duration = Duration::from_millis(240);

struct PopoverState {
    morph: Morph,
    sheet: Tween<f32>,
    backdrop: Tween<f32>,
    opened_at: Option<Instant>,
    was_open: bool,
    prev_focus: Option<FocusHandle>,
    panel_focus: FocusHandle,
    trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    panel_size: Rc<Cell<Option<Size<Pixels>>>>,
    #[cfg(test)]
    last_panel_rect: Rc<Cell<Option<Bounds<Pixels>>>>,
    #[cfg(test)]
    last_resolved: Rc<Cell<Option<ResolvedPosition>>>,
}

impl PopoverState {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            morph: Morph::new().with_durations(OPEN_DURATION, CLOSE_DURATION),
            sheet: Tween::new(0.0),
            backdrop: Tween::new(0.0),
            opened_at: None,
            was_open: false,
            prev_focus: None,
            panel_focus: cx.focus_handle().tab_stop(false),
            trigger_bounds: Rc::new(Cell::new(None)),
            panel_size: Rc::new(Cell::new(None)),
            #[cfg(test)]
            last_panel_rect: Rc::new(Cell::new(None)),
            #[cfg(test)]
            last_resolved: Rc::new(Cell::new(None)),
        }
    }
}

struct MorphPanelPrepaint {
    panel_rect: Bounds<Pixels>,
    hit_bounds: Bounds<Pixels>,
    surface_alpha: f32,
    shadow_alpha: f32,
}

struct MorphPanelElement {
    inner: AnyElement,
    morph: Morph,
    open: bool,
    preferred_side: Side,
    align: Align,
    trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    panel_size: Rc<Cell<Option<Size<Pixels>>>>,
    bg: Rgba,
    border_color: Rgba,
    shadows: Vec<BoxShadow>,
    on_dismiss: Option<DismissFn>,
    #[cfg(test)]
    last_panel_rect: Rc<Cell<Option<Bounds<Pixels>>>>,
    #[cfg(test)]
    last_resolved: Rc<Cell<Option<ResolvedPosition>>>,
}

impl Element for MorphPanelElement {
    type RequestLayoutState = LayoutId;
    type PrepaintState = MorphPanelPrepaint;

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
            position: Position::Absolute,
            display: Display::Flex,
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
        let measured_size = window.layout_bounds(*inner_layout_id).size;
        let popup_size = if self.open {
            self.panel_size.set(Some(measured_size));
            measured_size
        } else {
            self.panel_size.get().unwrap_or(measured_size)
        };

        let trigger = self.trigger_bounds.get();
        let anchor = trigger.unwrap_or_else(|| Bounds::new(bounds.origin, size(px(0.0), px(0.0))));
        let viewport = Bounds {
            origin: Point::default(),
            size: window.viewport_size(),
        };
        let client_inset = window.client_inset().unwrap_or(px(0.0));
        let req = PositionRequest::new(anchor, popup_size, viewport)
            .preferred_side(self.preferred_side)
            .align(self.align)
            .offset(px(GAP))
            .margin(px(MARGIN))
            .flip(true)
            .clamp(true)
            .frame_insets(Edges::all(client_inset));
        let resolved = resolve_position(&req);
        let final_bounds = resolved.bounds(popup_size);

        let frame = self
            .morph
            .tick(window, trigger, final_bounds)
            .unwrap_or(MorphFrame {
                rect: final_bounds,
                progress: 1.0,
                content_opacity: 1.0,
            });

        let panel_rect = Bounds::new(
            point(frame.rect.origin.x.round(), frame.rect.origin.y.round()),
            size(
                frame.rect.size.width.round(),
                frame.rect.size.height.round(),
            ),
        );

        #[cfg(test)]
        {
            self.last_panel_rect.set(Some(panel_rect));
            self.last_resolved.set(Some(resolved));
        }

        let hit_bounds = panel_rect.union(&Bounds::new(panel_rect.origin, popup_size));
        if self.open {
            window.insert_hitbox(panel_rect, HitboxBehavior::BlockMouse);
        }

        let delta = panel_rect.origin - bounds.origin;
        let delta = point(delta.x.round(), delta.y.round());

        if self.open {
            window.with_element_offset(delta, |window| {
                self.inner.prepaint(window, cx);
            });
        } else {
            // While closing, prevent hitboxes inside the shrinking panel from catching clicks.
            window.with_content_mask(
                Some(ContentMask {
                    bounds: Bounds::default(),
                }),
                |window| {
                    window.with_element_offset(delta, |window| {
                        self.inner.prepaint(window, cx);
                    });
                },
            );
        }

        let surface_alpha = if trigger.is_some() {
            (frame.progress / 0.15).clamp(0.0, 1.0)
        } else {
            frame.progress.clamp(0.0, 1.0)
        };
        let shadow_alpha = frame.progress.clamp(0.0, 1.0);

        MorphPanelPrepaint {
            panel_rect,
            hit_bounds,
            surface_alpha,
            shadow_alpha,
        }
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
        let rect = prepaint.panel_rect;
        if rect.size.width > px(0.0) && rect.size.height > px(0.0) {
            let corner_radii = Corners::all(px(Radius::MD)).clamp_radii_for_quad_size(rect.size);
            if prepaint.shadow_alpha > 0.001 {
                let mut shadows = self.shadows.clone();
                if prepaint.shadow_alpha < 1.0 {
                    for s in &mut shadows {
                        s.color.a *= prepaint.shadow_alpha;
                    }
                }
                window.paint_shadows(rect, corner_radii, &shadows);
            }
            if prepaint.surface_alpha > 0.001 {
                let bg = Rgba {
                    a: self.bg.a * prepaint.surface_alpha,
                    ..self.bg
                };
                window.paint_quad(gpui::fill(rect, bg).corner_radii(corner_radii));
            }
            window.with_content_mask(Some(ContentMask { bounds: rect }), |window| {
                self.inner.paint(window, cx);
            });
            if prepaint.surface_alpha > 0.001 {
                let border = Rgba {
                    a: self.border_color.a * prepaint.surface_alpha,
                    ..self.border_color
                };
                window.paint_quad(gpui::quad(
                    rect,
                    corner_radii,
                    gpui::transparent_black(),
                    Edges::all(px(1.0)),
                    border,
                    BorderStyle::default(),
                ));
            }
        }

        if self.open
            && let Some(dismiss) = self.on_dismiss.clone()
        {
            let hit_bounds = prepaint.hit_bounds;
            let trigger = self.trigger_bounds.clone();
            window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && !hit_bounds.contains(&ev.position)
                    && !trigger.get().is_some_and(|tb| tb.contains(&ev.position))
                {
                    dismiss(window, cx);
                }
            });
        }
    }
}

impl IntoElement for MorphPanelElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

struct SheetPanelElement {
    inner: AnyElement,
    progress: f32,
    scrim_progress: f32,
    open: bool,
    trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    scrim: Rgba,
    bg: Rgba,
    border_color: Rgba,
    shadows: Vec<BoxShadow>,
    on_dismiss: Option<DismissFn>,
}

impl Element for SheetPanelElement {
    type RequestLayoutState = LayoutId;
    type PrepaintState = Bounds<Pixels>;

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
            position: Position::Absolute,
            display: Display::Flex,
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
        let vp = window.viewport_size();
        let sheet_size = window.layout_bounds(*inner_layout_id).size;
        let final_y = vp.height - sheet_size.height;
        let current_y = (final_y + sheet_size.height * (1.0 - self.progress)).round();
        let rect = Bounds::new(point(px(0.0), current_y), sheet_size);

        if self.open {
            window.insert_hitbox(
                Bounds::new(Point::default(), vp),
                HitboxBehavior::BlockMouse,
            );
        }

        let delta = rect.origin - bounds.origin;
        let delta = point(delta.x.round(), delta.y.round());

        if self.open {
            window.with_element_offset(delta, |window| {
                self.inner.prepaint(window, cx);
            });
        } else {
            window.with_content_mask(
                Some(ContentMask {
                    bounds: Bounds::default(),
                }),
                |window| {
                    window.with_element_offset(delta, |window| {
                        self.inner.prepaint(window, cx);
                    });
                },
            );
        }

        rect
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _inner_layout_id: &mut Self::RequestLayoutState,
        rect: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let vp = window.viewport_size();
        let scrim = Rgba {
            a: self.scrim.a * self.scrim_progress,
            ..self.scrim
        };
        window.paint_quad(gpui::fill(Bounds::new(Point::default(), vp), scrim));

        let rect = *rect;
        if rect.size.width > px(0.0) && rect.size.height > px(0.0) {
            let radii = Corners {
                top_left: px(Radius::MD),
                top_right: px(Radius::MD),
                bottom_left: px(0.0),
                bottom_right: px(0.0),
            }
            .clamp_radii_for_quad_size(rect.size);
            window.paint_shadows(rect, radii, &self.shadows);
            window.paint_quad(gpui::fill(rect, self.bg).corner_radii(radii));
            window.with_content_mask(Some(ContentMask { bounds: rect }), |window| {
                self.inner.paint(window, cx);
            });
            window.paint_quad(gpui::quad(
                rect,
                radii,
                gpui::transparent_black(),
                Edges {
                    top: px(1.0),
                    ..Edges::default()
                },
                self.border_color,
                BorderStyle::default(),
            ));
        }

        if self.open
            && let Some(dismiss) = self.on_dismiss.clone()
        {
            let trigger = self.trigger_bounds.clone();
            window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && !rect.contains(&ev.position)
                    && !trigger.get().is_some_and(|tb| tb.contains(&ev.position))
                {
                    dismiss(window, cx);
                }
            });
        }
    }
}

impl IntoElement for SheetPanelElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl RenderOnce for Popover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        crate::ensure_init(cx);

        if self.open && self.esc_interceptor {
            // Esc is a window-level shortcut: dispatch-tree key listeners only run on the focused
            // path, so an interceptor (alive only while the popover is open) is used instead.
            let watch = window.use_keyed_state(
                SharedString::from(format!("{}-esc", self.id)),
                cx,
                |_, cx| EscWatch::new(cx),
            );
            watch.update(cx, |w, _| *w.dismiss.borrow_mut() = self.on_dismiss.clone());
        }

        let at = now();
        let sheet =
            self.sheet_when_narrow && f32::from(window.viewport_size().width) < SHEET_BELOW_WIDTH;

        let state = window.use_keyed_state(
            SharedString::from(format!("{}-state", self.id)),
            cx,
            |_, cx| PopoverState::new(cx),
        );

        #[cfg(test)]
        tests::remember_state(&state);

        struct RenderState {
            morph: Morph,
            sheet_t: f32,
            backdrop_t: f32,
            sheet_visible: bool,
            opened_at: Option<Instant>,
            panel_focus: FocusHandle,
            trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
            panel_size: Rc<Cell<Option<Size<Pixels>>>>,
            #[cfg(test)]
            last_panel_rect: Rc<Cell<Option<Bounds<Pixels>>>>,
            #[cfg(test)]
            last_resolved: Rc<Cell<Option<ResolvedPosition>>>,
        }

        let focused_now = window.focused(cx);
        let focus_in_panel = state.read(cx).panel_focus.contains_focused(window, cx);

        let rs = state.update(cx, |st, _| {
            if self.open && !st.was_open {
                st.prev_focus = focused_now.filter(|h| h != &st.panel_focus && !focus_in_panel);
                st.opened_at = Some(at);
                st.morph.open_at(at);
                st.sheet.to_at(1.0, OPEN_DURATION, ease::SHEET, at);
                st.backdrop.to_at(1.0, OPEN_DURATION, ease::SIGNATURE, at);
                st.was_open = true;
            } else if !self.open && st.was_open {
                st.opened_at = None;
                st.morph.close_at(at);
                st.sheet.to_at(0.0, CLOSE_DURATION, ease::CLOSE, at);
                st.backdrop.to_at(0.0, CLOSE_DURATION, ease::SIGNATURE, at);
                st.was_open = false;
                if focus_in_panel {
                    if let Some(prev) = st.prev_focus.take() {
                        window.focus(&prev);
                    } else {
                        window.blur();
                    }
                } else {
                    st.prev_focus = None;
                }
            }
            let sheet_visible =
                self.open || st.sheet.is_running_at(at) || st.backdrop.is_running_at(at);
            let sheet_t = if sheet && sheet_visible {
                st.sheet.tick(window).clamp(0.0, 1.0)
            } else {
                st.sheet.value_at(at).clamp(0.0, 1.0)
            };
            let backdrop_t = if sheet && sheet_visible {
                st.backdrop.tick(window).clamp(0.0, 1.0)
            } else {
                st.backdrop.value_at(at).clamp(0.0, 1.0)
            };
            RenderState {
                morph: st.morph,
                sheet_t,
                backdrop_t,
                sheet_visible,
                opened_at: st.opened_at,
                panel_focus: st.panel_focus.clone(),
                trigger_bounds: st.trigger_bounds.clone(),
                panel_size: st.panel_size.clone(),
                #[cfg(test)]
                last_panel_rect: st.last_panel_rect.clone(),
                #[cfg(test)]
                last_resolved: st.last_resolved.clone(),
            }
        });

        let visible = if sheet {
            rs.sheet_visible
        } else {
            rs.morph.is_visible_at(at)
        };

        let panel = visible.then(|| {
            let content_opacity = if sheet {
                rs.sheet_t
            } else {
                rs.morph.content_opacity_at(at)
            };
            let on_cancel = self.open.then(|| self.on_dismiss.clone()).flatten();
            let panel_selector = format!("{}-panel", self.id);

            let child_count = self.children.len();
            let stagger_elapsed = rs.opened_at.map(|s| at.saturating_duration_since(s));
            let stagger_running = !reduced_motion()
                && self.open
                && stagger_elapsed.is_some_and(|el| el < Stagger::MENU.total(child_count));
            let staggered_children: Vec<AnyElement> = self
                .children
                .into_iter()
                .enumerate()
                .map(|(ix, child)| match stagger_elapsed {
                    Some(el) if self.open && !reduced_motion() => {
                        let pose = enter_pose(Enter::Pop, ix, Stagger::MENU, el);
                        let dy = if pose.is_rest() {
                            0.0
                        } else {
                            -4.0 * (1.0 - pose.opacity)
                        };
                        div()
                            .relative()
                            .top(px(dy))
                            .opacity(pose.opacity)
                            .child(child)
                            .into_any_element()
                    }
                    _ => child,
                })
                .collect();

            let body = div()
                .relative()
                .debug_selector(move || panel_selector)
                .track_focus(&rs.panel_focus)
                .tab_stop(false)
                .key_context(CONTEXT)
                .when_some(on_cancel, |d, dismiss| {
                    d.on_action(move |_: &Cancel, window, cx| dismiss(window, cx))
                })
                .when_some(self.width, |d, w| d.w(px(w)))
                .border_1()
                .border_color(gpui::transparent_black())
                .p(px(self.padding))
                .text_color(c.text)
                .font_family(ty.ui_family)
                .text_size(px(ty.ui_size_md))
                .opacity(content_opacity)
                .children(staggered_children)
                .when(stagger_running, |d| {
                    d.child(
                        canvas(|_, _, _| (), |_, (), window, _| request_frame(window))
                            .absolute()
                            .w(px(0.0))
                            .h(px(0.0)),
                    )
                });

            let shadows = elevation::shadow(&self.theme);

            if sheet {
                let vp = window.viewport_size();
                let sheet_inner = div()
                    .w(vp.width)
                    .max_h(vp.height * 0.85)
                    .flex()
                    .flex_row()
                    .justify_center()
                    .child(body)
                    .into_any_element();
                deferred(SheetPanelElement {
                    inner: sheet_inner,
                    progress: rs.sheet_t,
                    scrim_progress: rs.backdrop_t,
                    open: self.open,
                    trigger_bounds: rs.trigger_bounds.clone(),
                    scrim: c.scrim,
                    bg: c.surface_2,
                    border_color: c.outline_soft,
                    shadows,
                    on_dismiss: self.on_dismiss,
                })
                .with_priority(1)
                .into_any_element()
            } else {
                let (preferred_side, align) = self.placement.to_side_align();
                deferred(MorphPanelElement {
                    inner: body.into_any_element(),
                    morph: rs.morph,
                    open: self.open,
                    preferred_side,
                    align,
                    trigger_bounds: rs.trigger_bounds.clone(),
                    panel_size: rs.panel_size.clone(),
                    bg: c.surface_2,
                    border_color: c.outline_soft,
                    shadows,
                    on_dismiss: self.on_dismiss,
                    #[cfg(test)]
                    last_panel_rect: rs.last_panel_rect,
                    #[cfg(test)]
                    last_resolved: rs.last_resolved,
                })
                .with_priority(1)
                .into_any_element()
            }
        });

        let track_trigger = rs.trigger_bounds;
        let trigger = div()
            .flex_none()
            .relative()
            .child(self.trigger.unwrap_or_else(|| div().into_any_element()))
            .child(
                canvas(move |b, _, _| track_trigger.set(Some(b)), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            );

        // `self_start`: size to the trigger even inside a stretching column.
        let mut root = div().id(self.id).flex().flex_col().flex_none();
        root.style().align_self = Some(gpui::AlignSelf::FlexStart);
        root.child(trigger).children(panel)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext, div, px};
    use mk_theme::Theme;

    use super::*;
    use crate::motion::testing::{
        self, FrameProbe, advance, freeze_clock, reduced_motion_override,
    };
    use crate::{Button, Icon, IconButton};

    struct PopoverHost {
        open: bool,
        placement: Placement,
        trigger_at: Point<Pixels>,
        sheet_when_narrow: bool,
    }

    thread_local! {
        static LAST_STATE: RefCell<Option<gpui::Entity<PopoverState>>> = const { RefCell::new(None) };
    }

    /// Called by `Popover::render` so tests can reach the real (element-scoped) state.
    pub(super) fn remember_state(state: &gpui::Entity<PopoverState>) {
        LAST_STATE.with(|s| *s.borrow_mut() = Some(state.clone()));
    }

    fn popover_state() -> gpui::Entity<PopoverState> {
        LAST_STATE.with(|s| s.borrow().clone().expect("a popover was rendered"))
    }

    impl PopoverHost {
        fn new(placement: Placement, trigger_at: Point<Pixels>) -> Self {
            Self {
                open: false,
                placement,
                trigger_at,
                sheet_when_narrow: false,
            }
        }
    }

    impl Render for PopoverHost {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let this = cx.entity();
            let pop = Popover::new("test-pop", &t)
                .open(self.open)
                .placement(self.placement)
                .width(160.0)
                .sheet_when_narrow(self.sheet_when_narrow)
                .on_dismiss(move |_, cx| {
                    this.update(cx, |h, cx| {
                        h.open = false;
                        cx.notify();
                    });
                })
                .trigger(
                    IconButton::new("test-pop-trigger", &t, Icon::Layout).on_click({
                        let this = cx.entity();
                        move |_, _, cx| {
                            this.update(cx, |h, cx| {
                                h.open = !h.open;
                                cx.notify();
                            });
                        }
                    }),
                )
                .child(
                    Button::tonal("test-pop-btn", &t, "Item")
                        .on_click(|_, _, _| {})
                        .into_any_element(),
                );

            div().size_full().relative().child(
                div()
                    .absolute()
                    .left(self.trigger_at.x)
                    .top(self.trigger_at.y)
                    .child(pop),
            )
        }
    }

    #[gpui::test]
    fn opening_morphs_from_trigger_and_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| {
            PopoverHost::new(Placement::BottomStart, point(px(100.0), px(60.0)))
        });
        testing::assert_idle(vcx);

        let state = popover_state();

        view.update(vcx, |v, cx| {
            v.open = true;
            cx.notify();
        });
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert!(probe.requested() > 0, "opening should request frames");

        let trigger = state
            .read_with(vcx, |s, _| s.trigger_bounds.get())
            .expect("trigger measured");
        let start_rect = state
            .read_with(vcx, |s, _| s.last_panel_rect.get())
            .expect("panel rect at t=0");
        assert!(
            (f32::from(start_rect.size.width) - f32::from(trigger.size.width)).abs() <= 1.0,
            "starts at trigger width: {start_rect:?} vs {trigger:?}"
        );

        advance(Duration::from_millis(100));
        testing::render_frame(vcx);
        let mid_rect = state
            .read_with(vcx, |s, _| s.last_panel_rect.get())
            .unwrap();
        assert!(
            mid_rect.size.width > trigger.size.width && mid_rect.size.width < px(160.0),
            "mid-flight width grows toward 160: {mid_rect:?}"
        );

        testing::settle(vcx);
        testing::assert_idle(vcx);

        let settled_rect = state
            .read_with(vcx, |s, _| s.last_panel_rect.get())
            .unwrap();
        assert_eq!(settled_rect.size.width, px(160.0));
        assert!(settled_rect.origin.y >= trigger.bottom() + px(GAP) - px(1.0));
    }

    #[gpui::test]
    fn closing_morphs_back_and_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| {
            PopoverHost::new(Placement::BottomStart, point(px(100.0), px(60.0)))
        });
        let state = popover_state();

        view.update(vcx, |v, cx| {
            v.open = true;
            cx.notify();
        });
        testing::settle(vcx);
        testing::assert_idle(vcx);

        view.update(vcx, |v, cx| {
            v.open = false;
            cx.notify();
        });
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert!(probe.requested() > 0, "closing should request frames");

        advance(Duration::from_millis(120));
        testing::render_frame(vcx);
        assert!(
            state.read_with(vcx, |s, _| s.morph.is_visible()),
            "still visible mid-close"
        );
        let mid_rect = state
            .read_with(vcx, |s, _| s.last_panel_rect.get())
            .unwrap();
        assert!(mid_rect.size.width < px(160.0));

        testing::settle(vcx);
        assert!(!state.read_with(vcx, |s, _| s.morph.is_visible()));
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn flips_and_clamps_near_bottom_right_viewport_edge(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = crate::testing::open_window(cx, |window, _| {
            let vp = window.viewport_size();
            PopoverHost::new(
                Placement::BottomStart,
                point(vp.width - px(50.0), vp.height - px(40.0)),
            )
        });
        let state = popover_state();

        view.update(vcx, |v, cx| {
            v.open = true;
            cx.notify();
        });
        testing::render_frame(vcx);

        let resolved = state
            .read_with(vcx, |s, _| s.last_resolved.get())
            .expect("resolved position recorded");
        assert_eq!(resolved.side, Side::Top, "should flip from Bottom to Top");
        assert!(resolved.flipped);
        assert!(resolved.clamped, "should clamp x inside right margin");

        let vp = vcx.update(|window, _| window.viewport_size());
        let rect = state
            .read_with(vcx, |s, _| s.last_panel_rect.get())
            .unwrap();
        assert!(rect.right() <= vp.width - px(MARGIN));
        let trigger = state
            .read_with(vcx, |s, _| s.trigger_bounds.get())
            .expect("trigger measured");
        assert!(
            rect.bottom() <= trigger.top(),
            "flipped panel sits above the trigger: {rect:?} vs {trigger:?}"
        );
    }

    #[gpui::test]
    fn reduced_motion_opens_and_closes_instantaneously(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| {
            PopoverHost::new(Placement::BottomStart, point(px(100.0), px(60.0)))
        });
        let state = popover_state();
        testing::assert_idle(vcx);

        view.update(vcx, |v, cx| {
            v.open = true;
            cx.notify();
        });
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert_eq!(
            probe.requested(),
            0,
            "reduced motion must not request animation frames on open"
        );
        let rect = state
            .read_with(vcx, |s, _| s.last_panel_rect.get())
            .unwrap();
        assert_eq!(rect.size.width, px(160.0));
        testing::assert_idle(vcx);

        view.update(vcx, |v, cx| {
            v.open = false;
            cx.notify();
        });
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert_eq!(
            probe.requested(),
            0,
            "reduced motion must not request animation frames on close"
        );
        assert!(!state.read_with(vcx, |s, _| s.morph.is_visible()));
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn escape_closes_and_restores_focus_when_inside_panel(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let outside_focus: Rc<Cell<Option<FocusHandle>>> = Rc::new(Cell::new(None));
        let pop_open = Rc::new(Cell::new(false));
        let t = Theme::dark();

        struct FocusHost {
            t: Theme,
            open: Rc<Cell<bool>>,
            outside: FocusHandle,
        }
        impl Render for FocusHost {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let open_flag = self.open.clone();
                let open_now = open_flag.get();
                let this = cx.entity();
                div()
                    .size_full()
                    .child(
                        div()
                            .id("outside")
                            .track_focus(&self.outside)
                            .on_action(|_: &crate::FocusNext, window, _| window.focus_next())
                            .tab_stop(true)
                            .w(px(40.0))
                            .h(px(24.0)),
                    )
                    .child(
                        Popover::new("focus-pop", &self.t)
                            .open(open_now)
                            .on_dismiss(move |_, cx| {
                                open_flag.set(false);
                                this.update(cx, |_, cx| cx.notify());
                            })
                            .trigger(
                                IconButton::new("focus-pop-trig", &self.t, Icon::Layout)
                                    .on_click(|_, _, _| {}),
                            )
                            .child(
                                Button::tonal("focus-pop-inner", &self.t, "Inside")
                                    .on_click(|_, _, _| {})
                                    .into_any_element(),
                            ),
                    )
            }
        }

        let (view, vcx) = crate::testing::open_window(cx, {
            let outside_focus = outside_focus.clone();
            let pop_open = pop_open.clone();
            move |_, cx| {
                let h = cx.focus_handle();
                outside_focus.set(Some(h.clone()));
                FocusHost {
                    t,
                    open: pop_open,
                    outside: h,
                }
            }
        });

        let outside = outside_focus.take().unwrap();
        vcx.update(|window, _| window.focus(&outside));
        assert!(crate::testing::is_focused(vcx, &outside));

        // Open popover while `outside` has focus.
        pop_open.set(true);
        view.update(vcx, |_, cx| cx.notify());
        testing::render_frame(vcx);

        // Tab past trigger into the panel's inner button.
        crate::testing::press(vcx, "tab tab");
        assert!(
            !crate::testing::is_focused(vcx, &outside),
            "focus moved into the panel"
        );

        // Escape dismisses and restores focus to `outside`.
        crate::testing::press(vcx, "escape");
        assert!(!pop_open.get());
        assert!(
            crate::testing::is_focused(vcx, &outside),
            "Esc should restore focus to the element focused before opening"
        );
    }

    #[gpui::test]
    fn narrow_viewport_opens_as_sheet_and_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| {
            let mut host = PopoverHost::new(Placement::BottomStart, point(px(20.0), px(20.0)));
            host.sheet_when_narrow = true;
            host
        });
        vcx.update(|window, _| {
            window.resize(size(px(600.0), px(500.0)));
            window.refresh();
        });
        vcx.run_until_parked();
        testing::assert_idle(vcx);

        view.update(vcx, |v, cx| {
            v.open = true;
            cx.notify();
        });
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert!(probe.requested() > 0, "sheet opening should request frames");

        testing::settle(vcx);
        testing::assert_idle(vcx);

        let panel_bounds =
            crate::testing::bounds_of(vcx, "test-pop-panel").expect("sheet panel bounds");
        assert!(panel_bounds.bottom() <= px(500.0) + px(1.0));

        view.update(vcx, |v, cx| {
            v.open = false;
            cx.notify();
        });
        testing::settle(vcx);
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn popover_staggers_multiple_children_with_stagger_menu_and_settles_idle(
        cx: &mut TestAppContext,
    ) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let t = Theme::dark();

        struct MultiHost {
            t: Theme,
            open: bool,
        }
        impl Render for MultiHost {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let this = cx.entity();
                div().size_full().p(px(40.0)).child(
                    Popover::new("stagger-pop", &self.t)
                        .open(self.open)
                        .width(180.0)
                        .on_dismiss(move |_, cx| {
                            this.update(cx, |h, cx| {
                                h.open = false;
                                cx.notify();
                            });
                        })
                        .trigger(
                            Button::tonal("stagger-trig", &self.t, "Open").on_click(|_, _, _| {}),
                        )
                        .child("First item")
                        .child("Second item")
                        .child("Third item"),
                )
            }
        }

        let (view, vcx) = crate::testing::open_window(cx, |_, _| MultiHost { t, open: false });
        testing::assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.open = true;
            cx.notify();
        });
        testing::render_frame(vcx);
        // Morph finishes at 320 ms, while Stagger::MENU for 3 items lasts 100 + 2*40 + 350 = 530 ms.
        advance(Duration::from_millis(400));
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "staggered children continue until Stagger::MENU completes"
        );

        testing::settle(vcx);
        testing::assert_idle(vcx);
    }
}
