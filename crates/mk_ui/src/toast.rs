//! `Toaster` & `Toast`: the web kit's toast deck (`components/toast`).
//!
//! Mount one [`Toaster`] entity near the root of a window and [`push`](Toaster::push) toasts into
//! it; it renders them in a deferred layer above dialogs (`with_priority(20)`, dialogs and
//! drawers use 10).
//!
//! # Behaviour (web parity, `components/toast/{engine,store}.ts`, `toast.css`)
//!
//! - **Where**: top centre, 16 px from the top ([`ToastPlacement::TopCenter`], the default). The
//!   other placements are desktop extras; at the bottom the deck mirrors (it grows upward and is
//!   swiped down).
//! - **Deck**: the newest toast on top; older ones peek 16 px below it, 5 % smaller each
//!   (`transform-origin: 50% 0`), three drawn; at most 5 live (a sixth closes the oldest).
//! - **Open deck**: hovering a toast spreads the deck (spring ratio .55, 0.55 s, 60 ms between
//!   cards) and pauses every timer; leaving folds it back 150 ms later and the timers resume with
//!   what was left. Relayouts (a toast arrives or leaves) take 0.6 s `easeOutCubic`.
//! - **Enter**: with an [`origin`](Toast::origin) (the rect of the control that launched it) the
//!   toast grows out of that control: the shell travels on a 144 / 14 spring kicked at 2400 px/s
//!   towards the middle of the window, its size follows `cubic(.8, .3, .5, .8)` in 0.32 s, its
//!   radius goes to 20 px in 0.7 s, the opener's colour hands over to the toast's in 0.4 s after
//!   0.15 s and the shadow in 0.6 s after 0.05 s. Without an origin it drops 12 px in 0.5 s
//!   (spring ratio .58).
//! - **Letters**: the message's letters rise one by one (40 % of the line, 0.4 s `easeOutCubic`,
//!   20 ms apart, after 0.225 s); messages longer than 64 characters just appear.
//! - **Exit**: 24 px up in 0.3 s (`easeInCubic`). Dismissed by its close button, its action
//!   (which runs and then closes), its timer (4 s by default, `Duration::ZERO` keeps it), a swipe
//!   up of 48 px, or the wheel (80 px). A shorter swipe or wheel springs back in 0.25 s.
//! - **Tones**: `Success` (default, accent check), `Error`, `Info` (muted), `Neutral` (no icon),
//!   plus the desktop `Warning`. [`Toast::show_icon`] hides the tone's icon.
//!
//! GPUI has no blur: where the web fades out of a blur (enter 6 px, content 8 px, letters 4 px,
//! exit 4 px) the opacity follows `e²` instead of `e`. It cannot scale text either: the content's
//! `scale 2 → 1` while morphing is carried by its opacity, and older cards of the deck shrink as a
//! box (their content is hidden under the newer card anyway). The web hides the opener while its
//! toast leaves it; a GPUI component cannot reach into the opener, so it stays.
//!
//! Under reduced motion toasts appear and leave without animating; the deck snaps.
//!
//! ```ignore
//! let toaster = cx.new(|cx| Toaster::new(theme, cx));
//! toaster.update(cx, |t, cx| {
//!     t.push(Toast::new("Enlace copiado").origin(button_bounds), cx);
//! });
//! ```

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Context, Corner, DispatchPhase, ElementId, FontWeight, IntoElement,
    MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Render, RenderOnce,
    Rgba, ScrollWheelEvent, SharedString, Size, Styled, Window, anchored, canvas, deferred, div,
    point, prelude::*, px, relative, size,
};
use mk_icons::{Icon, icon};
use mk_theme::{Theme, tokens};

use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{self, CubicBezier, Ease, Tween, ease, gsap};
use crate::overlay::shadow;
use crate::tooltip::Tooltip;

// ---------------------------------------------------------------------------------------------
// Web values (`components/toast/engine.ts` STACK / DISTANCE / GESTURE, `core/timing.ts`
// TIMING.toast, `store.ts`, `toast.css`)

/// At most this many live toasts (`TOAST_LIMIT`).
const LIMIT: usize = 5;
/// Older toasts peek this far below the newer one (`STACK.peek`).
const PEEK: f32 = 16.0;
/// Each older toast is this much smaller (`STACK.scaleStep`), down to `STACK.minScale`.
const SCALE_STEP: f32 = 0.05;
const MIN_SCALE: f32 = 0.7;
/// Toasts drawn in the folded deck (`STACK.maxVisible`).
const MAX_VISIBLE: usize = 3;
/// Space between toasts of the open deck (`STACK.gap`).
const GAP: f32 = 8.0;
/// `DISTANCE.enter`, `.exit`, `.fade`.
const ENTER_DISTANCE: f32 = 12.0;
const EXIT_DISTANCE: f32 = 24.0;
const FADE_DISTANCE: f32 = 120.0;
/// `GESTURE.swipe`, `.wheel`, `.wheelEndMs`.
const SWIPE_DISMISS: f32 = 48.0;
const WHEEL_DISMISS: f32 = 80.0;
const WHEEL_END: Duration = Duration::from_millis(140);
/// A swipe that falls short springs back in 0.25 s `easeOutCubic`.
const CANCEL_DURATION: Duration = Duration::from_millis(250);
/// `store.ts` default duration.
const DEFAULT_DURATION: Duration = Duration::from_millis(4000);
/// `TIMING.toast`.
const RELAYOUT: Duration = Duration::from_millis(600);
const EXPAND: Duration = Duration::from_millis(550);
const EXPAND_STAGGER: Duration = Duration::from_millis(60);
const EXPAND_RATIO: f32 = 0.55;
const ENTER: Duration = Duration::from_millis(500);
const ENTER_RATIO: f32 = 0.58;
const ENTER_VELOCITY: f32 = -3.5;
const EXIT: Duration = Duration::from_millis(300);
const COLLAPSE_DELAY: Duration = Duration::from_millis(150);
const MORPH_SIZE: Duration = Duration::from_millis(320);
const MORPH_RADIUS: Duration = Duration::from_millis(700);
const MORPH_CONTENT: Duration = Duration::from_millis(320);
const MORPH_COLOR: Duration = Duration::from_millis(400);
const MORPH_COLOR_DELAY: Duration = Duration::from_millis(150);
const MORPH_SHADOW: Duration = Duration::from_millis(600);
const MORPH_SHADOW_DELAY: Duration = Duration::from_millis(50);
const MORPH_SAFETY: Duration = Duration::from_millis(1100);
const CHARS: Duration = Duration::from_millis(400);
const CHARS_DELAY: Duration = Duration::from_millis(225);
const CHARS_STAGGER: Duration = Duration::from_millis(20);
const CHARS_MAX: usize = 64;
/// Letters start 40 % of their line below their place (`yPercent: 40`).
const CHARS_RISE: f32 = 0.4;
/// The origin travel spring (`spring(144, 14, { velocity: 2400 })`).
const TRAVEL_STIFFNESS: f32 = 144.0;
const TRAVEL_DAMPING: f32 = 14.0;
const TRAVEL_KICK: f32 = 2400.0;
/// `toast.css`.
const RADIUS: f32 = 20.0;
const MAX_WIDTH: f32 = 420.0;
const MIN_HEIGHT: f32 = 48.0;
const EDGE: f32 = 16.0;
const ICON_SIZE: f32 = 18.0;
/// CSS `ease-out`: the colour, content and shadow transitions of the morph.
const CSS_EASE_OUT: Ease = Ease::Cubic(CubicBezier::new(0.0, 0.0, 0.58, 1.0));
/// `easeOut` of `core/channels.ts` (quadratic): radius and content of the morph.
const EASE_OUT: Ease = gsap::POWER1_OUT;
/// `easeOutCubic` / `easeInCubic` of `core/channels.ts`.
const EASE_OUT_CUBIC: Ease = gsap::POWER2_OUT;
const EASE_IN_CUBIC: Ease = gsap::POWER2_IN;

// ---------------------------------------------------------------------------------------------
// Payload

/// Semantic tone of a [`Toast`] (web `ToastTone`, plus the desktop `Warning`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ToastTone {
    /// Accent check (the web default).
    #[default]
    Success,
    /// Error colour, alert icon.
    Error,
    /// Muted info icon.
    Info,
    /// No icon.
    Neutral,
    /// Warning colour, attention icon (desktop extra).
    Warning,
}

impl ToastTone {
    fn icon(self) -> Option<Icon> {
        match self {
            ToastTone::Success => Some(Icon::Check),
            ToastTone::Error => Some(Icon::Alert),
            ToastTone::Info => Some(Icon::Info),
            ToastTone::Warning => Some(Icon::Attention),
            ToastTone::Neutral => None,
        }
    }

    /// `toast.css`: accent by default, `--mk-error` for errors, `--mk-muted` for info.
    fn icon_color(self, theme: &Theme) -> Rgba {
        let c = theme.colors;
        match self {
            ToastTone::Success | ToastTone::Neutral => c.accent,
            ToastTone::Error => c.error,
            ToastTone::Info => c.muted,
            ToastTone::Warning => c.warning,
        }
    }
}

/// Where [`Toaster`] keeps its deck. The web's is the top centre; the others are desktop extras.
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

    fn is_right(self) -> bool {
        matches!(self, ToastPlacement::TopRight | ToastPlacement::BottomRight)
    }

    /// `1` when offsets grow downward (top placements), `-1` when they grow upward.
    fn dir(self) -> f32 {
        if self.is_top() { 1.0 } else { -1.0 }
    }
}

/// Callback of a [`ToastAction`].
pub type ToastActionFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// Action button shown inside a [`Toast`]; pressing it runs `on_click` and closes the toast.
#[derive(Clone)]
pub struct ToastAction {
    pub label: SharedString,
    pub on_click: ToastActionFn,
}

/// The control a toast grows out of (see [`Toast::origin`]).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Origin {
    bounds: Bounds<Pixels>,
    color: Option<Rgba>,
    radius: Option<f32>,
}

/// A toast: what [`Toaster::push`] shows (or [`Toast::card`] previews).
///
/// ```ignore
/// Toast::new("Archivo guardado")
///     .origin(save_button_bounds)
///     .action("Deshacer", |_, _| {})
///     .duration(Duration::from_secs(6));
/// ```
#[derive(Clone)]
pub struct Toast {
    id: Option<SharedString>,
    message: SharedString,
    description: Option<SharedString>,
    tone: ToastTone,
    show_icon: bool,
    icon: Option<Icon>,
    action: Option<ToastAction>,
    dismissible: bool,
    duration: Option<Duration>,
    origin: Option<Origin>,
}

impl Toast {
    /// A [`ToastTone::Success`] toast with the toaster's default duration (4 s).
    pub fn new(message: impl Into<SharedString>) -> Self {
        Self {
            id: None,
            message: message.into(),
            description: None,
            tone: ToastTone::Success,
            show_icon: true,
            icon: None,
            action: None,
            dismissible: true,
            duration: None,
            origin: None,
        }
    }

    /// A [`ToastTone::Success`] toast (same as [`Toast::new`]).
    pub fn success(message: impl Into<SharedString>) -> Self {
        Self::new(message)
    }

    /// A [`ToastTone::Error`] toast.
    pub fn error(message: impl Into<SharedString>) -> Self {
        Self::new(message).tone(ToastTone::Error)
    }

    /// A [`ToastTone::Info`] toast.
    pub fn info(message: impl Into<SharedString>) -> Self {
        Self::new(message).tone(ToastTone::Info)
    }

    /// A [`ToastTone::Neutral`] toast (no icon).
    pub fn neutral(message: impl Into<SharedString>) -> Self {
        Self::new(message).tone(ToastTone::Neutral)
    }

    /// A [`ToastTone::Warning`] toast.
    pub fn warning(message: impl Into<SharedString>) -> Self {
        Self::new(message).tone(ToastTone::Warning)
    }

    /// Explicit id; pushing a toast with the id of a live one replaces it.
    pub fn id(mut self, id: impl Into<SharedString>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Second line under the message (desktop extra; the web toast is one line).
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// The [`ToastTone`].
    pub fn tone(mut self, tone: ToastTone) -> Self {
        self.tone = tone;
        self
    }

    /// Shows the tone's icon (default `true`, web option `icon`).
    pub fn show_icon(mut self, show: bool) -> Self {
        self.show_icon = show;
        self
    }

    /// Replaces the tone's icon with `icon`.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self.show_icon = true;
        self
    }

    /// An action button: pressing it runs `on_click`, then closes the toast.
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

    /// Shows the close button (default `true`).
    pub fn dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }

    /// Time on screen; `Duration::ZERO` keeps it until dismissed (web `duration: 0`).
    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = Some(duration);
        self
    }

    /// Keeps the toast until dismissed (`duration(Duration::ZERO)`).
    pub fn persistent(self) -> Self {
        self.duration(Duration::ZERO)
    }

    /// The control the toast grows out of, in window coordinates (web `origin`). Measure it when
    /// the control is pressed (`canvas` / `bounds_of`).
    pub fn origin(mut self, bounds: Bounds<Pixels>) -> Self {
        self.origin = Some(Origin {
            bounds,
            color: None,
            radius: None,
        });
        self
    }

    /// The origin control's fill and corner radius: the toast starts with them and hands over to
    /// its own (web reads them from the control's computed style). Call after [`Toast::origin`].
    pub fn origin_style(mut self, color: Rgba, radius: f32) -> Self {
        if let Some(o) = &mut self.origin {
            o.color = Some(color);
            o.radius = Some(radius);
        }
        self
    }

    fn leading_icon(&self) -> Option<Icon> {
        if !self.show_icon {
            return None;
        }
        self.icon.or_else(|| self.tone.icon())
    }

    /// A static card (docs, galleries, layout audits): the toast at rest, not interactive.
    pub fn card(theme: &Theme, toast: &Toast) -> AnyElement {
        let base_id = toast.id.clone().unwrap_or_else(|| {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            toast.tone.hash(&mut h);
            toast.message.as_ref().hash(&mut h);
            toast.description.as_ref().map(|d| d.as_ref()).hash(&mut h);
            SharedString::from(format!("card-{:x}", h.finish()))
        });
        div()
            .rounded(px(RADIUS))
            .bg(theme.colors.surface_4)
            .shadow(shadow::TOAST.layers(1.0))
            .child(ToastBody {
                id: base_id,
                theme: *theme,
                toast: toast.clone(),
                letters: None,
                dismiss_label: SharedString::new_static("Cerrar"),
                on_dismiss: None,
                on_action_after: None,
            })
            .into_any_element()
    }
}

// ---------------------------------------------------------------------------------------------
// Pure motion pieces

/// The web `springEase(ratio, velocity)` (`core/channels.ts`): a damped spring normalised to
/// progress `0..=1`, starting with `velocity`.
fn spring_ease(ratio: f32, velocity: f32, t: f32) -> f32 {
    if t >= 1.0 {
        return 1.0;
    }
    let damping = ratio.clamp(0.05, 0.999);
    let stiffness = 5.6_f32;
    let frequency = (stiffness / damping) * (1.0 - damping * damping).sqrt();
    let phase = (velocity - stiffness) / frequency;
    1.0 + (-stiffness * t).exp() * (-(frequency * t).cos() + phase * (frequency * t).sin())
}

/// Offset of the origin travel `t` seconds in: a 144 / 14 spring (mass 1) from `x0` with initial
/// velocity `v0`, towards 0 (closed form of the web's integrated spring).
fn travel_at(x0: f32, v0: f32, t: f32) -> f32 {
    let w0 = TRAVEL_STIFFNESS.sqrt();
    let zeta = TRAVEL_DAMPING / (2.0 * w0);
    let wd = w0 * (1.0 - zeta * zeta).sqrt();
    let decay = (-zeta * w0 * t).exp();
    decay * (x0 * (wd * t).cos() + (v0 + zeta * w0 * x0) / wd * (wd * t).sin())
}

/// Whether the travel from `x0` / `v0` has settled (under half a pixel) `t` seconds in.
fn travel_settled(x0: f32, v0: f32, t: f32) -> bool {
    let w0 = TRAVEL_STIFFNESS.sqrt();
    let zeta = TRAVEL_DAMPING / (2.0 * w0);
    let wd = w0 * (1.0 - zeta * zeta).sqrt();
    let envelope = (x0.abs() + (v0.abs() + zeta * w0 * x0.abs()) / wd) * (-zeta * w0 * t).exp();
    envelope < 0.5
}

/// Progress of a tween of `dur` starting `delay` into `elapsed`, eased (`1.0` past its end).
fn eased(elapsed: Duration, delay: Duration, dur: Duration, curve: Ease) -> f32 {
    let t = elapsed.saturating_sub(delay).as_secs_f32() / dur.as_secs_f32();
    if t >= 1.0 {
        1.0
    } else {
        curve.solve(t.max(0.0))
    }
}

/// Where a live toast rests: index 0 is the newest, on top (web `layout`).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Slot {
    y: f32,
    scale: f32,
    opacity: f32,
    visible: bool,
}

fn layout(count: usize, expanded: bool, heights: &[f32]) -> Vec<Slot> {
    let mut offset = 0.0;
    (0..count)
        .map(|index| {
            if expanded {
                let slot = Slot {
                    y: offset,
                    scale: 1.0,
                    opacity: 1.0,
                    visible: true,
                };
                offset += heights.get(index).copied().unwrap_or(MIN_HEIGHT) + GAP;
                return slot;
            }
            let visible = index < MAX_VISIBLE;
            Slot {
                y: index as f32 * PEEK,
                scale: (1.0 - index as f32 * SCALE_STEP).max(MIN_SCALE),
                opacity: if visible { 1.0 } else { 0.0 },
                visible,
            }
        })
        .collect()
}

/// One frame of the origin morph, relative to the toast's resting rect (its top-left is `0, 0`).
#[derive(Clone, Copy, Debug, PartialEq)]
struct MorphPose {
    rect: Bounds<Pixels>,
    radius: f32,
    /// How far the colour handed over from the opener's to the toast's (`0..=1`).
    color: f32,
    content_opacity: f32,
    shadow: f32,
    running: bool,
}

fn morph_pose(
    origin: &Origin,
    rest: Bounds<Pixels>,
    center: Point<Pixels>,
    el: Duration,
) -> MorphPose {
    let start = origin.bounds;
    let x0 = f32::from(start.origin.x - rest.origin.x);
    let y0 = f32::from(start.origin.y - rest.origin.y);
    // Kicked towards the middle of the window (`towardX` / `towardY`).
    let toward_x = if start.center().x < center.x {
        1.0
    } else {
        -1.0
    };
    let toward_y = if start.center().y < center.y {
        1.0
    } else {
        -1.0
    };
    let (vx, vy) = (TRAVEL_KICK * toward_x, TRAVEL_KICK * toward_y);
    let t = el.as_secs_f32();
    let s = eased(el, Duration::ZERO, MORPH_SIZE, ease::LIQUID_SIZE);
    let w = motion::lerp(f32::from(start.size.width), f32::from(rest.size.width), s);
    let h = motion::lerp(f32::from(start.size.height), f32::from(rest.size.height), s);
    let start_radius = origin
        .radius
        .unwrap_or(0.0)
        .min(f32::from(start.size.height) * 0.5);
    let r = eased(el, Duration::ZERO, MORPH_RADIUS, EASE_OUT);
    let content = eased(el, Duration::ZERO, MORPH_CONTENT, EASE_OUT);
    let color = eased(el, MORPH_COLOR_DELAY, MORPH_COLOR, CSS_EASE_OUT);
    let settled = el >= MORPH_SAFETY
        || (el >= MORPH_COLOR_DELAY + MORPH_COLOR.max(MORPH_RADIUS)
            && travel_settled(x0, vx, t)
            && travel_settled(y0, vy, t));
    if settled {
        return MorphPose {
            rect: Bounds::new(point(px(0.0), px(0.0)), rest.size),
            radius: RADIUS,
            color: 1.0,
            content_opacity: 1.0,
            shadow: 1.0,
            running: false,
        };
    }
    MorphPose {
        rect: Bounds::new(
            point(px(travel_at(x0, vx, t)), px(travel_at(y0, vy, t))),
            size(px(w), px(h)),
        ),
        radius: motion::lerp(start_radius, RADIUS, r),
        color,
        // The content fades in with the colour and out of its 8 px blur (`e²`).
        content_opacity: color * content * content,
        shadow: eased(el, MORPH_SHADOW_DELAY, MORPH_SHADOW, CSS_EASE_OUT),
        running: true,
    }
}

/// Rise (`0..=1` of the line, `1` = fully below) and opacity of letter `i`, `el` after the toast
/// entered.
fn letter_pose(i: usize, el: Duration) -> (f32, f32) {
    let delay = CHARS_DELAY + CHARS_STAGGER.saturating_mul(u32::try_from(i).unwrap_or(u32::MAX));
    let e = eased(el, delay, CHARS, EASE_OUT_CUBIC).clamp(0.0, 1.0);
    (CHARS_RISE * (1.0 - e), e * e)
}

/// How long the letter reveal of `letters` letters lasts.
fn letters_total(letters: usize) -> Duration {
    CHARS_DELAY
        + CHARS_STAGGER.saturating_mul(u32::try_from(letters.saturating_sub(1)).unwrap_or(0))
        + CHARS
}

// ---------------------------------------------------------------------------------------------
// The deck: toasts, timers and the open / folded state (pure, `store.ts` + the deck of
// `engine.ts`)

/// A toast's timer (web `toastTimers`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Timer {
    /// `duration: 0`: stays until dismissed.
    Persistent,
    Running {
        deadline: Instant,
    },
    Paused {
        remaining: Duration,
    },
}

impl Timer {
    fn pause(&mut self, now: Instant) {
        if let Timer::Running { deadline } = *self {
            *self = Timer::Paused {
                remaining: deadline.saturating_duration_since(now),
            };
        }
    }

    fn resume(&mut self, now: Instant) {
        if let Timer::Paused { remaining } = *self {
            *self = Timer::Running {
                deadline: now + remaining,
            };
        }
    }
}

/// Whether the deck is folded, spread, or spread with a fold scheduled (150 ms after leaving).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeckState {
    Folded,
    Open,
    Folding { at: Instant },
}

struct Item {
    id: SharedString,
    toast: Toast,
    pushed_at: Instant,
    /// When its exit started (`closing` in the store).
    closing_at: Option<Instant>,
    timer: Timer,
}

struct Deck {
    /// Oldest first (the store's order).
    items: Vec<Item>,
    state: DeckState,
    /// Set when the deck opened or folded: the next relayout springs with the cascade.
    toggled: bool,
}

impl Deck {
    fn new() -> Self {
        Self {
            items: Vec::new(),
            state: DeckState::Folded,
            toggled: false,
        }
    }

    fn is_open(&self) -> bool {
        !matches!(self.state, DeckState::Folded)
    }

    /// Live toasts, newest first.
    fn live(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().rev().filter(|i| i.closing_at.is_none())
    }

    fn get_mut(&mut self, id: &str) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id.as_ref() == id)
    }

    /// Adds a toast (replacing a live one with the same id); closes the oldest live toasts beyond
    /// [`LIMIT`]. Under `reduced` closed toasts leave at once.
    fn push(
        &mut self,
        id: SharedString,
        toast: Toast,
        duration: Duration,
        now: Instant,
        reduced: bool,
    ) {
        self.items.retain(|i| i.id != id);
        let live: Vec<SharedString> = self
            .items
            .iter()
            .filter(|i| i.closing_at.is_none())
            .map(|i| i.id.clone())
            .collect();
        let extra = (live.len() + 1).saturating_sub(LIMIT);
        for old in live.iter().take(extra) {
            self.dismiss(old, now, reduced);
        }
        let timer = if duration.is_zero() {
            Timer::Persistent
        } else if self.is_open() {
            Timer::Paused {
                remaining: duration,
            }
        } else {
            Timer::Running {
                deadline: now + duration,
            }
        };
        self.items.push(Item {
            id,
            toast,
            pushed_at: now,
            closing_at: None,
            timer,
        });
    }

    /// Starts the exit of `id`. `false` when it is not live.
    fn dismiss(&mut self, id: &str, now: Instant, reduced: bool) -> bool {
        let Some(ix) = self
            .items
            .iter()
            .position(|i| i.id.as_ref() == id && i.closing_at.is_none())
        else {
            return false;
        };
        if reduced {
            self.items.remove(ix);
        } else {
            self.items[ix].closing_at = Some(now);
        }
        if self.live().next().is_none() {
            self.state = DeckState::Folded;
        }
        true
    }

    /// Pointer over a toast: spread the deck and pause every timer.
    fn open(&mut self, now: Instant) {
        match self.state {
            DeckState::Open => {}
            DeckState::Folding { .. } => self.state = DeckState::Open,
            DeckState::Folded => {
                self.state = DeckState::Open;
                self.toggled = true;
                for item in &mut self.items {
                    item.timer.pause(now);
                }
            }
        }
    }

    /// Pointer left: fold 150 ms later.
    fn leave(&mut self, now: Instant) {
        if self.state == DeckState::Open {
            self.state = DeckState::Folding {
                at: now + COLLAPSE_DELAY,
            };
        }
    }

    /// A gesture holds this toast's timer.
    fn hold(&mut self, id: &str, now: Instant) {
        if let Some(item) = self.get_mut(id) {
            item.timer.pause(now);
        }
    }

    /// The gesture ended without dismissing: the timer runs again unless the deck is open.
    fn release(&mut self, id: &str, now: Instant) {
        if self.is_open() {
            return;
        }
        if let Some(item) = self.get_mut(id) {
            item.timer.resume(now);
        }
    }

    /// Folds a due deck, closes expired toasts and drops finished exits. `true` when the list
    /// or the deck changed.
    fn advance(&mut self, now: Instant, reduced: bool) -> bool {
        let mut changed = false;
        if let DeckState::Folding { at } = self.state
            && at <= now
        {
            self.state = DeckState::Folded;
            self.toggled = true;
            for item in &mut self.items {
                item.timer.resume(at);
            }
            changed = true;
        }
        let expired: Vec<(SharedString, Instant)> = self
            .items
            .iter()
            .filter(|i| i.closing_at.is_none())
            .filter_map(|i| match i.timer {
                Timer::Running { deadline } if deadline <= now => Some((i.id.clone(), deadline)),
                _ => None,
            })
            .collect();
        for (id, deadline) in expired {
            changed |= self.dismiss(&id, deadline, reduced);
        }
        let before = self.items.len();
        self.items
            .retain(|i| i.closing_at.is_none_or(|at| at + EXIT > now && !reduced));
        changed || self.items.len() != before
    }

    /// The next instant something changes by itself (a timer, the fold, an exit ending).
    fn next_deadline(&self) -> Option<Instant> {
        let fold = match self.state {
            DeckState::Folding { at } => Some(at),
            _ => None,
        };
        self.items
            .iter()
            .filter_map(|i| match (i.closing_at, i.timer) {
                (Some(at), _) => Some(at + EXIT),
                (None, Timer::Running { deadline }) => Some(deadline),
                _ => None,
            })
            .chain(fold)
            .min()
    }
}

// ---------------------------------------------------------------------------------------------
// Card body

type VoidFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// The row inside the shell: icon, message, action, close (`.mk-toast__body`).
#[derive(IntoElement)]
struct ToastBody {
    id: SharedString,
    theme: Theme,
    toast: Toast,
    /// Letter reveal: `Some(elapsed since the toast entered)` while it runs.
    letters: Option<Duration>,
    dismiss_label: SharedString,
    on_dismiss: Option<VoidFn>,
    on_action_after: Option<VoidFn>,
}

impl ToastBody {
    fn message(&self) -> AnyElement {
        let label = tokens::type_scale::LABEL_LARGE;
        let line = label.size * label.relative_line_height();
        let Some(el) = self.letters else {
            return div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child(self.toast.message.clone())
                .into_any_element();
        };
        // One box per letter; words stay together, spaces are gaps (letters only are counted,
        // as the web splits only the letters into spans).
        let mut row = div()
            .flex_1()
            .flex()
            .flex_row()
            .items_end()
            .whitespace_nowrap();
        let mut ix = 0;
        for (w, word) in self.toast.message.split(' ').enumerate() {
            if w > 0 {
                row = row.child(div().flex_none().w(px(label.size * 0.27)));
            }
            for ch in word.chars() {
                let (rise, opacity) = letter_pose(ix, el);
                ix += 1;
                row = row.child(
                    div()
                        .flex_none()
                        .relative()
                        .top(px(rise * line))
                        .opacity(opacity)
                        .child(SharedString::from(ch.to_string())),
                );
            }
        }
        row.into_any_element()
    }
}

impl RenderOnce for ToastBody {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let label = tokens::type_scale::LABEL_LARGE;
        let desc_style = tokens::type_scale::BODY_SMALL;
        let ring = self.theme.focus_ring();
        let interactive = self.on_dismiss.is_some();

        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(self.message())
            .when_some(self.toast.description.clone(), |d, desc| {
                d.child(
                    div()
                        .text_size(px(desc_style.size))
                        .font_weight(desc_style.font_weight())
                        .line_height(relative(desc_style.relative_line_height()))
                        .text_color(c.muted)
                        .child(desc),
                )
            });

        let action = self.toast.action.as_ref().map(|action| {
            let action_id =
                ElementId::from(SharedString::from(format!("toast-{}-action", self.id)));
            let hover = Rgba {
                a: 0.10,
                ..c.accent
            };
            let press = Rgba {
                a: 0.16,
                ..c.accent
            };
            let focus = interactive.then(|| focus::handle(window, cx, &action_id));
            let on_click = action.on_click.clone();
            let after = self.on_action_after.clone();
            let btn = div()
                .id(action_id.clone())
                .flex_none()
                .h(px(32.0))
                .px(px(12.0))
                .rounded_full()
                .flex()
                .items_center()
                .text_color(c.accent)
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(press))
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .when(interactive, |d| {
                    d.on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        on_click(window, cx);
                        if let Some(after) = &after {
                            after(window, cx);
                        }
                    })
                })
                .child(action.label.clone());
            focus::wire(btn, focus, &action_id, 16.0, ring)
        });

        let dismiss = self.toast.dismissible.then(|| {
            let dismiss_id =
                ElementId::from(SharedString::from(format!("toast-{}-dismiss", self.id)));
            let hover = Rgba { a: 0.12, ..c.text };
            let focus = interactive.then(|| focus::handle(window, cx, &dismiss_id));
            let on_dismiss = self.on_dismiss.clone();
            let btn = div()
                .id(dismiss_id.clone())
                .size(px(28.0))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .when_some(on_dismiss, |d, cb| {
                    d.on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        cb(window, cx);
                    })
                    .tooltip(Tooltip::text(&self.theme, self.dismiss_label.clone()))
                })
                .child(icon(Icon::Close, 14.0, c.muted));
            focus::wire(btn, focus, &dismiss_id, 14.0, ring)
        });

        let body = div()
            .min_h(px(MIN_HEIGHT))
            .pl(px(16.0))
            .pr(px(if dismiss.is_some() || action.is_some() {
                8.0
            } else {
                16.0
            }))
            .py(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .font_family(ty.ui_family)
            .text_size(px(label.size))
            .font_weight(FontWeight::MEDIUM)
            .line_height(relative(label.relative_line_height()))
            .text_color(c.text)
            .when_some(self.toast.leading_icon(), |d, ic| {
                d.child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(ic, ICON_SIZE, self.toast.tone.icon_color(&self.theme))),
                )
            })
            .child(text)
            .children(action)
            .children(dismiss);
        mark(
            body,
            BoxKind::Widget,
            format!("toast:{}", self.toast.message),
            false,
        )
    }
}

// ---------------------------------------------------------------------------------------------
// Toaster

/// What a card is doing besides resting in its slot.
#[derive(Clone, Copy, Debug)]
enum Gesture {
    /// Pointer pressed on the card: `offset` is the swipe (toward the deck's edge is negative).
    Drag { start_y: f32, offset: f32 },
    /// Wheel turning over the card.
    Wheel { offset: f32, last_at: Instant },
}

#[derive(Clone, Copy)]
struct CardState {
    y: Tween<f32>,
    scale: Tween<f32>,
    opacity: Tween<f32>,
    /// A swipe springing back to its slot.
    back: Tween<f32>,
    size: Option<Size<Pixels>>,
    /// The origin morph started (once the card was measured).
    morph_at: Option<Instant>,
    /// Where the card was when its exit started.
    exit_from: Option<f32>,
}

impl CardState {
    fn new(slot: Slot) -> Self {
        Self {
            y: Tween::new(slot.y),
            scale: Tween::new(slot.scale),
            opacity: Tween::new(slot.opacity),
            back: Tween::new(0.0),
            size: None,
            morph_at: None,
            exit_from: None,
        }
    }
}

/// The toast deck. Mount the entity once per window (it renders a deferred layer above dialogs)
/// and [`push`](Self::push) toasts into it.
///
/// ```ignore
/// let toaster = cx.new(|cx| Toaster::new(theme, cx));
/// toaster.update(cx, |t, cx| {
///     t.push(Toast::new("Cambios guardados"), cx);
/// });
/// ```
pub struct Toaster {
    theme: Theme,
    placement: ToastPlacement,
    default_duration: Duration,
    dismiss_label: SharedString,
    deck: Deck,
    next_id: u64,
    cards: HashMap<SharedString, CardState>,
    gesture: Option<(SharedString, Gesture)>,
    timer_gen: u64,
    scheduled: Option<Instant>,
}

impl Toaster {
    /// An empty deck at [`ToastPlacement::TopCenter`], 4 s per toast, close label "Cerrar".
    pub fn new(theme: Theme, _cx: &mut Context<Self>) -> Self {
        Self {
            theme,
            placement: ToastPlacement::default(),
            default_duration: DEFAULT_DURATION,
            dismiss_label: SharedString::new_static("Cerrar"),
            deck: Deck::new(),
            next_id: 0,
            cards: HashMap::new(),
            gesture: None,
            timer_gen: 0,
            scheduled: None,
        }
    }

    /// Starting [`ToastPlacement`].
    pub fn with_placement(mut self, placement: ToastPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// Time on screen of toasts without their own [`Toast::duration`] (default 4 s).
    pub fn with_default_duration(mut self, duration: Duration) -> Self {
        self.default_duration = duration;
        self
    }

    /// Name of the close button, shown as its tooltip (web `labels.dismiss`, default "Cerrar").
    pub fn with_dismiss_label(mut self, label: impl Into<SharedString>) -> Self {
        self.dismiss_label = label.into();
        self
    }

    /// Current [`ToastPlacement`].
    pub fn placement(&self) -> ToastPlacement {
        self.placement
    }

    /// Moves the deck.
    pub fn set_placement(&mut self, placement: ToastPlacement, cx: &mut Context<Self>) {
        if self.placement != placement {
            self.placement = placement;
            cx.notify();
        }
    }

    /// Changes the theme of every toast.
    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        if self.theme != theme {
            self.theme = theme;
            cx.notify();
        }
    }

    /// Changes the close button's label.
    pub fn set_dismiss_label(&mut self, label: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.dismiss_label = label.into();
        cx.notify();
    }

    /// Shows `toast` and returns its id (its own [`Toast::id`] or a generated one). A sixth live
    /// toast closes the oldest.
    pub fn push(&mut self, toast: Toast, cx: &mut Context<Self>) -> SharedString {
        let now = motion::now();
        let reduced = motion::reduced_motion();
        self.deck.advance(now, reduced);
        let id = toast.id.clone().unwrap_or_else(|| {
            self.next_id = self.next_id.wrapping_add(1);
            SharedString::from(format!("auto-{}", self.next_id))
        });
        self.cards.remove(&id);
        if self.gesture.as_ref().is_some_and(|(g, _)| *g == id) {
            self.gesture = None;
        }
        let duration = toast.duration.unwrap_or(self.default_duration);
        self.deck.push(id.clone(), toast, duration, now, reduced);
        self.sync_timer(cx);
        cx.notify();
        id
    }

    /// Starts closing `id`; `false` when it is not on screen.
    pub fn dismiss(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let now = motion::now();
        let done = self.deck.dismiss(id, now, motion::reduced_motion());
        if done {
            if self.gesture.as_ref().is_some_and(|(g, _)| g.as_ref() == id) {
                self.gesture = None;
            }
            self.sync_timer(cx);
            cx.notify();
        }
        done
    }

    /// Closes every toast with its exit animation.
    pub fn dismiss_all(&mut self, cx: &mut Context<Self>) {
        let now = motion::now();
        let reduced = motion::reduced_motion();
        let ids: Vec<SharedString> = self.deck.live().map(|i| i.id.clone()).collect();
        for id in ids {
            self.deck.dismiss(&id, now, reduced);
        }
        self.gesture = None;
        self.sync_timer(cx);
        cx.notify();
    }

    /// Removes every toast at once, without animation (web `toast.clear()`).
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.deck = Deck::new();
        self.cards.clear();
        self.gesture = None;
        self.sync_timer(cx);
        cx.notify();
    }

    /// Toasts on screen, including those still leaving.
    pub fn len(&self) -> usize {
        self.deck.items.len()
    }

    /// No toast on screen.
    pub fn is_empty(&self) -> bool {
        self.deck.items.is_empty()
    }

    /// Ids of the live (not leaving) toasts, oldest first.
    pub fn visible_ids(&self) -> Vec<SharedString> {
        self.deck
            .items
            .iter()
            .filter(|i| i.closing_at.is_none())
            .map(|i| i.id.clone())
            .collect()
    }

    /// Whether the deck is spread (pointer over it, or folding in 150 ms).
    pub fn is_expanded(&self) -> bool {
        self.deck.is_open()
    }

    fn hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
        let now = motion::now();
        if hovered {
            self.deck.open(now);
        } else {
            self.deck.leave(now);
        }
        self.sync_timer(cx);
        cx.notify();
    }

    fn begin_drag(&mut self, id: &SharedString, y: f32, cx: &mut Context<Self>) {
        self.deck.hold(id, motion::now());
        if let Some(card) = self.cards.get_mut(id) {
            card.back = Tween::new(0.0);
        }
        self.gesture = Some((
            id.clone(),
            Gesture::Drag {
                start_y: y,
                offset: 0.0,
            },
        ));
        self.sync_timer(cx);
        cx.notify();
    }

    fn update_drag(&mut self, y: f32, cx: &mut Context<Self>) {
        let dir = self.placement.dir();
        if let Some((_, Gesture::Drag { start_y, offset })) = &mut self.gesture {
            // Toward the deck's edge it follows the pointer; away from it a mouse does not move
            // it (the web's resistance is for touch).
            let next = ((y - *start_y) * dir).min(0.0);
            if (next - *offset).abs() > 0.1 {
                *offset = next;
                cx.notify();
            }
        }
    }

    fn end_gesture(&mut self, cx: &mut Context<Self>) {
        let Some((id, gesture)) = self.gesture.take() else {
            return;
        };
        let (offset, threshold) = match gesture {
            Gesture::Drag { offset, .. } => (offset, SWIPE_DISMISS),
            Gesture::Wheel { offset, .. } => (offset, WHEEL_DISMISS),
        };
        let now = motion::now();
        if offset < -threshold {
            if let Some(card) = self.cards.get_mut(&id) {
                card.back = Tween::new(offset);
            }
            self.deck.dismiss(&id, now, motion::reduced_motion());
        } else {
            if let Some(card) = self.cards.get_mut(&id) {
                card.back = Tween::new(offset);
                if motion::reduced_motion() {
                    card.back.set(0.0);
                } else {
                    card.back.to_at(0.0, CANCEL_DURATION, EASE_OUT_CUBIC, now);
                }
            }
            self.deck.release(&id, now);
        }
        self.sync_timer(cx);
        cx.notify();
    }

    fn wheel(&mut self, id: &SharedString, ev: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let now = motion::now();
        let dy = f32::from(ev.delta.pixel_delta(px(16.0)).y) * self.placement.dir();
        let offset = match &self.gesture {
            Some((g, Gesture::Wheel { offset, .. })) if g == id => *offset,
            _ => {
                self.deck.hold(id, now);
                0.0
            }
        };
        let offset = (offset + dy).min(0.0);
        self.gesture = Some((
            id.clone(),
            Gesture::Wheel {
                offset,
                last_at: now,
            },
        ));
        self.sync_timer(cx);
        cx.notify();
    }

    /// The next instant the toaster must wake up by itself.
    fn next_deadline(&self) -> Option<Instant> {
        let wheel_end = match &self.gesture {
            Some((_, Gesture::Wheel { last_at, .. })) => Some(*last_at + WHEEL_END),
            _ => None,
        };
        self.deck.next_deadline().into_iter().chain(wheel_end).min()
    }

    /// Folds due state: wheel gestures that went quiet, the deck. `true` when something changed.
    fn advance(&mut self, now: Instant, cx: &mut Context<Self>) -> bool {
        if let Some((_, Gesture::Wheel { last_at, .. })) = &self.gesture
            && *last_at + WHEEL_END <= now
        {
            self.end_gesture(cx);
        }
        let changed = self.deck.advance(now, motion::reduced_motion());
        let ids: Vec<SharedString> = self.deck.items.iter().map(|i| i.id.clone()).collect();
        self.cards.retain(|id, _| ids.contains(id));
        changed
    }

    /// One one-shot timer for the next deadline (no polling, nothing at rest).
    fn sync_timer(&mut self, cx: &mut Context<Self>) {
        let deadline = self.next_deadline();
        if deadline == self.scheduled {
            return;
        }
        self.timer_gen = self.timer_gen.wrapping_add(1);
        self.scheduled = deadline;
        let Some(deadline) = deadline else {
            return;
        };
        let generation = self.timer_gen;
        let wait = deadline.saturating_duration_since(motion::now());
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |toaster, cx| {
                if toaster.timer_gen != generation {
                    return;
                }
                toaster.scheduled = None;
                if toaster.advance(motion::now(), cx) {
                    cx.notify();
                }
                toaster.sync_timer(cx);
            });
        })
        .detach();
    }

    /// Retargets the slots of the live cards; a deck that just opened or folded springs with the
    /// 60 ms cascade, other changes take the 0.6 s relayout.
    fn relayout(&mut self, now: Instant) {
        let reduced = motion::reduced_motion();
        let live: Vec<SharedString> = self.deck.live().map(|i| i.id.clone()).collect();
        let heights: Vec<f32> = live
            .iter()
            .map(|id| {
                self.cards
                    .get(id)
                    .and_then(|c| c.size)
                    .map_or(MIN_HEIGHT, |s| f32::from(s.height))
            })
            .collect();
        let slots = layout(live.len(), self.deck.is_open(), &heights);
        let toggled = std::mem::take(&mut self.deck.toggled);
        for (index, (id, slot)) in live.iter().zip(slots).enumerate() {
            let card = self
                .cards
                .entry(id.clone())
                .or_insert_with(|| CardState::new(slot));
            let (dur, curve, at) = if toggled {
                (
                    EXPAND,
                    Ease::Ratio(EXPAND_RATIO),
                    now + EXPAND_STAGGER.saturating_mul(u32::try_from(index).unwrap_or(0)),
                )
            } else {
                (RELAYOUT, EASE_OUT_CUBIC, now)
            };
            let retarget = |tw: &mut Tween<f32>, target: f32| {
                if (tw.target() - target).abs() > 0.01 {
                    if reduced {
                        tw.set(target);
                    } else {
                        tw.to_at(target, dur, curve, at);
                    }
                }
            };
            retarget(&mut card.y, slot.y);
            retarget(&mut card.scale, slot.scale);
            retarget(&mut card.opacity, slot.opacity);
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one card: slot, enter, morph, gesture, exit"
    )]
    fn render_card(
        &mut self,
        id: &SharedString,
        index: Option<usize>,
        vp: Size<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let now = motion::now();
        let reduced = motion::reduced_motion();
        let item = self.deck.items.iter().find(|i| &i.id == id)?;
        let toast = item.toast.clone();
        let pushed_at = item.pushed_at;
        let closing_at = item.closing_at;
        let gesture = self
            .gesture
            .as_ref()
            .filter(|(g, _)| g == id)
            .map(|(_, g)| *g);
        let card = self.cards.get_mut(id)?;
        let mut running = false;

        // Slot in the deck.
        let mut y = card.y.tick(window);
        let deck_scale = card.scale.tick(window);
        let mut opacity = card.opacity.tick(window);
        let visible = index.is_some_and(|ix| self.deck.is_open() || ix < MAX_VISIBLE);

        // Swipe / wheel offset (negative toward the edge), or its return.
        let offset = match gesture {
            Some(Gesture::Drag { offset, .. } | Gesture::Wheel { offset, .. }) => offset,
            None => card.back.tick(window),
        };
        opacity *= (1.0 + offset.min(0.0) / FADE_DISTANCE).max(0.0);
        // The swipe moves the shell inside its hit box, which stays in the slot (the pointer
        // keeps acting on the card while it slides away from under it).
        let shift = px((offset * self.placement.dir()).round());

        // Origin morph: starts once the card has been measured.
        let origin = toast.origin.filter(|_| !reduced && closing_at.is_none());
        if origin.is_some() && card.morph_at.is_none() && card.size.is_some() {
            card.morph_at = Some(now);
        }
        let waiting_for_size = origin.is_some() && card.morph_at.is_none();

        // Enter without origin: 12 px drop on spring .58 out of a 6 px blur.
        if origin.is_none() && closing_at.is_none() && !reduced {
            let el = now.saturating_duration_since(pushed_at);
            if el < ENTER {
                let e = spring_ease(
                    ENTER_RATIO,
                    ENTER_VELOCITY,
                    el.as_secs_f32() / ENTER.as_secs_f32(),
                );
                y -= ENTER_DISTANCE * (1.0 - e);
                opacity *= e.clamp(0.0, 1.0).powi(2);
                running = true;
            }
        }

        // Exit: 24 px toward the edge into a 4 px blur.
        if let Some(at) = closing_at {
            let from = *card.exit_from.get_or_insert(y);
            let e = eased(
                now.saturating_duration_since(at),
                Duration::ZERO,
                EXIT,
                EASE_IN_CUBIC,
            );
            y = from - EXIT_DISTANCE * e;
            opacity *= (1.0 - e).powi(2);
            running |= e < 1.0;
        }

        // Letters.
        let letter_count = toast.message.chars().filter(|c| *c != ' ').count();
        let since = now.saturating_duration_since(pushed_at);
        let letters = (!reduced
            && closing_at.is_none()
            && letter_count <= CHARS_MAX
            && since < letters_total(letter_count))
        .then_some(since);
        running |= letters.is_some();

        let size_now = card.size;
        let morph_at = card.morph_at;
        if running || waiting_for_size {
            motion::request_frame(window);
        }

        let this = cx.entity();
        let dismiss_id = id.clone();
        let dismiss: VoidFn = Rc::new(move |_, cx| {
            this.update(cx, |t, cx| {
                t.dismiss(&dismiss_id, cx);
            });
        });
        let interactive = closing_at.is_none() && visible;
        let body = ToastBody {
            id: id.clone(),
            theme: self.theme,
            toast,
            letters,
            dismiss_label: self.dismiss_label.clone(),
            on_dismiss: interactive.then(|| dismiss.clone()),
            on_action_after: interactive.then_some(dismiss),
        };
        // The body is laid out at its own size and measured.
        let measure_entity = cx.entity();
        let measure_id = id.clone();
        let measured = div().relative().flex_none().child(body).child(
            canvas(
                move |bounds, window, cx| {
                    measure_entity.update(cx, |t, _| {
                        if let Some(card) = t.cards.get_mut(&measure_id)
                            && card.size != Some(bounds.size)
                        {
                            card.size = Some(bounds.size);
                            window.refresh();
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

        let c = self.theme.colors;
        let bg = c.surface_4;
        let max_w = (f32::from(vp.width) - 2.0 * EDGE).clamp(0.0, MAX_WIDTH);
        let frame_id = ElementId::from(SharedString::from(format!("toast-{id}")));
        // Tests and audits find the visible shell by `toast-<id>`.
        let frame_sel = format!("toast-{id}");

        let shell: AnyElement = match (origin, morph_at, size_now) {
            (Some(origin), Some(at), Some(sz)) => {
                // Resting rect in window coordinates (for the travel and the kick direction).
                let rest_x = if self.placement.is_right() {
                    vp.width - px(EDGE) - sz.width
                } else {
                    (vp.width - sz.width) * 0.5
                };
                let rest_y = if self.placement.is_top() {
                    px(EDGE + y)
                } else {
                    vp.height - px(EDGE + y) - sz.height
                };
                let rest = Bounds::new(point(rest_x, rest_y), sz);
                let center = point(vp.width * 0.5, vp.height * 0.5);
                let pose = morph_pose(&origin, rest, center, now.saturating_duration_since(at));
                if pose.running {
                    motion::request_frame(window);
                }
                let from = origin.color.unwrap_or(bg);
                let fill = motion::lerp(from, bg, pose.color);
                let r = pose.rect;
                div()
                    .relative()
                    .flex_none()
                    .w(sz.width)
                    .h(sz.height)
                    .child(
                        div()
                            .id(frame_id)
                            .debug_selector(move || frame_sel)
                            .absolute()
                            .left(r.origin.x)
                            .top(r.origin.y)
                            .w(r.size.width)
                            .h(r.size.height)
                            .rounded(px(pose.radius))
                            .bg(fill)
                            .shadow(shadow::TOAST.layers(pose.shadow))
                            .overflow_hidden()
                            .child(
                                div()
                                    .absolute()
                                    .left((r.size.width - sz.width) * 0.5)
                                    .top((r.size.height - sz.height) * 0.5)
                                    .opacity(pose.content_opacity)
                                    .child(measured),
                            ),
                    )
                    .into_any_element()
            }
            _ => {
                let scaled = size_now.filter(|_| (deck_scale - 1.0).abs() > 0.001);
                match scaled {
                    // An older card of the folded deck: the box shrinks around its top centre,
                    // the content (under the newer card) stays its size, clipped.
                    Some(sz) => {
                        let w = (sz.width * deck_scale).round();
                        let h = (sz.height * deck_scale).round();
                        div()
                            .id(frame_id)
                            .debug_selector(move || frame_sel)
                            .relative()
                            .flex_none()
                            .w(w)
                            .h(h)
                            .rounded(px(RADIUS * deck_scale))
                            .bg(bg)
                            .shadow(shadow::TOAST.layers(1.0))
                            .overflow_hidden()
                            .child(
                                div()
                                    .absolute()
                                    .left((w - sz.width) * 0.5)
                                    .top(px(0.0))
                                    .child(measured),
                            )
                            .into_any_element()
                    }
                    None => div()
                        .id(frame_id)
                        .debug_selector(move || frame_sel)
                        .flex_none()
                        .max_w(px(max_w))
                        .rounded(px(RADIUS))
                        .bg(bg)
                        .shadow(shadow::TOAST.layers(1.0))
                        .overflow_hidden()
                        .when(waiting_for_size, |d| d.opacity(0.0))
                        .child(measured)
                        .into_any_element(),
                }
            }
        };

        // Hover, press and wheel live on a box around the shell, which occludes what is behind it
        // (nothing inside occludes it, so it stays hovered over the buttons too; the buttons stop
        // the press themselves).
        let mut slot = div()
            .id(ElementId::from(SharedString::from(format!(
                "toast-slot-{id}"
            ))))
            .absolute()
            .opacity(opacity.clamp(0.0, 1.0))
            .flex()
            .flex_row();
        let pos = px((EDGE + y).round());
        slot = if self.placement.is_top() {
            slot.top(pos)
        } else {
            slot.bottom(pos)
        };
        slot = if self.placement.is_right() {
            slot.right(px(EDGE))
        } else {
            slot.left_0().w(vp.width).justify_center()
        };
        let slot = if interactive {
            let hover = cx.entity();
            let press = cx.entity();
            let wheel = cx.entity();
            let (press_id, wheel_id) = (id.clone(), id.clone());
            slot.child(
                div()
                    .id(ElementId::from(SharedString::from(format!(
                        "toast-hit-{id}"
                    ))))
                    .occlude()
                    .flex_none()
                    .on_hover(move |hovered, _, cx| {
                        hover.update(cx, |t, cx| t.hover(*hovered, cx));
                    })
                    .on_mouse_down(MouseButton::Left, move |ev, _, cx| {
                        press.update(cx, |t, cx| {
                            t.begin_drag(&press_id, f32::from(ev.position.y), cx)
                        });
                    })
                    .on_scroll_wheel(move |ev, _, cx| {
                        wheel.update(cx, |t, cx| t.wheel(&wheel_id, ev, cx));
                    })
                    .child(div().relative().top(shift).child(shell)),
            )
        } else {
            slot.child(div().relative().top(shift).child(shell))
        };
        Some(slot.into_any_element())
    }
}

impl Render for Toaster {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = motion::now();
        if self.advance(now, cx) {
            self.sync_timer(cx);
        }
        self.relayout(now);
        if self.deck.items.is_empty() {
            return div().into_any_element();
        }

        // Paint order: oldest live first, the newest on top, leaving cards above everything.
        let live: Vec<SharedString> = self.deck.live().map(|i| i.id.clone()).collect();
        let leaving: Vec<SharedString> = self
            .deck
            .items
            .iter()
            .filter(|i| i.closing_at.is_some())
            .map(|i| i.id.clone())
            .collect();
        let vp = window.viewport_size();
        let mut cards: Vec<AnyElement> = Vec::with_capacity(self.deck.items.len());
        for (index, id) in live.iter().enumerate().rev() {
            cards.extend(self.render_card(id, Some(index), vp, window, cx));
        }
        for id in &leaving {
            // A card closed before it was ever laid out has no state: it simply goes.
            if !self.cards.contains_key(id) {
                self.cards.insert(
                    id.clone(),
                    CardState::new(Slot {
                        y: 0.0,
                        scale: 1.0,
                        opacity: 1.0,
                        visible: true,
                    }),
                );
            }
            cards.extend(self.render_card(id, None, vp, window, cx));
        }

        let drag_listener = matches!(self.gesture, Some((_, Gesture::Drag { .. }))).then(|| {
            let entity = cx.entity();
            canvas(
                |_, _, _| {},
                move |_, (), window, _| {
                    let moved = entity.clone();
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            moved.update(cx, |t, cx| t.update_drag(f32::from(ev.position.y), cx));
                        }
                    });
                    let up = entity;
                    window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture && ev.button == MouseButton::Left {
                            up.update(cx, |t, cx| t.end_gesture(cx));
                        }
                    });
                },
            )
            .absolute()
            .size_0()
        });

        let layer = div()
            .id("mk-toaster")
            .relative()
            .w(vp.width)
            .h(vp.height)
            .children(drag_listener)
            .children(cards);
        deferred(
            anchored()
                .position(point(px(0.0), px(0.0)))
                .anchor(Corner::TopLeft)
                .child(layer),
        )
        .with_priority(20)
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use gpui::{Entity, Modifiers, ScrollDelta, TestAppContext, TouchPhase, VisualTestContext};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{bounds_of, click_id, open_window};

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    // ---- pure deck -------------------------------------------------------------------------

    #[test]
    fn folded_deck_peeks_16_px_and_shrinks_5_percent_three_visible() {
        let slots = layout(5, false, &[48.0; 5]);
        assert_eq!(slots[0].y, 0.0);
        assert_eq!(slots[1].y, 16.0);
        assert!((slots[2].scale - 0.90).abs() < 1e-6);
        assert!(slots[2].visible && !slots[3].visible);
        assert_eq!(slots[3].opacity, 0.0);
        let open = layout(3, true, &[48.0, 60.0, 48.0]);
        assert_eq!(open[1].y, 56.0);
        assert_eq!(open[2].y, 124.0);
        assert!(open.iter().all(|s| s.scale == 1.0 && s.visible));
    }

    #[test]
    fn at_most_five_live_toasts_the_oldest_leaves() {
        let now = Instant::now();
        let mut deck = Deck::new();
        for i in 0..6 {
            deck.push(
                format!("t{i}").into(),
                Toast::new("x"),
                DEFAULT_DURATION,
                now,
                false,
            );
        }
        let live: Vec<_> = deck.live().map(|i| i.id.to_string()).collect();
        assert_eq!(live, ["t5", "t4", "t3", "t2", "t1"]);
        assert!(deck.items[0].closing_at.is_some(), "t0 is leaving");
        assert!(deck.advance(now + EXIT, false));
        assert_eq!(deck.items.len(), 5);
    }

    #[test]
    fn hover_pauses_timers_and_the_deck_folds_150_ms_after_leaving() {
        let t0 = Instant::now();
        let mut deck = Deck::new();
        deck.push("a".into(), Toast::new("a"), ms(1000), t0, false);
        deck.open(t0 + ms(400));
        assert!(deck.is_open());
        // Paused: nothing expires however long the pointer stays.
        assert!(!deck.advance(t0 + ms(5000), false));
        assert_eq!(deck.live().count(), 1);
        deck.leave(t0 + ms(5000));
        assert!(deck.is_open(), "still open during the 150 ms grace");
        assert_eq!(deck.next_deadline(), Some(t0 + ms(5150)));
        // Back over it inside the grace: stays open.
        deck.open(t0 + ms(5100));
        assert_eq!(deck.state, DeckState::Open);
        deck.leave(t0 + ms(5200));
        assert!(deck.advance(t0 + ms(5350), false));
        assert!(!deck.is_open());
        // 600 ms were left: it expires 600 ms after the fold.
        assert!(!deck.advance(t0 + ms(5949), false));
        assert!(deck.advance(t0 + ms(5950), false));
        assert_eq!(deck.live().count(), 0);
    }

    #[test]
    fn zero_duration_is_persistent_and_reduced_dismiss_removes_at_once() {
        let t0 = Instant::now();
        let mut deck = Deck::new();
        deck.push("p".into(), Toast::new("p"), Duration::ZERO, t0, false);
        assert_eq!(deck.next_deadline(), None);
        assert!(!deck.advance(t0 + Duration::from_secs(60), false));
        assert!(deck.dismiss("p", t0, true));
        assert!(deck.items.is_empty());
    }

    #[test]
    fn gesture_holds_the_timer_and_release_resumes_it() {
        let t0 = Instant::now();
        let mut deck = Deck::new();
        deck.push("g".into(), Toast::new("g"), ms(1000), t0, false);
        deck.hold("g", t0 + ms(200));
        assert!(!deck.advance(t0 + ms(3000), false));
        deck.release("g", t0 + ms(3000));
        assert_eq!(deck.next_deadline(), Some(t0 + ms(3800)));
    }

    #[test]
    fn letters_rise_one_by_one_after_the_delay() {
        let (rise, op) = letter_pose(0, ms(100));
        assert!((rise - CHARS_RISE).abs() < 1e-6 && op == 0.0);
        let (a, _) = letter_pose(0, ms(425));
        let (b, _) = letter_pose(5, ms(425));
        assert!(a < b, "earlier letters are higher");
        assert_eq!(letter_pose(3, letters_total(4)), (0.0, 1.0));
    }

    #[test]
    fn origin_travel_starts_at_the_origin_and_settles() {
        let origin = Origin {
            bounds: Bounds::new(point(px(40.0), px(400.0)), size(px(100.0), px(36.0))),
            color: None,
            radius: Some(18.0),
        };
        let rest = Bounds::new(point(px(300.0), px(16.0)), size(px(240.0), px(48.0)));
        let center = point(px(400.0), px(300.0));
        let p0 = morph_pose(&origin, rest, center, Duration::ZERO);
        assert_eq!(p0.rect.origin, point(px(-260.0), px(384.0)));
        assert_eq!(p0.rect.size, origin.bounds.size);
        assert!((p0.radius - 18.0).abs() < 1e-4);
        assert_eq!(p0.content_opacity, 0.0);
        let end = morph_pose(&origin, rest, center, MORPH_SAFETY);
        assert!(!end.running);
        assert_eq!(end.rect.size, rest.size);
        assert_eq!(end.rect.origin, point(px(0.0), px(0.0)));
    }

    // ---- views -----------------------------------------------------------------------------

    struct Host {
        toaster: Entity<Toaster>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.toaster.clone())
        }
    }

    fn open_toaster(cx: &mut TestAppContext) -> (Entity<Toaster>, &mut VisualTestContext) {
        let holder: Rc<RefCell<Option<Entity<Toaster>>>> = Rc::new(RefCell::new(None));
        let h = holder.clone();
        let (_host, vcx) = open_window(cx, move |_, cx| {
            let t = cx.new(|cx| Toaster::new(Theme::dark(), cx));
            *h.borrow_mut() = Some(t.clone());
            Host { toaster: t }
        });
        let toaster = holder.borrow().clone().expect("toaster");
        (toaster, vcx)
    }

    #[gpui::test]
    fn push_enters_from_the_top_centre_and_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (toaster, vcx) = open_toaster(cx);
        assert_idle(vcx);
        toaster.update(vcx, |t, cx| {
            t.push(Toast::new("Guardado").id("s").persistent(), cx)
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "the entrance animates");
        settle(vcx);
        assert_idle(vcx);
        let b = bounds_of(vcx, "toast-s").expect("toast");
        let vp = vcx.update(|w, _| w.viewport_size());
        assert!(
            (f32::from(b.top()) - EDGE).abs() <= 1.0,
            "16 px from the top: {b:?}"
        );
        let mid = f32::from(b.center().x) - f32::from(vp.width) / 2.0;
        assert!(mid.abs() <= 1.0, "centred: {b:?}");
    }

    #[gpui::test]
    fn swipe_up_48_px_dismisses_and_a_short_one_springs_back(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (toaster, vcx) = open_toaster(cx);
        toaster.update(vcx, |t, cx| {
            t.push(Toast::new("Desliza").id("d").persistent(), cx)
        });
        settle(vcx);
        let b = bounds_of(vcx, "toast-d").expect("toast");
        let start = point(b.left() + px(20.0), b.center().y);
        // Short: 30 px up, back in place.
        vcx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        vcx.simulate_mouse_move(
            start - point(px(0.0), px(30.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.simulate_mouse_up(
            start - point(px(0.0), px(30.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        settle(vcx);
        assert_eq!(toaster.read_with(vcx, |t, _| t.visible_ids().len()), 1);
        // Horizontal drags do nothing.
        vcx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        vcx.simulate_mouse_move(
            start + point(px(120.0), px(0.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.simulate_mouse_up(
            start + point(px(120.0), px(0.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        settle(vcx);
        assert_eq!(toaster.read_with(vcx, |t, _| t.visible_ids().len()), 1);
        // Long: 60 px up, gone.
        vcx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        vcx.simulate_mouse_move(
            start - point(px(0.0), px(60.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.simulate_mouse_up(
            start - point(px(0.0), px(60.0)),
            MouseButton::Left,
            Modifiers::none(),
        );
        settle(vcx);
        assert!(toaster.read_with(vcx, |t, _| t.is_empty()));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn wheel_80_px_dismisses(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (toaster, vcx) = open_toaster(cx);
        toaster.update(vcx, |t, cx| {
            t.push(Toast::new("Rueda").id("w").persistent(), cx)
        });
        settle(vcx);
        let b = bounds_of(vcx, "toast-w").expect("toast");
        vcx.simulate_mouse_move(b.center(), None, Modifiers::none());
        for _ in 0..3 {
            vcx.simulate_event(ScrollWheelEvent {
                position: b.center(),
                delta: ScrollDelta::Pixels(point(px(0.0), px(-30.0))),
                modifiers: Modifiers::none(),
                touch_phase: TouchPhase::Moved,
            });
        }
        // The wheel ends after 140 ms of quiet.
        advance(WHEEL_END);
        render_frame(vcx);
        settle(vcx);
        assert!(toaster.read_with(vcx, |t, _| t.is_empty()));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn hovering_spreads_the_deck_and_leaving_folds_it_after_150_ms(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (toaster, vcx) = open_toaster(cx);
        toaster.update(vcx, |t, cx| {
            t.push(Toast::info("Vieja").id("old"), cx);
            t.push(Toast::new("Nueva").id("new"), cx);
        });
        settle(vcx);
        let b_new = bounds_of(vcx, "toast-new").expect("new");
        let b_old = bounds_of(vcx, "toast-old").expect("old");
        assert!(b_old.size.width < b_new.size.width, "older is 5 % smaller");
        assert!(
            (f32::from(b_old.bottom()) - f32::from(b_new.bottom()) - 16.0
                + f32::from(b_new.size.height) * 0.0)
                .abs()
                <= 4.0,
            "older peeks about 16 px below: {b_new:?} {b_old:?}"
        );
        vcx.simulate_mouse_move(b_new.center(), None, Modifiers::none());
        render_frame(vcx);
        assert!(toaster.read_with(vcx, |t, _| t.is_expanded()));
        settle(vcx);
        let b_old_open = bounds_of(vcx, "toast-old").expect("old open");
        assert!(b_old_open.top() >= b_new.bottom() + px(GAP) - px(1.0));
        // Timers paused: 10 s later both are still there.
        advance(Duration::from_secs(10));
        render_frame(vcx);
        assert_eq!(toaster.read_with(vcx, |t, _| t.visible_ids().len()), 2);
        vcx.simulate_mouse_move(point(px(2.0), px(590.0)), None, Modifiers::none());
        render_frame(vcx);
        assert!(
            toaster.read_with(vcx, |t, _| t.is_expanded()),
            "150 ms grace"
        );
        advance(COLLAPSE_DELAY);
        render_frame(vcx);
        assert!(!toaster.read_with(vcx, |t, _| t.is_expanded()));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn action_runs_then_closes_and_close_button_dismisses(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (toaster, vcx) = open_toaster(cx);
        let hits = Rc::new(Cell::new(0));
        let h = hits.clone();
        toaster.update(vcx, |t, cx| {
            t.push(
                Toast::new("Archivado")
                    .id("a")
                    .persistent()
                    .action("Deshacer", move |_, _| h.set(h.get() + 1)),
                cx,
            );
        });
        render_frame(vcx);
        click_id(vcx, "toast-a-action");
        assert_eq!(hits.get(), 1);
        assert!(toaster.read_with(vcx, |t, _| t.is_empty()));
        toaster.update(vcx, |t, cx| {
            t.push(Toast::neutral("Cierra").id("c").persistent(), cx)
        });
        render_frame(vcx);
        click_id(vcx, "toast-c-dismiss");
        assert!(toaster.read_with(vcx, |t, _| t.is_empty()));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn origin_toast_grows_out_of_its_control_and_settles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (toaster, vcx) = open_toaster(cx);
        let origin = Bounds::new(point(px(40.0), px(400.0)), size(px(120.0), px(36.0)));
        toaster.update(vcx, |t, cx| {
            t.push(
                Toast::new("Copiado").id("o").persistent().origin(origin),
                cx,
            );
        });
        render_frame(vcx);
        render_frame(vcx);
        advance(ms(16));
        render_frame(vcx);
        let b = bounds_of(vcx, "toast-o").expect("shell");
        assert!(b.top() > px(200.0), "starts near its control: {b:?}");
        settle(vcx);
        assert_idle(vcx);
        let b = bounds_of(vcx, "toast-o").expect("shell");
        assert!(
            (f32::from(b.top()) - EDGE).abs() <= 1.0,
            "lands in the deck: {b:?}"
        );
    }

    #[gpui::test]
    fn reduced_motion_appears_and_leaves_without_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (toaster, vcx) = open_toaster(cx);
        let probe = FrameProbe::start();
        toaster.update(vcx, |t, cx| {
            t.push(Toast::error("Falló").id("e").persistent(), cx)
        });
        render_frame(vcx);
        render_frame(vcx);
        probe.assert_none("reduced push");
        toaster.update(vcx, |t, cx| t.dismiss("e", cx));
        render_frame(vcx);
        assert!(toaster.read_with(vcx, |t, _| t.is_empty()));
        assert_idle(vcx);
    }

    struct StaticCards;

    impl Render for StaticCards {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let root = div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(12.0))
                .p(px(16.0))
                .child(Toast::card(&t, &Toast::new("Enlace copiado")))
                .child(Toast::card(&t, &Toast::neutral("Sin icono")))
                .child(Toast::card(
                    &t,
                    &Toast::error("No se pudo publicar").action("Reintentar", |_, _| {}),
                ))
                .child(Toast::card(
                    &t,
                    &Toast::info("Actualización").description("Se instalará al reiniciar."),
                ));
            mark(root, BoxKind::Region, "root", false)
        }
    }

    #[gpui::test]
    fn static_cards_pass_layout_audit(cx: &mut TestAppContext) {
        let (_h, vcx) = open_window(cx, |_, _| StaticCards);
        let frame = measure(vcx, 600.0, 560.0);
        let mut bad = Vec::new();
        let at = |what: &str| what.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "{bad:?}");
    }
}
