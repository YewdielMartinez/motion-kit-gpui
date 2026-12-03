//! `Toaster` & `Toast`: notification overlay stack powered by [`ToastManager`].
//!
//! Renders floating toast notifications in a deferred top-level layer (`with_priority(20)`) with
//! 250 ms `POP` scale/fade entrances, 250 ms `Exit::Left` horizontal exits, hover timer pausing,
//! horizontal drag-to-dismiss (`±80 px` threshold, 150 ms snap-back), and zero animation frames
//! requested while resting in [`ToastPhase::Present`] or when empty.
//!
//! # Parity notes vs web (`@yewdiel21/motion-kit` `toast`)
//!
//! - Uses [`ToastManager`] (`Starting` -> `Present` -> `Ending`) with an async one-shot deadline
//!   timer (`cx.spawn`) instead of a polling loop.
//! - Uses 4 desktop viewport placements ([`ToastPlacement`]) and a clean vertical stack (`8 px`
//!   gap) rather than the web's collapsed overlapping deck.
//! - Uses horizontal mouse drag (`±80 px`) to dismiss instead of touch vertical swipe / wheel.
//! - Adds [`ToastTone::Warning`] (`Icon::Attention`), optional [`Toast::description`], and
//!   [`Toast::card`] for static previews.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, Corner, DispatchPhase, ElementId, FontWeight, IntoElement,
    MouseButton, MouseExitEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point,
    Render, RenderOnce, Rgba, ScrollWheelEvent, SharedString, Size, Styled, TouchPhase, Window,
    anchored, canvas, deferred, div, point, prelude::*, px, relative,
};
use mk_icons::{Icon, icon};
use mk_theme::{Theme, tokens};

use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{
    self, EXIT_DURATION, Ease, Enter, Exit, Interaction, Pose, Tween, ease, elevation, enter_pose,
    exit_pose, state_layer,
};
use crate::toast_manager::{ToastConfig, ToastEntry, ToastManager, ToastPhase};

const TOAST_RADIUS: f32 = 20.0;
const TOAST_MIN_W: f32 = 280.0;
const TOAST_MAX_W: f32 = 420.0;
const TOAST_MIN_H: f32 = 48.0;
const TOAST_STACK_GAP: f32 = 8.0;
const TOAST_EDGE_MARGIN: f32 = 16.0;
const STACK_PEEK: f32 = 16.0;
const STACK_SCALE_STEP: f32 = 0.05;
const STACK_MIN_SCALE: f32 = 0.70;
const STACK_MAX_VISIBLE: usize = 3;
const EXPAND_DURATION: Duration = Duration::from_millis(550);
const EXPAND_STAGGER: Duration = Duration::from_millis(60);
const RELAYOUT_DURATION: Duration = Duration::from_millis(450);
const ENTER_SLIDE: f32 = 12.0;
const EXIT_SLIDE: f32 = 24.0;
const DRAG_DISMISS_THRESHOLD: f32 = 80.0;
const DRAG_SWIPE_THRESHOLD: f32 = 48.0;
const DRAG_RESISTANCE: f32 = 0.15;
const WHEEL_DISMISS_THRESHOLD: f32 = 80.0;
const WHEEL_END_MS: u64 = 140;
const DRAG_SNAP_BACK_MS: u64 = 150;

/// Semantic tone of a [`Toast`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ToastTone {
    #[default]
    Default,
    Success,
    Warning,
    Error,
    Info,
}

impl ToastTone {
    fn default_icon(self) -> Option<Icon> {
        match self {
            ToastTone::Default => None,
            ToastTone::Success => Some(Icon::Check),
            ToastTone::Warning => Some(Icon::Attention),
            ToastTone::Error => Some(Icon::Alert),
            ToastTone::Info => Some(Icon::Info),
        }
    }

    fn icon_color(self, theme: &Theme) -> Rgba {
        let c = theme.colors;
        match self {
            ToastTone::Default => c.accent,
            ToastTone::Success => c.success,
            ToastTone::Warning => c.warning,
            ToastTone::Error => c.error,
            ToastTone::Info => c.info,
        }
    }
}

/// Viewport corner/edge where [`Toaster`] anchors its notification stack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ToastPlacement {
    #[default]
    TopCenter,
    TopRight,
    BottomCenter,
    BottomRight,
}

impl ToastPlacement {
    fn is_top(self) -> bool {
        matches!(self, ToastPlacement::TopCenter | ToastPlacement::TopRight)
    }
}

/// Callback of a [`ToastAction`].
pub type ToastActionFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// Action button shown inside a [`Toast`].
#[derive(Clone)]
pub struct ToastAction {
    pub label: SharedString,
    pub on_click: ToastActionFn,
}

/// A notification payload pushed to [`Toaster`] or rendered statically with [`Toast::card`].
///
/// ```ignore
/// let toast = Toast::success("Archivo guardado")
///     .description("Se sincronizó con el workspace.")
///     .action("Deshacer", |_, _| {});
/// ```
#[derive(Clone)]
pub struct Toast {
    id: Option<SharedString>,
    message: SharedString,
    description: Option<SharedString>,
    tone: ToastTone,
    icon: Option<Icon>,
    action: Option<ToastAction>,
    dismissible: bool,
    duration: Option<Duration>,
    persistent: bool,
}

impl Toast {
    /// Creates a toast with [`ToastTone::Default`], `dismissible: true`, and the toaster's
    /// default auto-dismiss duration.
    pub fn new(message: impl Into<SharedString>) -> Self {
        Self {
            id: None,
            message: message.into(),
            description: None,
            tone: ToastTone::Default,
            icon: None,
            action: None,
            dismissible: true,
            duration: None,
            persistent: false,
        }
    }

    /// Creates a [`ToastTone::Success`] toast.
    pub fn success(message: impl Into<SharedString>) -> Self {
        Self::new(message).tone(ToastTone::Success)
    }

    /// Creates a [`ToastTone::Warning`] toast.
    pub fn warning(message: impl Into<SharedString>) -> Self {
        Self::new(message).tone(ToastTone::Warning)
    }

    /// Creates a [`ToastTone::Error`] toast.
    pub fn error(message: impl Into<SharedString>) -> Self {
        Self::new(message).tone(ToastTone::Error)
    }

    /// Creates a [`ToastTone::Info`] toast.
    pub fn info(message: impl Into<SharedString>) -> Self {
        Self::new(message).tone(ToastTone::Info)
    }

    /// Explicit identifier; pushing a toast with an existing id replaces it.
    pub fn id(mut self, id: impl Into<SharedString>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Secondary description text displayed under the main message.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Sets the semantic [`ToastTone`].
    pub fn tone(mut self, tone: ToastTone) -> Self {
        self.tone = tone;
        self
    }

    /// Overrides the leading icon (`Default` has none unless explicitly set).
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Adds an inline action button (also dismisses the toast when clicked inside [`Toaster`]).
    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some(ToastAction {
            label: label.into(),
            on_click: Rc::new(on_click),
        });
        self
    }

    /// Controls whether the circular close button is shown (default `true`).
    pub fn dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }

    /// Custom auto-dismiss duration (clears [`Toast::persistent`]).
    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = Some(duration);
        self.persistent = false;
        self
    }

    /// Keeps the toast open until explicitly dismissed by the user or caller.
    pub fn persistent(mut self) -> Self {
        self.persistent = true;
        self.duration = None;
        self
    }

    /// Static preview card for docs, galleries, and layout audits.
    pub fn card(theme: &Theme, toast: &Toast) -> AnyElement {
        let base_id = toast.id.clone().unwrap_or_else(|| {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            toast.tone.hash(&mut h);
            toast.message.as_ref().hash(&mut h);
            toast.description.as_ref().map(|d| d.as_ref()).hash(&mut h);
            SharedString::from(format!("card-{:x}", h.finish()))
        });
        ToastCard {
            id: base_id,
            theme: *theme,
            toast: toast.clone(),
            interactive: false,
            on_dismiss: None,
            on_action_after: None,
            on_press: None,
            on_wheel: None,
        }
        .into_any_element()
    }
}

type VoidFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;
type PressFn = Rc<dyn Fn(Point<Pixels>, &mut Window, &mut App) + 'static>;
type WheelFn = Rc<dyn Fn(&ScrollWheelEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
struct ToastCard {
    id: SharedString,
    theme: Theme,
    toast: Toast,
    interactive: bool,
    on_dismiss: Option<VoidFn>,
    on_action_after: Option<VoidFn>,
    on_press: Option<PressFn>,
    on_wheel: Option<WheelFn>,
}

impl RenderOnce for ToastCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let leading_icon = self.toast.icon.or_else(|| self.toast.tone.default_icon());
        let icon_color = self.toast.tone.icon_color(&self.theme);
        let ring_color = self.theme.focus_ring();

        let label_style = tokens::type_scale::LABEL_LARGE;
        let desc_style = tokens::type_scale::BODY_SMALL;

        let mut text_col = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .text_size(px(label_style.size))
                    .font_weight(label_style.font_weight())
                    .line_height(relative(label_style.relative_line_height()))
                    .text_color(c.text)
                    .child(self.toast.message.clone()),
            );

        if let Some(desc) = &self.toast.description {
            text_col = text_col.child(
                div()
                    .text_size(px(desc_style.size))
                    .font_weight(desc_style.font_weight())
                    .line_height(relative(desc_style.relative_line_height()))
                    .text_color(c.muted)
                    .child(desc.clone()),
            );
        }

        let action_btn = self.toast.action.as_ref().map(|action| {
            let action_id =
                ElementId::from(SharedString::from(format!("toast-{}-action", self.id)));
            let hover_bg = state_layer(ring_color, c.surface_3, Interaction::Hover);
            let press_bg = state_layer(ring_color, c.surface_3, Interaction::Press);
            let focus = self
                .interactive
                .then(|| focus::handle(window, cx, &action_id));
            let on_click = action.on_click.clone();
            let after = self.on_action_after.clone();
            let mut btn = div()
                .id(action_id.clone())
                .occlude()
                .flex_none()
                .h(px(32.0))
                .px(px(12.0))
                .rounded_full()
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .text_color(ring_color)
                .text_size(px(label_style.size))
                .font_weight(FontWeight::MEDIUM)
                .line_height(relative(label_style.relative_line_height()))
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(press_bg))
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .child(action.label.clone());

            if self.interactive {
                btn = btn.on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    on_click(window, cx);
                    if let Some(after) = &after {
                        after(window, cx);
                    }
                });
            }
            focus::wire(btn, focus, &action_id, 16.0, ring_color)
        });

        let dismiss_btn = self.toast.dismissible.then(|| {
            let dismiss_id =
                ElementId::from(SharedString::from(format!("toast-{}-dismiss", self.id)));
            let hover_bg = state_layer(c.text, c.surface_3, Interaction::Hover);
            let press_bg = state_layer(c.text, c.surface_3, Interaction::Press);
            let focus = (self.interactive && self.on_dismiss.is_some())
                .then(|| focus::handle(window, cx, &dismiss_id));
            let on_dismiss = self.on_dismiss.clone();
            let mut btn = div()
                .id(dismiss_id.clone())
                .occlude()
                .size(px(28.0))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(press_bg))
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .child(icon(Icon::Close, 14.0, c.muted));

            if let Some(cb) = on_dismiss {
                btn = btn.on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    cb(window, cx);
                });
            }
            focus::wire(btn, focus, &dismiss_id, 14.0, ring_color)
        });

        let pad_v = if self.toast.description.is_some() {
            10.0
        } else {
            8.0
        };
        let pad_r = if self.toast.dismissible || self.toast.action.is_some() {
            8.0
        } else {
            16.0
        };

        let card_id = ElementId::from(SharedString::from(format!("toast-{}", self.id)));
        let card_sel = card_id.to_string();
        // The card occludes what is behind it, which also hides it from its ancestors' hover and
        // mouse-down hit tests: so the drag starts here, on the card itself (buttons inside stop
        // the press before it gets here).
        let on_press = self.on_press.clone();
        let on_wheel = self.on_wheel.clone();
        let el = div()
            .id(card_id)
            .debug_selector(move || card_sel)
            .occlude()
            .when_some(on_press, |d, f| {
                d.on_mouse_down(MouseButton::Left, move |ev, window, cx| {
                    f(ev.position, window, cx);
                })
            })
            .when_some(on_wheel, |d, f| {
                d.on_scroll_wheel(move |ev, window, cx| {
                    f(ev, window, cx);
                })
            })
            .min_w(px(TOAST_MIN_W))
            .max_w(px(TOAST_MAX_W))
            .min_h(px(TOAST_MIN_H))
            .pl(px(16.0))
            .pr(px(pad_r))
            .py(px(pad_v))
            .rounded(px(TOAST_RADIUS))
            .bg(c.surface_3)
            .border_1()
            .border_color(c.outline_soft)
            .shadow(elevation::shadow(&self.theme))
            .text_color(c.text)
            .font_family(ty.ui_family)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .when_some(leading_icon, |d, ic| {
                d.child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(ic, 16.0, icon_color)),
                )
            })
            .child(text_col)
            .when_some(action_btn, |d, btn| d.child(btn))
            .when_some(dismiss_btn, |d, btn| d.child(btn));

        mark(
            el,
            BoxKind::Widget,
            format!("toast:{}", self.toast.message),
            false,
        )
    }
}

struct DragState {
    id: SharedString,
    start_x: f32,
    start_y: f32,
    offset_x: f32,
    offset_y: f32,
}

struct WheelState {
    id: SharedString,
    offset_y: f32,
    last_at: Instant,
}

#[derive(Clone, Copy)]
struct DeckCardAnim {
    y: Tween<f32>,
    scale: Tween<f32>,
    opacity: Tween<f32>,
}

/// Entity-backed notification stack powered by [`ToastManager`].
///
/// Mount `toaster.clone()` once near the root of a view; [`Toaster::render`] places visible toasts
/// in a deferred overlay layer (`with_priority(20)`).
///
/// ```ignore
/// let toaster = cx.new(|cx| Toaster::new(theme, cx).with_placement(ToastPlacement::TopRight));
/// toaster.update(cx, |t, cx| {
///     t.push(Toast::success("Cambios guardados"), cx);
/// });
/// ```
pub struct Toaster {
    theme: Theme,
    config: ToastConfig,
    placement: ToastPlacement,
    manager: ToastManager<SharedString, Toast>,
    paused: bool,
    expanded: bool,
    timer_gen: u64,
    scheduled_deadline: Option<std::time::Instant>,
    next_id: u64,
    drag: Option<DragState>,
    wheel: Option<WheelState>,
    snap_x: HashMap<SharedString, Tween<f32>>,
    snap_y: HashMap<SharedString, Tween<f32>>,
    measured_sizes: HashMap<SharedString, Size<Pixels>>,
    exit_origins: HashMap<SharedString, (f32, f32, f32, f32)>,
    deck_anims: HashMap<SharedString, DeckCardAnim>,
}

impl Toaster {
    /// Creates a new [`Toaster`] with [`ToastConfig::default`] and [`ToastPlacement::TopCenter`].
    pub fn new(theme: Theme, _cx: &mut Context<Self>) -> Self {
        let config = ToastConfig::default();
        Self {
            theme,
            config,
            placement: ToastPlacement::default(),
            manager: ToastManager::new(Self::effective_config(config)),
            paused: false,
            expanded: false,
            timer_gen: 0,
            scheduled_deadline: None,
            next_id: 0,
            drag: None,
            wheel: None,
            snap_x: HashMap::new(),
            snap_y: HashMap::new(),
            measured_sizes: HashMap::new(),
            exit_origins: HashMap::new(),
            deck_anims: HashMap::new(),
        }
    }

    /// Replaces the timing and capacity [`ToastConfig`].
    pub fn with_config(mut self, config: ToastConfig) -> Self {
        self.config = config;
        self.manager = ToastManager::new(Self::effective_config(config));
        self
    }

    /// Sets the initial [`ToastPlacement`].
    pub fn with_placement(mut self, placement: ToastPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// Current [`ToastPlacement`].
    pub fn placement(&self) -> ToastPlacement {
        self.placement
    }

    /// Updates [`ToastPlacement`] and re-renders.
    pub fn set_placement(&mut self, placement: ToastPlacement, cx: &mut Context<Self>) {
        if self.placement != placement {
            self.placement = placement;
            cx.notify();
        }
    }

    /// Updates the [`Theme`] for all active and future toasts.
    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        if self.theme != theme {
            self.theme = theme;
            cx.notify();
        }
    }

    fn effective_config(config: ToastConfig) -> ToastConfig {
        if motion::reduced_motion() {
            ToastConfig {
                enter_duration: Duration::ZERO,
                exit_duration: Duration::ZERO,
                ..config
            }
        } else {
            config
        }
    }

    /// Pushes a [`Toast`] onto the stack, returning its resolved id.
    ///
    /// If `toast.id(...)` was not called, an automatic id is generated. Pushing a toast with the
    /// same id as an existing entry replaces it.
    pub fn push(&mut self, toast: Toast, cx: &mut Context<Self>) -> SharedString {
        let now = motion::now();
        self.manager.advance(now, self.paused);
        if self.manager.is_empty() {
            // Re-sync effective durations when starting from empty so dynamic reduced-motion
            // changes take effect cleanly without perturbing existing timers.
            self.manager = ToastManager::new(Self::effective_config(self.config));
            self.paused = false;
        }

        let id = match toast.id.clone() {
            Some(id) => id,
            None => {
                self.next_id = self.next_id.wrapping_add(1);
                SharedString::from(format!("auto-{}", self.next_id))
            }
        };

        self.snap_x.remove(&id);
        self.snap_y.remove(&id);
        self.exit_origins.remove(&id);
        self.deck_anims.remove(&id);
        if let Some(d) = &self.drag
            && d.id == id
        {
            self.drag = None;
        }
        if let Some(w) = &self.wheel
            && w.id == id
        {
            self.wheel = None;
        }

        let persistent = toast.persistent;
        let duration = toast.duration;
        if persistent {
            self.manager.push_persistent(id.clone(), toast, now);
        } else {
            self.manager.push(id.clone(), toast, duration, now);
        }

        self.prune_ephemeral_state();
        self.sync_timer(cx);
        cx.notify();
        id
    }

    /// Starts dismissing the toast with `id`, returning `true` if an active toast was found.
    pub fn dismiss(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let now = motion::now();
        self.manager.advance(now, self.paused);
        let key = SharedString::from(id.to_string());
        let dismissed = self.manager.dismiss(&key, now);
        if dismissed {
            if motion::reduced_motion()
                && !self.manager.config().exit_duration.is_zero()
                && self.manager.len() == 1
            {
                self.manager.clear();
            }
            self.snap_x.remove(&key);
            self.snap_y.remove(&key);
            if let Some(d) = &self.drag
                && d.id == key
            {
                self.drag = None;
            }
            if let Some(w) = &self.wheel
                && w.id == key
            {
                self.wheel = None;
            }
            self.prune_ephemeral_state();
            if self.manager.is_empty() {
                self.paused = false;
                self.expanded = false;
            }
            self.sync_timer(cx);
            cx.notify();
        }
        dismissed
    }

    /// Dismisses every active toast.
    pub fn dismiss_all(&mut self, cx: &mut Context<Self>) {
        if self.manager.is_empty() {
            return;
        }
        let now = motion::now();
        self.manager.advance(now, self.paused);
        if motion::reduced_motion() {
            self.manager.clear();
        } else {
            self.manager.dismiss_all(now);
        }
        self.drag = None;
        self.wheel = None;
        self.snap_x.clear();
        self.snap_y.clear();
        self.prune_ephemeral_state();
        if self.manager.is_empty() {
            self.paused = false;
            self.expanded = false;
        }
        self.sync_timer(cx);
        cx.notify();
    }

    /// Total number of tracked toasts (including queued or exiting entries).
    pub fn len(&self) -> usize {
        self.manager.len()
    }

    /// Returns `true` when there are no tracked toasts.
    pub fn is_empty(&self) -> bool {
        self.manager.is_empty()
    }

    /// Ids of the currently visible toasts in manager order.
    pub fn visible_ids(&self) -> Vec<SharedString> {
        self.manager
            .visible()
            .into_iter()
            .map(|e| e.id.clone())
            .collect()
    }

    fn set_paused(&mut self, paused: bool, cx: &mut Context<Self>) {
        if self.paused == paused && self.expanded == paused {
            return;
        }
        let now = motion::now();
        self.manager.advance(now, self.paused);
        self.paused = paused;
        self.expanded = paused;
        self.sync_deck_layout(true, now);
        self.sync_timer(cx);
        cx.notify();
    }

    fn begin_drag(&mut self, id: &SharedString, pos: Point<Pixels>, cx: &mut Context<Self>) {
        self.snap_x.remove(id);
        self.snap_y.remove(id);
        self.wheel = None;
        self.drag = Some(DragState {
            id: id.clone(),
            start_x: f32::from(pos.x),
            start_y: f32::from(pos.y),
            offset_x: 0.0,
            offset_y: 0.0,
        });
        cx.notify();
    }

    fn update_drag(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.drag else {
            return;
        };
        let dx = f32::from(pos.x) - drag.start_x;
        let dy = f32::from(pos.y) - drag.start_y;
        let (next_x, next_y) = if dx.abs() >= dy.abs() {
            (dx, 0.0)
        } else {
            let y = if self.placement.is_top() {
                if dy < 0.0 { dy } else { dy * DRAG_RESISTANCE }
            } else if dy > 0.0 {
                dy
            } else {
                dy * DRAG_RESISTANCE
            };
            (0.0, y)
        };
        if (next_x - drag.offset_x).abs() > 0.1 || (next_y - drag.offset_y).abs() > 0.1 {
            drag.offset_x = next_x;
            drag.offset_y = next_y;
            cx.notify();
        }
    }

    fn end_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        let is_top = self.placement.is_top();
        let vertical_dismiss = (is_top && drag.offset_y <= -DRAG_SWIPE_THRESHOLD)
            || (!is_top && drag.offset_y >= DRAG_SWIPE_THRESHOLD);
        if drag.offset_x.abs() >= DRAG_DISMISS_THRESHOLD {
            let dir_x = if drag.offset_x >= 0.0 { 1.0 } else { -1.0 };
            self.exit_origins
                .insert(drag.id.clone(), (drag.offset_x, 0.0, dir_x, 0.0));
            if !self.dismiss(drag.id.as_ref(), cx) {
                self.exit_origins.remove(&drag.id);
                cx.notify();
            }
            return;
        }
        if vertical_dismiss {
            let dir_y = if is_top { -1.0 } else { 1.0 };
            self.exit_origins
                .insert(drag.id.clone(), (0.0, drag.offset_y, 0.0, dir_y));
            if !self.dismiss(drag.id.as_ref(), cx) {
                self.exit_origins.remove(&drag.id);
                cx.notify();
            }
            return;
        }
        if drag.offset_x.abs() > 0.5 && !motion::reduced_motion() {
            let mut tw = Tween::new(drag.offset_x);
            tw.to(0.0, Duration::from_millis(DRAG_SNAP_BACK_MS), ease::POP);
            self.snap_x.insert(drag.id.clone(), tw);
        }
        if drag.offset_y.abs() > 0.5 && !motion::reduced_motion() {
            let mut tw = Tween::new(drag.offset_y);
            tw.to(0.0, Duration::from_millis(DRAG_SNAP_BACK_MS), ease::POP);
            self.snap_y.insert(drag.id, tw);
        }
        cx.notify();
    }

    fn handle_wheel(&mut self, id: &SharedString, ev: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let now = motion::now();
        let dy = f32::from(ev.delta.pixel_delta(px(16.0)).y);
        let is_top = self.placement.is_top();
        let mut state = match self.wheel.take() {
            Some(w) if w.id == *id => w,
            _ => {
                self.snap_y.remove(id);
                WheelState {
                    id: id.clone(),
                    offset_y: 0.0,
                    last_at: now,
                }
            }
        };
        state.offset_y = if is_top {
            (state.offset_y + dy).min(0.0)
        } else {
            (state.offset_y + dy).max(0.0)
        };
        state.last_at = now;
        if matches!(ev.touch_phase, TouchPhase::Ended) {
            self.finish_wheel(state, cx);
        } else {
            self.wheel = Some(state);
            cx.notify();
        }
    }

    fn finish_wheel(&mut self, wheel: WheelState, cx: &mut Context<Self>) {
        let is_top = self.placement.is_top();
        if wheel.offset_y.abs() >= WHEEL_DISMISS_THRESHOLD {
            let dir_y = if is_top { -1.0 } else { 1.0 };
            self.exit_origins
                .insert(wheel.id.clone(), (0.0, wheel.offset_y, 0.0, dir_y));
            if !self.dismiss(wheel.id.as_ref(), cx) {
                self.exit_origins.remove(&wheel.id);
                cx.notify();
            }
            return;
        }
        if wheel.offset_y.abs() > 0.5 && !motion::reduced_motion() {
            let mut tw = Tween::new(wheel.offset_y);
            tw.to(0.0, Duration::from_millis(DRAG_SNAP_BACK_MS), ease::POP);
            self.snap_y.insert(wheel.id, tw);
        }
        cx.notify();
    }

    fn sync_deck_layout(&mut self, expand_changed: bool, now: Instant) {
        let visible = self.manager.visible();
        let live: Vec<&ToastEntry<SharedString, Toast>> = visible
            .iter()
            .copied()
            .filter(|e| e.phase != ToastPhase::Ending)
            .rev()
            .collect();
        let h0 = live
            .first()
            .and_then(|e| self.measured_sizes.get(&e.id))
            .map_or(TOAST_MIN_H, |s| f32::from(s.height));
        let mut expanded_y = 0.0_f32;
        for (ix, entry) in live.iter().enumerate() {
            let h = self
                .measured_sizes
                .get(&entry.id)
                .map_or(TOAST_MIN_H, |s| f32::from(s.height));
            let target_scale = if self.expanded {
                1.0
            } else {
                (1.0 - ix as f32 * STACK_SCALE_STEP).max(STACK_MIN_SCALE)
            };
            let target_y = if self.expanded {
                expanded_y
            } else if ix == 0 {
                0.0
            } else {
                ((h0 + ix as f32 * STACK_PEEK) - (h * target_scale).round())
                    .max(ix as f32 * STACK_PEEK)
            };
            expanded_y += h + TOAST_STACK_GAP;
            let target_opacity = if self.expanded || ix < STACK_MAX_VISIBLE {
                1.0
            } else {
                0.0
            };

            let (dur, curve, delay) = if expand_changed {
                (
                    EXPAND_DURATION,
                    Ease::Ratio(0.55),
                    EXPAND_STAGGER.saturating_mul(ix as u32),
                )
            } else {
                (RELAYOUT_DURATION, ease::SHEET, Duration::ZERO)
            };

            match self.deck_anims.get_mut(&entry.id) {
                Some(anim) => {
                    let start_y = if anim.y.is_running_at(now) {
                        now
                    } else {
                        now + delay
                    };
                    let start_s = if anim.scale.is_running_at(now) {
                        now
                    } else {
                        now + delay
                    };
                    let start_o = if anim.opacity.is_running_at(now) {
                        now
                    } else {
                        now + delay
                    };
                    anim.y.to_at(target_y, dur, curve, start_y);
                    anim.scale.to_at(target_scale, dur, curve, start_s);
                    anim.opacity
                        .to_at(target_opacity, RELAYOUT_DURATION, ease::FLOW, start_o);
                }
                None => {
                    self.deck_anims.insert(
                        entry.id.clone(),
                        DeckCardAnim {
                            y: Tween::new(target_y),
                            scale: Tween::new(target_scale),
                            opacity: Tween::new(target_opacity),
                        },
                    );
                }
            }
        }
    }

    fn prune_ephemeral_state(&mut self) {
        self.measured_sizes
            .retain(|id, _| self.manager.get(id).is_some());
        self.snap_x
            .retain(|id, tw| tw.is_running() && self.manager.get(id).is_some());
        self.snap_y
            .retain(|id, tw| tw.is_running() && self.manager.get(id).is_some());
        self.exit_origins
            .retain(|id, _| self.manager.get(id).is_some());
        self.deck_anims
            .retain(|id, _| self.manager.get(id).is_some());
    }

    fn sync_timer(&mut self, cx: &mut Context<Self>) {
        let now = motion::now();
        let deadline = self.manager.next_deadline(now, self.paused);
        if deadline == self.scheduled_deadline {
            return;
        }
        self.timer_gen = self.timer_gen.wrapping_add(1);
        self.scheduled_deadline = deadline;
        let Some(deadline) = deadline else {
            return;
        };
        let gen_id = self.timer_gen;
        let wait = deadline.saturating_duration_since(now);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |toaster, cx| {
                if toaster.timer_gen != gen_id {
                    return;
                }
                toaster.scheduled_deadline = None;
                let now = motion::now();
                let changed = toaster.manager.advance(now, toaster.paused);
                toaster.prune_ephemeral_state();
                if toaster.manager.is_empty() {
                    toaster.paused = false;
                }
                toaster.sync_timer(cx);
                if changed {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn render_entry(
        &self,
        entry: &ToastEntry<SharedString, Toast>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let now = motion::now();
        let config = self.manager.config();
        let reduced = motion::reduced_motion();
        let id = entry.id.clone();

        let is_top = self.placement.is_top();
        let (pose, animating) = match entry.phase {
            ToastPhase::Starting => {
                if reduced {
                    (Pose::REST, false)
                } else {
                    let p = entry.phase_progress(config, now);
                    let scaled = Enter::Pop.duration().mul_f32(p);
                    let mut pose = enter_pose(Enter::Pop, 0, Enter::Pop.timing(), scaled);
                    let e = ease::POP.solve(p);
                    let slide_dir = if is_top { -1.0 } else { 1.0 };
                    pose.y = slide_dir * ENTER_SLIDE * (1.0 - e);
                    (pose, p < 1.0)
                }
            }
            ToastPhase::Present => (Pose::REST, false),
            ToastPhase::Ending => {
                if reduced {
                    return None;
                }
                let p = entry.phase_progress(config, now);
                let scaled = EXIT_DURATION.mul_f32(p);
                let (start_x, start_y, dir_x, dir_y) = self
                    .exit_origins
                    .get(&id)
                    .copied()
                    .unwrap_or((0.0, 0.0, 0.0, if is_top { -1.0 } else { 1.0 }));
                let base = if dir_x.abs() > 0.0 {
                    exit_pose(Exit::Left, scaled)
                } else {
                    exit_pose(Exit::Up, scaled)
                };
                let travel_x = (-base.x) * dir_x;
                let travel_y = if dir_y.abs() > 0.0 {
                    let e = 1.0 - (1.0 - p.clamp(0.0, 1.0)).powi(3);
                    EXIT_SLIDE * e * dir_y
                } else {
                    0.0
                };
                (
                    Pose {
                        x: start_x + travel_x,
                        y: start_y + travel_y,
                        ..base
                    },
                    p < 1.0,
                )
            }
        };

        if animating {
            motion::request_frame(window);
        }

        let deck = self.deck_anims.get(&id).copied();
        let (deck_y, deck_scale, deck_opacity) = match deck {
            Some(anim) => (
                anim.y.tick(window),
                anim.scale.tick(window),
                anim.opacity.tick(window),
            ),
            None => (0.0, 1.0, 1.0),
        };

        let (drag_x, drag_y) = if let Some(d) = &self.drag
            && d.id == id
        {
            (d.offset_x, d.offset_y)
        } else if let Some(w) = &self.wheel
            && w.id == id
        {
            (0.0, w.offset_y)
        } else {
            let sx = self.snap_x.get(&id).map_or(0.0, |tw| tw.tick(window));
            let sy = self.snap_y.get(&id).map_or(0.0, |tw| tw.tick(window));
            (sx, sy)
        };

        let drag_opacity = if drag_x.abs() > 0.1 || drag_y.abs() > 0.1 {
            let fade_dist = (drag_x.abs() / 160.0).max(drag_y.abs() / 120.0);
            (1.0 - fade_dist).clamp(0.25, 1.0)
        } else {
            1.0
        };

        let this_dismiss = cx.entity();
        let id_dismiss = id.clone();
        let dismiss_cb: VoidFn = Rc::new(move |_, cx| {
            this_dismiss.update(cx, |t, cx| {
                t.dismiss(id_dismiss.as_ref(), cx);
            });
        });

        let card = ToastCard {
            id: id.clone(),
            theme: self.theme,
            toast: entry.payload.clone(),
            interactive: entry.phase != ToastPhase::Ending,
            on_dismiss: Some(dismiss_cb.clone()),
            on_action_after: Some(dismiss_cb),
            on_press: (entry.phase != ToastPhase::Ending).then(|| {
                let this_drag = cx.entity();
                let id_drag = id.clone();
                Rc::new(move |pos: Point<Pixels>, _: &mut Window, cx: &mut App| {
                    this_drag.update(cx, |t, cx| t.begin_drag(&id_drag, pos, cx));
                }) as PressFn
            }),
            on_wheel: (entry.phase != ToastPhase::Ending).then(|| {
                let this_wheel = cx.entity();
                let id_wheel = id.clone();
                Rc::new(move |ev: &ScrollWheelEvent, _: &mut Window, cx: &mut App| {
                    this_wheel.update(cx, |t, cx| t.handle_wheel(&id_wheel, ev, cx));
                }) as WheelFn
            }),
        };

        let measured = self.measured_sizes.get(&id).copied();
        let this_measure = cx.entity();
        let id_measure = id.clone();
        let should_measure = entry.phase != ToastPhase::Ending
            && !(entry.phase == ToastPhase::Starting
                && !reduced
                && (pose.scale - 1.0).abs() > f32::EPSILON
                && measured.is_some());

        let mut card_wrap = div().relative().child(card);
        if should_measure {
            card_wrap = card_wrap.child(
                canvas(
                    move |bounds, _, cx| {
                        this_measure.update(cx, |t, _| {
                            if t.measured_sizes.get(&id_measure).copied() != Some(bounds.size) {
                                t.measured_sizes.insert(id_measure.clone(), bounds.size);
                            }
                        });
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );
        }

        let total_scale = (pose.scale * deck_scale).clamp(0.1, 1.25);
        let c = self.theme.colors;
        let frame_sel = format!("toast-frame-{id}");
        let body: AnyElement = if (total_scale - 1.0).abs() > f32::EPSILON
            && let Some(sz) = measured
        {
            if entry.phase == ToastPhase::Starting && !reduced {
                let dx = sz.width * ((1.0 - total_scale) / 2.0);
                let dy = sz.height * ((1.0 - total_scale) / 2.0);
                div()
                    .debug_selector(move || frame_sel)
                    .relative()
                    .flex_none()
                    .w(sz.width)
                    .h(sz.height)
                    .child(
                        div()
                            .absolute()
                            .left(dx)
                            .right(dx)
                            .top(dy)
                            .bottom(dy)
                            .rounded(px(TOAST_RADIUS))
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(div().w(sz.width).h(sz.height).flex_none().child(card_wrap)),
                    )
                    .into_any_element()
            } else {
                let sw = (sz.width * total_scale).round();
                let sh = (sz.height * total_scale).round();
                div()
                    .debug_selector(move || frame_sel)
                    .relative()
                    .flex_none()
                    .w(sw)
                    .h(sh)
                    .rounded(px(TOAST_RADIUS))
                    .bg(c.surface_3)
                    .border_1()
                    .border_color(c.outline_soft)
                    .shadow(elevation::shadow(&self.theme))
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().w(sz.width).h(sz.height).flex_none().child(card_wrap))
                    .into_any_element()
            }
        } else {
            card_wrap
                .debug_selector(move || frame_sel)
                .into_any_element()
        };

        let slot_opacity = (pose.opacity * drag_opacity * deck_opacity).clamp(0.0, 1.0);
        let right_aligned = matches!(
            self.placement,
            ToastPlacement::TopRight | ToastPlacement::BottomRight
        );
        let mut slot = div()
            .id(ElementId::from(SharedString::from(format!(
                "toast-slot-{id}"
            ))))
            .absolute()
            .opacity(slot_opacity);
        if is_top {
            slot = slot.top(px((deck_y + pose.y + drag_y).round()));
        } else {
            slot = slot.bottom(px((deck_y - (pose.y + drag_y)).round()));
        }
        if right_aligned {
            slot = slot.right(px(-(pose.x + drag_x).round()));
        } else {
            slot = slot
                .left(px((pose.x + drag_x).round()))
                .w_full()
                .flex()
                .flex_row()
                .justify_center();
        }
        Some(slot.child(body).into_any_element())
    }
}

impl Render for Toaster {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = motion::now();
        if let Some(wheel) = &self.wheel
            && now.saturating_duration_since(wheel.last_at) >= Duration::from_millis(WHEEL_END_MS)
            && let Some(w) = self.wheel.take()
        {
            self.finish_wheel(w, cx);
        }
        if self.wheel.is_some() {
            motion::request_frame(window);
        }
        let changed = self.manager.advance(now, self.paused);
        self.prune_ephemeral_state();
        if self.manager.is_empty() {
            self.paused = false;
            self.expanded = false;
        }
        if changed {
            self.sync_timer(cx);
        }
        self.sync_deck_layout(false, now);

        let visible = self.manager.visible();
        if visible.is_empty() {
            return div().into_any_element();
        }

        // Paint oldest first so the newest toast (`stack_ix == 0`) sits visually on top.
        let mut items: Vec<AnyElement> = Vec::with_capacity(visible.len());
        for entry in &visible {
            if let Some(el) = self.render_entry(entry, window, cx) {
                items.push(el);
            }
        }

        if items.is_empty() {
            return div().into_any_element();
        }

        let live_entries: Vec<&ToastEntry<SharedString, Toast>> = visible
            .iter()
            .copied()
            .filter(|e| e.phase != ToastPhase::Ending)
            .rev()
            .collect();
        let deck_w = visible
            .iter()
            .filter_map(|e| self.measured_sizes.get(&e.id))
            .map(|s| f32::from(s.width))
            .fold(TOAST_MIN_W, f32::max)
            .clamp(TOAST_MIN_W, TOAST_MAX_W);
        let deck_h = if live_entries.is_empty() {
            TOAST_MIN_H
        } else if self.expanded {
            live_entries
                .iter()
                .map(|e| {
                    self.measured_sizes
                        .get(&e.id)
                        .map_or(TOAST_MIN_H, |s| f32::from(s.height))
                })
                .sum::<f32>()
                + (live_entries.len().saturating_sub(1) as f32) * TOAST_STACK_GAP
        } else {
            let h0 = self
                .measured_sizes
                .get(&live_entries[0].id)
                .map_or(TOAST_MIN_H, |s| f32::from(s.height));
            let shown = live_entries.len().min(STACK_MAX_VISIBLE);
            h0 + (shown.saturating_sub(1) as f32) * STACK_PEEK
        };

        let drag_listener = self.drag.is_some().then(|| {
            let entity = cx.entity();
            canvas(
                |_, _, _| {},
                move |_, (), window, _| {
                    let e_move = entity.clone();
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            e_move.update(cx, |t, cx| {
                                t.update_drag(ev.position, cx);
                            });
                        }
                    });
                    let e_up = entity;
                    window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture && ev.button == MouseButton::Left {
                            e_up.update(cx, |t, cx| t.end_drag(cx));
                        }
                    });
                },
            )
            .absolute()
            .size_0()
        });

        // Hover (pausing the timers) is the pointer over the stack's bounds, decided in the capture
        // phase: every card occludes its ancestors' hitboxes, so `on_hover` on the stack would
        // not hold while the pointer is over a toast.
        let hover_entity = cx.entity();
        let hover_probe = canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let moved = hover_entity.clone();
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let inside = bounds.contains(&ev.position);
                        moved.update(cx, |t, cx| t.set_paused(inside, cx));
                    }
                });
                let exited = hover_entity;
                window.on_mouse_event(move |_: &MouseExitEvent, _, _, cx| {
                    exited.update(cx, |t, cx| t.set_paused(false, cx));
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let vp = window.viewport_size();
        let stack = div()
            .id("mk-toaster-stack")
            .relative()
            .w(px(deck_w))
            .h(px(deck_h))
            .child(hover_probe)
            .children(drag_listener)
            .children(items);

        let anchored_layer = match self.placement {
            ToastPlacement::TopCenter => anchored()
                .position(point(px(0.0), px(TOAST_EDGE_MARGIN)))
                .anchor(Corner::TopLeft)
                .child(
                    div()
                        .w(vp.width)
                        .px(px(TOAST_EDGE_MARGIN))
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(stack),
                ),
            ToastPlacement::TopRight => anchored()
                .position(point(
                    (vp.width - px(TOAST_EDGE_MARGIN)).max(px(0.0)),
                    px(TOAST_EDGE_MARGIN),
                ))
                .anchor(Corner::TopRight)
                .child(stack),
            ToastPlacement::BottomCenter => anchored()
                .position(point(
                    px(0.0),
                    (vp.height - px(TOAST_EDGE_MARGIN)).max(px(0.0)),
                ))
                .anchor(Corner::BottomLeft)
                .child(
                    div()
                        .w(vp.width)
                        .px(px(TOAST_EDGE_MARGIN))
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(stack),
                ),
            ToastPlacement::BottomRight => anchored()
                .position(point(
                    (vp.width - px(TOAST_EDGE_MARGIN)).max(px(0.0)),
                    (vp.height - px(TOAST_EDGE_MARGIN)).max(px(0.0)),
                ))
                .anchor(Corner::BottomRight)
                .child(stack),
        };

        deferred(anchored_layer)
            .with_priority(20)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Entity, Modifiers, ScrollDelta, TestAppContext};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{bounds_of, click_id, open_window};

    struct ToastHost {
        toaster: Entity<Toaster>,
    }

    impl Render for ToastHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.toaster.clone())
        }
    }

    fn open_toaster(
        cx: &mut TestAppContext,
        config: ToastConfig,
    ) -> (Entity<Toaster>, &mut gpui::VisualTestContext) {
        let toaster_holder: Rc<std::cell::RefCell<Option<Entity<Toaster>>>> =
            Rc::new(std::cell::RefCell::new(None));
        let holder = toaster_holder.clone();
        let (_host, vcx) = open_window(cx, move |_, cx| {
            let t = cx.new(|cx| Toaster::new(Theme::dark(), cx).with_config(config));
            *holder.borrow_mut() = Some(t.clone());
            ToastHost { toaster: t }
        });
        let toaster = toaster_holder.borrow().clone().unwrap();
        (toaster, vcx)
    }

    #[gpui::test]
    fn push_enters_and_settles_into_present_with_zero_idle_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (toaster, vcx) = open_toaster(cx, ToastConfig::default());
        assert_idle(vcx);

        let id = toaster.update(vcx, |t, cx| t.push(Toast::success("Saved").id("save"), cx));
        assert_eq!(id, "save");

        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "Starting phase should animate");

        // Settle through the 250 ms Starting phase into Present (4000 ms duration).
        settle(vcx);
        let visible = toaster.read_with(vcx, |t, _| t.visible_ids());
        assert_eq!(visible, vec![SharedString::from("save")]);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn dismiss_and_dismiss_all_animate_exit_and_settle_empty(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (toaster, vcx) = open_toaster(cx, ToastConfig::default());

        toaster.update(vcx, |t, cx| {
            t.push(Toast::info("One").id("t1").persistent(), cx);
            t.push(Toast::warning("Two").id("t2").persistent(), cx);
        });
        settle(vcx);
        assert_idle(vcx);
        assert_eq!(toaster.read_with(vcx, |t, _| t.len()), 2);

        let dismissed = toaster.update(vcx, |t, cx| t.dismiss("t1", cx));
        assert!(dismissed);

        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "Ending phase should animate");

        settle(vcx);
        assert_eq!(
            toaster.read_with(vcx, |t, _| t.visible_ids()),
            vec![SharedString::from("t2")]
        );
        assert_idle(vcx);

        toaster.update(vcx, |t, cx| t.dismiss_all(cx));
        settle(vcx);
        assert!(toaster.read_with(vcx, |t, _| t.is_empty()));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_settles_immediately_with_zero_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (toaster, vcx) = open_toaster(cx, ToastConfig::default());

        let probe = FrameProbe::start();
        toaster.update(vcx, |t, cx| {
            t.push(Toast::error("Failed").id("err").persistent(), cx);
        });
        render_frame(vcx);
        probe.assert_none("reduced_motion push");
        assert_eq!(toaster.read_with(vcx, |t, _| t.len()), 1);
        assert_idle(vcx);

        let probe = FrameProbe::start();
        toaster.update(vcx, |t, cx| t.dismiss("err", cx));
        render_frame(vcx);
        probe.assert_none("reduced_motion dismiss");
        assert!(toaster.read_with(vcx, |t, _| t.is_empty()));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn action_and_dismiss_buttons_work_and_drag_dismisses(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (toaster, vcx) = open_toaster(cx, ToastConfig::default());

        let hits = Rc::new(Cell::new(0));
        let hits_cb = hits.clone();
        toaster.update(vcx, |t, cx| {
            t.push(
                Toast::success("Archived")
                    .id("act")
                    .persistent()
                    .action("Undo", move |_, _| hits_cb.set(hits_cb.get() + 1)),
                cx,
            );
        });
        render_frame(vcx);

        click_id(vcx, "toast-act-action");
        assert_eq!(hits.get(), 1);
        assert!(toaster.read_with(vcx, |t, _| t.is_empty()));

        toaster.update(vcx, |t, cx| {
            t.push(Toast::new("Swipe me").id("drag").persistent(), cx);
        });
        render_frame(vcx);
        let b = bounds_of(vcx, "toast-drag").expect("toast bounds");
        let start = b.center();
        vcx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        vcx.run_until_parked();
        vcx.simulate_mouse_move(
            point(start.x + px(95.0), start.y),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.run_until_parked();
        vcx.simulate_mouse_up(
            point(start.x + px(95.0), start.y),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.run_until_parked();
        assert!(toaster.read_with(vcx, |t, _| t.is_empty()));
    }

    #[gpui::test]
    fn small_drag_snaps_back_and_dismiss_button_closes(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (toaster, vcx) = open_toaster(cx, ToastConfig::default());

        toaster.update(vcx, |t, cx| {
            t.push(Toast::info("Keep me").id("keep").persistent(), cx);
        });
        settle(vcx);
        assert_idle(vcx);

        let b = bounds_of(vcx, "toast-keep").expect("toast bounds");
        let start = b.center();
        vcx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        vcx.run_until_parked();
        vcx.simulate_mouse_move(
            point(start.x + px(30.0), start.y),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.run_until_parked();
        vcx.simulate_mouse_up(
            point(start.x + px(30.0), start.y),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.run_until_parked();

        // Short drag (< 80 px) must NOT dismiss; it tweens back over 150 ms and settles idle.
        assert_eq!(toaster.read_with(vcx, |t, _| t.len()), 1);
        settle(vcx);
        assert_eq!(toaster.read_with(vcx, |t, _| t.len()), 1);
        assert_idle(vcx);

        // Clicking the circular close button dismisses and settles empty.
        click_id(vcx, "toast-keep-dismiss");
        settle(vcx);
        assert!(toaster.read_with(vcx, |t, _| t.is_empty()));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn hovering_the_stack_pauses_the_timers_and_leaving_resumes_them(cx: &mut TestAppContext) {
        use crate::motion::testing::advance;

        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (toaster, vcx) = open_toaster(cx, ToastConfig::default());
        toaster.update(vcx, |t, cx| {
            t.push(
                Toast::info("Timed")
                    .id("timed")
                    .duration(Duration::from_millis(1000)),
                cx,
            );
        });
        render_frame(vcx);
        let b = bounds_of(vcx, "toast-timed").expect("toast bounds");

        // The pointer rests on the toast: five seconds later it is still there.
        vcx.simulate_mouse_move(b.center(), None, Modifiers::none());
        render_frame(vcx);
        advance(Duration::from_millis(5000));
        vcx.executor().advance_clock(Duration::from_millis(5000));
        vcx.run_until_parked();
        render_frame(vcx);
        assert_eq!(
            toaster.read_with(vcx, |t, _| t.len()),
            1,
            "hover pauses the timer"
        );

        // Leaving resumes it with the time that was left, so it goes away after that.
        vcx.simulate_mouse_move(point(px(2.0), px(2.0)), None, Modifiers::none());
        render_frame(vcx);
        advance(Duration::from_millis(1500));
        vcx.executor().advance_clock(Duration::from_millis(1500));
        vcx.run_until_parked();
        render_frame(vcx);
        assert!(toaster.read_with(vcx, |t, _| t.is_empty()), "timer resumed");
    }

    #[gpui::test]
    fn the_stack_keeps_the_newest_toasts_and_dismiss_all_empties_it(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (toaster, vcx) = open_toaster(cx, ToastConfig::default());
        toaster.update(vcx, |t, cx| {
            for i in 0..6 {
                t.push(
                    Toast::info(format!("n{i}"))
                        .id(format!("n{i}"))
                        .persistent(),
                    cx,
                );
            }
        });
        render_frame(vcx);
        let visible = toaster.read_with(vcx, |t, _| t.visible_ids());
        assert!(visible.len() <= ToastConfig::default().max_visible);
        assert!(
            visible.iter().any(|id| id.as_ref() == "n5"),
            "the newest toast is visible: {visible:?}"
        );
        toaster.update(vcx, |t, cx| t.dismiss_all(cx));
        render_frame(vcx);
        assert!(toaster.read_with(vcx, |t, _| t.is_empty()));
    }

    struct StaticCardsHost;

    impl Render for StaticCardsHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let root = div()
                .w(px(520.0))
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(Toast::card(&t, &Toast::new("Plain notification")))
                .child(Toast::card(
                    &t,
                    &Toast::success("Build succeeded")
                        .description("All 42 workspace tests passed cleanly.")
                        .action("View", |_, _| {}),
                ))
                .child(Toast::card(
                    &t,
                    &Toast::warning("Disk space running low on workspace volume"),
                ))
                .child(Toast::card(
                    &t,
                    &Toast::error(
                        "Connection to remote runner timed out while uploading build artifacts",
                    )
                    .description("Check your network configuration or retry the deployment step.")
                    .action("Retry", |_, _| {}),
                ))
                .child(Toast::card(
                    &t,
                    &Toast::info("Update ready to install").dismissible(false),
                ));
            mark(root, BoxKind::Region, "root", false)
        }
    }

    #[gpui::test]
    fn static_toast_cards_pass_layout_audit(cx: &mut TestAppContext) {
        let (_h, vcx) = open_window(cx, |_, _| StaticCardsHost);
        let frame = measure(vcx, 600.0, 560.0);
        let mut bad = Vec::new();
        let at = |what: &str| what.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[gpui::test]
    fn compact_deck_peeks_and_expands_on_hover_then_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (toaster, vcx) = open_toaster(cx, ToastConfig::default());

        toaster.update(vcx, |t, cx| {
            t.push(Toast::info("Older").id("old").persistent(), cx);
            t.push(Toast::success("Newest").id("new").persistent(), cx);
        });
        settle(vcx);
        assert_idle(vcx);

        let b_new = bounds_of(vcx, "toast-frame-new").expect("newest bounds");
        let b_old = bounds_of(vcx, "toast-frame-old").expect("older bounds");
        // Compact deck: older peeks 16 px below newest and scales -5 %.
        assert!(
            (f32::from(b_old.bottom()) - (f32::from(b_new.bottom()) + STACK_PEEK)).abs() <= 2.0,
            "older peeks 16 px: new={b_new:?} old={b_old:?}"
        );
        assert!(
            b_old.size.width < b_new.size.width,
            "older scales -5 %: new={b_new:?} old={b_old:?}"
        );

        // Hover expands the deck smoothly and settles to 0 frames.
        vcx.simulate_mouse_move(b_new.center(), None, Modifiers::none());
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "hover expand should animate");
        settle(vcx);
        assert_idle(vcx);

        let b_old_exp = bounds_of(vcx, "toast-old").expect("expanded older bounds");
        assert!(
            b_old_exp.top() >= b_new.bottom() + px(TOAST_STACK_GAP) - px(1.0),
            "expanded older sits below newest with gap: new={b_new:?} old={b_old_exp:?}"
        );

        // Leave restores compact deck and settles idle.
        vcx.simulate_mouse_move(point(px(2.0), px(2.0)), None, Modifiers::none());
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn wheel_dismisses_toast_and_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (toaster, vcx) = open_toaster(cx, ToastConfig::default());

        toaster.update(vcx, |t, cx| {
            t.push(Toast::info("Wheel me").id("wheel").persistent(), cx);
        });
        settle(vcx);
        assert_idle(vcx);

        let b = bounds_of(vcx, "toast-wheel").expect("toast bounds");
        vcx.simulate_event(ScrollWheelEvent {
            position: b.center(),
            delta: ScrollDelta::Pixels(point(px(0.0), px(-90.0))),
            modifiers: Modifiers::none(),
            touch_phase: TouchPhase::Ended,
        });
        vcx.run_until_parked();
        settle(vcx);
        assert!(toaster.read_with(vcx, |t, _| t.is_empty()));
        assert_idle(vcx);
    }
}
