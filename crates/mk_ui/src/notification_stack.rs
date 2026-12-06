//! `NotificationStack`: an isolated local notification deck (web `components/notification-stack`).
//!
//! It is deliberately *not* the global toast deck ([`crate::toast`] / [`crate::toast_manager`]): a
//! stack lives inline in a page or panel, holds its own items, and several stacks can coexist.
//!
//! # Behaviour (web parity, `notification-stack/{engine.ts,notification-stack.css}`)
//!
//! - **Deck**: the newest card is the front. Older cards peek below it (or above/sideways with
//!   [`NotificationDirection`]), each `max(.84, 1 - i * .045)` the size of the front
//!   (`engine.ts:141`), moving 12 px per layer (`18 px` while the pointer invites the click,
//!   `:127`).
//! - **Open**: clicking a closed deck with more than one card, or its disclosure button, fans the
//!   cards out one by one; the height follows the content (`engine.ts:147`, 0.4 s `SIGNATURE`).
//!   Toggling again folds it.
//! - **Enter**: a pushed card pops in (scale `.7 -> 1`, `POP`, 0.35 s — the web's
//!   `blurIn(card, { from: 'pop', duration: .35 })`, `engine.ts:230`, `motion/micro.ts:53-60`);
//!   the blur is replaced by an opacity that enters on `e²`.
//! - **Exit**: dismiss removes the card from the model at once and floats it 18 px with
//!   `scale .94` and an `e²` fade in 0.23 s (`engine.ts:181`).
//! - **Timers**: 6 s by default (`:104`), `Duration::ZERO` keeps a card until dismissed; hovering
//!   the deck pauses every countdown and spreads the peeks (`:127`), and so does keyboard focus on
//!   any of its controls (`paused = hovered || focused || disabled`, `:96`, `:251-252`); leaving
//!   resumes with the remaining time. Nothing polls: one one-shot timer is rearmed for the next deadline.
//! - Covered cards are not interactive until the deck is open (the web's `inert`).
//!
//! # Differences from the web
//!
//! GPUI has no element `transform` or filter: the scale is a size change (the card shrinks around
//! its top centre and the content of a peek is hidden anyway), the exit float is a `y` offset, and
//! the web's blur is carried by opacity (`docs/teoria-de-diseno.md` §8.3). The side direction does
//! not scroll-snap (the strip just lays out and can overflow); `document.visibilitychange` has no
//! desktop equivalent.
//!
//! ```ignore
//! let stack = cx.new(|_| {
//!     NotificationStack::new(theme).items([
//!         NotificationItem::new("saved", "Cambios guardados").tone(NotificationTone::Success),
//!         NotificationItem::new("review", "Versión lista")
//!             .action("Revisar", |cx| { /* open */ }),
//!     ])
//! });
//! stack.update(cx, |s, cx| s.push(NotificationItem::new("sync", "Sincronizando"), cx));
//! ```

use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, BoxShadow, Context, ElementId, FontWeight, Hsla, IntoElement, Pixels, Render,
    SharedString, Size, Styled, Window, canvas, div, point, prelude::*, px,
};
use mk_icons::{Icon, Rotation, icon_rotated};
use mk_theme::{Theme, motion::ease, rgb};

use crate::focus;
use crate::motion::{self, RollAlign, RollingText, Tween};
use crate::press_wiring::{ButtonRoot, Press};

// ---------------------------------------------------------------------------------------------
// Web measurements (`notification-stack/{engine.ts,notification-stack.css}`)

/// Fan-out/deck transition of a card (`engine.ts:141`, 0.45 s `SWATCH`).
pub const STACK_TRANSITION: Duration = Duration::from_millis(450);
/// Deck height transition (`engine.ts:147`, 0.4 s `SIGNATURE`).
pub const STACK_HEIGHT: Duration = Duration::from_millis(400);
/// Exit float (`engine.ts:181`, 0.23 s `CLOSE`).
pub const STACK_EXIT: Duration = Duration::from_millis(230);
/// Enter pop (`blurIn(card, { from: 'pop', duration: .35 })`, `engine.ts:230`; `blurIn` keeps the
/// given duration over its 0.3 s default, `motion/micro.ts:59`, with `EASE.pop`).
pub const STACK_ENTER: Duration = Duration::from_millis(350);
/// Default auto-dismiss delay (`engine.ts:104`).
pub const STACK_AUTO_DISMISS: Duration = Duration::from_millis(6000);
/// Minimum height of a card (`notification-stack.css`, `min-height: 100px`).
pub const STACK_MIN_HEIGHT: f32 = 100.0;
/// Smallest scale of a buried card (`engine.ts:141`).
pub const STACK_MIN_SCALE: f32 = 0.84;
/// Scale lost per buried layer (`engine.ts:141`).
pub const STACK_SCALE_STEP: f32 = 0.045;
/// Peek of a resting deck (`engine.ts:127`).
pub const STACK_PEEK: f32 = 12.0;
/// Peek while the pointer is over the closed deck (`engine.ts:127`).
pub const STACK_PEEK_INVITING: f32 = 18.0;
/// Gap between open cards (`engine.ts:151`).
pub const STACK_GAP: f32 = 8.0;
/// Gap between open cards of the sideways strip (`engine.ts:151`).
pub const STACK_SIDE_GAP: f32 = 12.0;
/// Card radius (`notification-stack.css`).
pub const STACK_CARD_RADIUS: f32 = 24.0;
/// Exit distance (`engine.ts:181`).
pub const STACK_EXIT_DISTANCE: f32 = 18.0;
/// Scale the card leaves with (`engine.ts:181`).
pub const STACK_EXIT_SCALE: f32 = 0.94;
/// Scale the card enters from (`blurIn pop`).
pub const STACK_ENTER_SCALE: f32 = 0.7;
/// Default width of the stack (`notification-stack.css`, `min(100%, 400px)`).
pub const STACK_WIDTH: f32 = 400.0;

// ---------------------------------------------------------------------------------------------
// Payload

/// Tone of a [`NotificationItem`] (`NotificationStackItem.tone`). `Neutral` is the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotificationTone {
    #[default]
    Neutral,
    Success,
    Error,
    Info,
}

impl NotificationTone {
    /// The glyph the web writes in the marker (`engine.ts:163`).
    fn mark(self) -> &'static str {
        match self {
            NotificationTone::Success => "✓",
            NotificationTone::Error => "!",
            NotificationTone::Neutral | NotificationTone::Info => "↗",
        }
    }
}

/// Callback of an item action (the web `action.onClick`).
pub type NotificationActionFn = Rc<dyn Fn(&mut App) + 'static>;

/// An action button inside a card; pressing it runs [`on_click`](Self::on_click) and dismisses.
#[derive(Clone)]
pub struct NotificationAction {
    pub label: SharedString,
    pub on_click: Option<NotificationActionFn>,
}

impl NotificationAction {
    /// An action that only shows its label (the host listens to [`NotificationStack::on_action`]).
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            on_click: None,
        }
    }

    /// An action that also runs a callback.
    pub fn on_click(mut self, f: impl Fn(&mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

/// One card of a [`NotificationStack`] (`NotificationStackItem`).
#[derive(Clone)]
pub struct NotificationItem {
    /// Unique id; pushing an existing one is ignored (`engine.ts:257`).
    pub id: SharedString,
    pub title: SharedString,
    pub description: Option<SharedString>,
    pub tone: NotificationTone,
    /// `Duration::ZERO` keeps the card until dismissed.
    pub duration: Option<Duration>,
    pub dismissible: bool,
    pub action: Option<NotificationAction>,
}

impl NotificationItem {
    /// A dismissible, neutral card that uses the stack's default duration.
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: None,
            tone: NotificationTone::Neutral,
            duration: None,
            dismissible: true,
            action: None,
        }
    }

    /// Secondary line under the title.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Marker and fill of the card.
    pub fn tone(mut self, tone: NotificationTone) -> Self {
        self.tone = tone;
        self
    }

    /// Time on screen (zero keeps the card).
    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = Some(duration);
        self
    }

    /// Keeps the card until dismissed (`duration: 0` in the web).
    pub fn persistent(mut self) -> Self {
        self.duration = Some(Duration::ZERO);
        self
    }

    /// Hides the close button (`dismissible: false`).
    pub fn dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }

    /// Shows an action button.
    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        f: impl Fn(&mut App) + 'static,
    ) -> Self {
        self.action = Some(NotificationAction::new(label).on_click(f));
        self
    }

    /// Shows an action button without an item callback.
    pub fn action_only(mut self, label: impl Into<SharedString>) -> Self {
        self.action = Some(NotificationAction::new(label));
        self
    }
}

/// Where the deck opens (`NotificationStackDirection`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotificationDirection {
    /// Below the front card. The default.
    #[default]
    Down,
    /// Above the front card, resting on the deck's floor.
    Up,
    /// Into a sideways strip.
    Side,
}

/// Text of the disclosure and empty state (`labels` in the web options).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationLabels {
    pub expand: SharedString,
    pub collapse: SharedString,
    pub dismiss: SharedString,
    pub empty: SharedString,
}

impl Default for NotificationLabels {
    fn default() -> Self {
        Self {
            expand: SharedString::new_static("Ver todas"),
            collapse: SharedString::new_static("Recoger"),
            dismiss: SharedString::new_static("Cerrar"),
            empty: SharedString::new_static("Todo al día. No hay notificaciones."),
        }
    }
}

/// Callback of [`NotificationStack::on_dismiss`] / [`NotificationStack::on_action`].
pub type NotificationIdFn = Rc<dyn Fn(&str, &mut App) + 'static>;
/// Callback of [`NotificationStack::on_expanded_change`].
pub type NotificationExpandedFn = Rc<dyn Fn(bool, &mut App) + 'static>;

// ---------------------------------------------------------------------------------------------
// Pure deck layout

/// The scale of the card at display `index` (0 = front): `max(.84, 1 - index * .045)`
/// (`engine.ts:141`).
pub fn stack_scale(index: usize) -> f32 {
    (1.0 - index as f32 * STACK_SCALE_STEP).max(STACK_MIN_SCALE)
}

/// The peek between layers: 12 px, or 18 px while the pointer invites opening the closed deck
/// (`engine.ts:127`).
pub fn stack_peek(inviting: bool, expanded: bool) -> f32 {
    if inviting && !expanded {
        STACK_PEEK_INVITING
    } else {
        STACK_PEEK
    }
}

/// Where one card rests in the deck.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StackSlot {
    /// Horizontal offset (only the sideways strip uses it).
    pub x: f32,
    /// Vertical offset from the top (or from the bottom, for [`NotificationDirection::Up`]).
    pub y: f32,
    pub scale: f32,
    pub opacity: f32,
}

impl StackSlot {
    pub const REST: Self = Self {
        x: 0.0,
        y: 0.0,
        scale: 1.0,
        opacity: 1.0,
    };
}

/// The slots of a deck (front first) and its height, from the cards' natural heights and widths
/// (`engine.ts:132-153`). Only the first three cards are drawn when closed.
pub struct StackLayout {
    pub slots: Vec<StackSlot>,
    pub height: f32,
}

/// Computes [`StackLayout`] exactly like the web `layout()` (`engine.ts:132-153`): front at index 0
/// (the caller passes heights newest first), `inviting` spreads the peeks.
pub fn stack_layout(
    expanded: bool,
    direction: NotificationDirection,
    heights: &[f32],
    widths: &[f32],
    inviting: bool,
) -> StackLayout {
    let count = heights.len();
    let peek = stack_peek(inviting, expanded);
    let mut slots = Vec::with_capacity(count);
    let mut offset = 0.0_f32;
    let mut tallest: f32 = 0.0;
    for (index, height) in heights.iter().copied().enumerate() {
        let mut x = 0.0_f32;
        let mut y = 0.0_f32;
        if expanded {
            match direction {
                NotificationDirection::Side => {
                    x = offset;
                    offset += widths.get(index).copied().unwrap_or(340.0) + STACK_SIDE_GAP;
                }
                NotificationDirection::Up => {
                    y = -offset;
                    offset += height + STACK_GAP;
                }
                NotificationDirection::Down => {
                    y = offset;
                    offset += height + STACK_GAP;
                }
            }
        } else if direction == NotificationDirection::Side {
            x = index.min(3) as f32 * peek;
        } else {
            let sign = if direction == NotificationDirection::Up {
                -1.0
            } else {
                1.0
            };
            y = sign * index.min(3) as f32 * peek;
        }
        tallest = tallest.max(height);
        slots.push(StackSlot {
            x,
            y,
            scale: if expanded { 1.0 } else { stack_scale(index) },
            opacity: if expanded || index < 3 { 1.0 } else { 0.0 },
        });
    }
    let front = heights.first().copied().unwrap_or(STACK_MIN_HEIGHT);
    let height = if count == 0 {
        0.0
    } else if direction == NotificationDirection::Side {
        if expanded { tallest } else { front }
    } else if expanded {
        (offset - STACK_GAP).max(0.0)
    } else {
        front + count.saturating_sub(1).min(2) as f32 * peek
    };
    StackLayout { slots, height }
}

// ---------------------------------------------------------------------------------------------
// Entity

#[derive(Clone, Copy)]
enum LayoutMotion {
    Expand,
    Collapse,
}

struct StackEntry {
    item: NotificationItem,
    y: Tween<f32>,
    scale: Tween<f32>,
    opacity: Tween<f32>,
    slot: StackSlot,
    size: Option<Size<Pixels>>,
    enter_at: Option<Instant>,
    /// `None` is a persistent card (or a zero duration).
    remaining: Option<Duration>,
    /// When the current countdown run started (`None` while paused or persistent).
    started_at: Option<Instant>,
}

impl StackEntry {
    fn new(
        item: NotificationItem,
        remaining: Option<Duration>,
        now: Instant,
        paused: bool,
    ) -> Self {
        Self {
            item,
            y: Tween::new(0.0),
            scale: Tween::new(1.0),
            opacity: Tween::new(1.0),
            slot: StackSlot::REST,
            size: None,
            enter_at: (!motion::reduced_motion()).then_some(now),
            started_at: if remaining.is_some() && !paused {
                Some(now)
            } else {
                None
            },
            remaining,
        }
    }

    fn pause(&mut self, now: Instant) {
        if let Some(started) = self.started_at.take()
            && let Some(remaining) = &mut self.remaining
        {
            *remaining = remaining.saturating_sub(now.saturating_duration_since(started));
        }
    }

    fn resume(&mut self, now: Instant) {
        if self.started_at.is_none() && self.remaining.is_some() {
            self.started_at = Some(now);
        }
    }

    fn deadline(&self) -> Option<Instant> {
        self.started_at
            .zip(self.remaining)
            .map(|(started, remaining)| started + remaining)
    }
}

struct LeavingCard {
    item: NotificationItem,
    from_y: f32,
    from_scale: f32,
    size: Option<Size<Pixels>>,
    started_at: Instant,
}

static NEXT_STACK: AtomicU64 = AtomicU64::new(0);

/// The local notification deck entity. Create it with [`NotificationStack::new`], keep it in the
/// view and [`push`](Self::push) items into it; it renders itself (`cx.new(|_| ...)`).
pub struct NotificationStack {
    id: SharedString,
    theme: Theme,
    width: f32,
    items: Vec<StackEntry>,
    leaving: Vec<LeavingCard>,
    expanded: bool,
    direction: NotificationDirection,
    default_duration: Duration,
    disabled: bool,
    label: SharedString,
    labels: NotificationLabels,
    on_dismiss: Option<NotificationIdFn>,
    on_action: Option<NotificationIdFn>,
    on_expanded_change: Option<NotificationExpandedFn>,
    hovered: bool,
    /// Keyboard focus is on one of the stack's controls (`focusin`/`focusout`, `engine.ts:251-252`).
    focused: bool,
    count_roll: RollingText,
    toggle_text: SharedString,
    toggle_label_at: Option<Instant>,
    deck_height: Tween<f32>,
    timer_gen: u64,
    scheduled: Option<Instant>,
}

impl NotificationStack {
    /// An empty, collapsed deck at 400 px wide with 6 s per card.
    pub fn new(theme: Theme) -> Self {
        let id = SharedString::from(format!(
            "notification-stack-{}",
            NEXT_STACK.fetch_add(1, Ordering::Relaxed)
        ));
        Self {
            id,
            theme,
            width: STACK_WIDTH,
            items: Vec::new(),
            leaving: Vec::new(),
            expanded: false,
            direction: NotificationDirection::Down,
            default_duration: STACK_AUTO_DISMISS,
            disabled: false,
            label: SharedString::new_static("Notificaciones"),
            labels: NotificationLabels::default(),
            on_dismiss: None,
            on_action: None,
            on_expanded_change: None,
            hovered: false,
            focused: false,
            count_roll: count_roller(&theme, "0"),
            toggle_text: NotificationLabels::default().expand,
            toggle_label_at: None,
            deck_height: Tween::new(0.0),
            timer_gen: 0,
            scheduled: None,
        }
    }

    /// A stable id for the debug selectors (`"{id}-toggle"`, `"{id}-{item}-dismiss"`).
    pub fn id(mut self, id: impl Into<SharedString>) -> Self {
        self.id = id.into();
        self
    }

    /// Width of the deck (default [`STACK_WIDTH`]).
    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(0.0);
        self
    }

    /// Starts with these items (oldest first).
    pub fn items<I: IntoIterator<Item = NotificationItem>>(mut self, items: I) -> Self {
        let now = motion::now();
        for item in items {
            self.insert(item, now);
        }
        self
    }

    /// Starts open.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    /// Starting [`NotificationDirection`].
    pub fn direction(mut self, direction: NotificationDirection) -> Self {
        self.direction = direction;
        self
    }

    /// Default time on screen (default 6 s; zero keeps cards).
    pub fn duration(mut self, duration: Duration) -> Self {
        self.default_duration = duration;
        self
    }

    /// Disabled decks pause and make their controls inert.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Accessible name of the region (`aria-label` in the web, default "Notificaciones").
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    /// Labels of the disclosure, the close button and the empty state.
    pub fn labels(mut self, labels: NotificationLabels) -> Self {
        self.toggle_text = if self.expanded {
            labels.collapse.clone()
        } else {
            labels.expand.clone()
        };
        self.labels = labels;
        self
    }

    /// Called with the id of every dismissed card.
    pub fn on_dismiss(mut self, f: impl Fn(&str, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(f));
        self
    }

    /// Called with the id of the card whose action ran.
    pub fn on_action(mut self, f: impl Fn(&str, &mut App) + 'static) -> Self {
        self.on_action = Some(Rc::new(f));
        self
    }

    /// Called when the deck opens or folds.
    pub fn on_expanded_change(mut self, f: impl Fn(bool, &mut App) + 'static) -> Self {
        self.on_expanded_change = Some(Rc::new(f));
        self
    }

    /// Current cards, oldest first.
    pub fn items_snapshot(&self) -> Vec<NotificationItem> {
        self.items.iter().map(|e| e.item.clone()).collect()
    }

    /// Number of live cards (not counting the ones still leaving).
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// No live cards.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Whether the deck is open.
    pub fn is_expanded(&self) -> bool {
        self.expanded
    }

    /// Accessible name of the region (`aria-label` in the web).
    pub fn accessible_label(&self) -> &SharedString {
        &self.label
    }

    /// The event id of the disclosure button.
    pub fn toggle_id(&self) -> String {
        format!("{}-toggle", self.id)
    }

    /// Changes the theme (recreates the count row with the new colours and font).
    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        if self.theme == theme {
            return;
        }
        self.theme = theme;
        let text = self.count_roll.text().to_string();
        self.count_roll = count_roller(&theme, &text);
        cx.notify();
    }

    /// Changes the direction of the open strip.
    pub fn set_direction(&mut self, direction: NotificationDirection, cx: &mut Context<Self>) {
        if self.direction == direction {
            return;
        }
        self.direction = direction;
        let now = motion::now();
        self.relayout(None, now);
        cx.notify();
    }

    /// Changes the default duration of new cards.
    pub fn set_default_duration(&mut self, duration: Duration, cx: &mut Context<Self>) {
        self.default_duration = duration;
        cx.notify();
    }

    /// Enables or disables the deck; a disabled deck pauses its countdowns.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled == disabled {
            return;
        }
        let was = self.paused();
        self.disabled = disabled;
        self.sync_pause(was, cx);
        cx.notify();
    }

    /// Replaces the cards, keeping the remaining lifetime of the matching ids and dropping the
    /// rest without an exit (the web `setOptions({ items })`, `engine.ts:288-309`).
    pub fn set_items<I: IntoIterator<Item = NotificationItem>>(
        &mut self,
        items: I,
        cx: &mut Context<Self>,
    ) {
        let now = motion::now();
        let mut next = Vec::new();
        for item in items {
            if let Some(pos) = self.items.iter().position(|e| e.item.id == item.id) {
                let mut entry = self.items.remove(pos);
                entry.item = item;
                entry.size = None;
                next.push(entry);
            } else {
                let remaining = self.duration_for(&item);
                next.push(StackEntry::new(item, remaining, now, self.paused()));
            }
        }
        self.items = next;
        self.relayout(None, now);
        self.ensure_timer(cx);
        cx.notify();
    }

    /// Adds a card; a duplicate or empty id is ignored.
    pub fn push(&mut self, item: NotificationItem, cx: &mut Context<Self>) {
        if item.id.is_empty() || self.items.iter().any(|e| e.item.id == item.id) {
            return;
        }
        let now = motion::now();
        self.insert(item, now);
        self.relayout(None, now);
        self.ensure_timer(cx);
        cx.notify();
    }

    /// Dismisses `id` with its exit animation; calls [`on_dismiss`](Self::on_dismiss).
    pub fn dismiss(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let now = motion::now();
        if !self.finish_dismiss(id, now) {
            return false;
        }
        self.fire_dismiss(id, cx);
        self.ensure_timer(cx);
        cx.notify();
        true
    }

    /// Dismisses every card with its exit animation.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        let now = motion::now();
        let ids: Vec<SharedString> = self.items.iter().map(|e| e.item.id.clone()).collect();
        let mut changed = false;
        for id in ids {
            if self.finish_dismiss(&id, now) {
                self.fire_dismiss(&id, cx);
                changed = true;
            }
        }
        if changed {
            self.ensure_timer(cx);
            cx.notify();
        }
    }

    /// Opens the deck.
    pub fn expand(&mut self, cx: &mut Context<Self>) {
        self.set_expanded(true, cx);
    }

    /// Folds the deck.
    pub fn collapse(&mut self, cx: &mut Context<Self>) {
        self.set_expanded(false, cx);
    }

    /// Flips the deck.
    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        self.set_expanded(!self.expanded, cx);
    }

    /// Sets the open state; calls [`on_expanded_change`](Self::on_expanded_change).
    pub fn set_expanded(&mut self, expanded: bool, cx: &mut Context<Self>) {
        if self.expanded == expanded {
            return;
        }
        self.expanded = expanded;
        let now = motion::now();
        let motion = if expanded {
            LayoutMotion::Expand
        } else {
            LayoutMotion::Collapse
        };
        self.relayout(Some(motion), now);
        if let Some(callback) = self.on_expanded_change.clone() {
            callback(expanded, cx);
        }
        cx.notify();
    }

    // -- model ---------------------------------------------------------------------------------

    /// `paused = hovered || focused || disabled` (`engine.ts:96`).
    fn paused(&self) -> bool {
        self.hovered || self.focused || self.disabled
    }

    fn duration_for(&self, item: &NotificationItem) -> Option<Duration> {
        let duration = item.duration.unwrap_or(self.default_duration);
        (!duration.is_zero()).then_some(duration)
    }

    fn insert(&mut self, item: NotificationItem, now: Instant) {
        let remaining = self.duration_for(&item);
        self.items
            .push(StackEntry::new(item, remaining, now, self.paused()));
    }

    fn front_height(&self) -> f32 {
        self.items
            .last()
            .and_then(|entry| entry.size)
            .map_or(STACK_MIN_HEIGHT, |size| f32::from(size.height))
    }

    fn card_width(&self) -> f32 {
        if self.direction == NotificationDirection::Side {
            (self.width * 0.86_f32).min(340.0)
        } else {
            self.width
        }
    }

    fn card_shadow(&self) -> Vec<BoxShadow> {
        let base: Hsla = rgb(self.theme.mk_roles().shadow_color).into();
        vec![BoxShadow {
            color: Hsla { a: 0.32, ..base },
            offset: point(px(0.0), px(12.0)),
            blur_radius: px(24.0),
            spread_radius: px(-20.0),
        }]
    }

    fn retarget(tween: &mut Tween<f32>, target: f32, at: Instant) {
        if (tween.target() - target).abs() <= 0.01 {
            return;
        }
        if motion::reduced_motion() {
            tween.set(target);
        } else {
            tween.to_at(target, STACK_TRANSITION, ease::SWATCH, at);
        }
    }

    fn relayout(&mut self, motion: Option<LayoutMotion>, now: Instant) {
        let heights: Vec<f32> = self
            .items
            .iter()
            .rev()
            .map(|entry| {
                entry
                    .size
                    .map_or(STACK_MIN_HEIGHT, |size| f32::from(size.height))
            })
            .collect();
        let widths = vec![self.card_width(); heights.len()];
        let layout = stack_layout(
            self.expanded,
            self.direction,
            &heights,
            &widths,
            self.hovered,
        );
        let total = self.items.len();
        for (index, (entry, slot)) in self
            .items
            .iter_mut()
            .rev()
            .zip(layout.slots.iter())
            .enumerate()
        {
            entry.slot = *slot;
            let delay = match motion {
                Some(LayoutMotion::Expand) => index as f32 * 0.05,
                Some(LayoutMotion::Collapse) => {
                    total.saturating_sub(1).saturating_sub(index) as f32 * 0.03
                }
                None => 0.0,
            };
            let at = now + Duration::from_secs_f32(delay);
            Self::retarget(&mut entry.y, slot.y, at);
            Self::retarget(&mut entry.scale, slot.scale, at);
            Self::retarget(&mut entry.opacity, slot.opacity, at);
        }
        let height_target = layout.height;
        if (self.deck_height.target() - height_target).abs() > 0.5 {
            if motion::reduced_motion() {
                self.deck_height.set(height_target);
            } else {
                self.deck_height
                    .to_at(height_target, STACK_HEIGHT, ease::SIGNATURE, now);
            }
        }
        self.count_roll.set(total.to_string());
        let label = if self.expanded {
            self.labels.collapse.clone()
        } else {
            self.labels.expand.clone()
        };
        if self.toggle_text != label {
            self.toggle_text = label;
            if motion.is_some() {
                self.toggle_label_at = Some(now);
            }
        }
    }

    fn finish_dismiss(&mut self, id: &str, now: Instant) -> bool {
        if self.disabled {
            return false;
        }
        let Some(position) = self.items.iter().position(|e| e.item.id.as_ref() == id) else {
            return false;
        };
        let entry = self.items.remove(position);
        if !motion::reduced_motion() {
            self.leaving.push(LeavingCard {
                item: entry.item,
                from_y: entry.y.value_at(now),
                from_scale: entry.scale.value_at(now),
                size: entry.size,
                started_at: now,
            });
        }
        self.relayout(None, now);
        true
    }

    fn fire_dismiss(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(callback) = self.on_dismiss.clone() {
            callback(id, cx);
        }
    }

    fn trigger_action(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        let action = self
            .items
            .iter()
            .find(|e| e.item.id.as_ref() == id)
            .and_then(|e| e.item.action.clone());
        if let Some(action) = action
            && let Some(callback) = action.on_click
        {
            callback(cx);
        }
        if let Some(callback) = self.on_action.clone() {
            callback(id, cx);
        }
        self.dismiss(id, cx);
    }

    fn set_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.hovered == hovered {
            return;
        }
        let was = self.paused();
        self.hovered = hovered;
        // The peeks spread on hover even when the countdowns were already paused (`engine.ts:127`).
        self.relayout(None, motion::now());
        self.sync_pause(was, cx);
        cx.notify();
    }

    fn set_focused(&mut self, focused: bool, cx: &mut Context<Self>) {
        if self.focused == focused {
            return;
        }
        let was = self.paused();
        self.focused = focused;
        self.sync_pause(was, cx);
    }

    /// Pauses or resumes every countdown when [`Self::paused`] flips (`syncTimers`, `engine.ts:102`).
    fn sync_pause(&mut self, was: bool, cx: &mut Context<Self>) {
        let paused = self.paused();
        if paused == was {
            return;
        }
        let now = motion::now();
        for entry in &mut self.items {
            if paused {
                entry.pause(now);
            } else {
                entry.resume(now);
            }
        }
        self.ensure_timer(cx);
        cx.notify();
    }

    /// Whether keyboard focus is on the disclosure or on a card's action / dismiss button (the web's
    /// `focusin` / `focusout` on the root, `engine.ts:251-252`).
    fn focus_within(&self, window: &mut Window, cx: &mut App) -> bool {
        let mut ids = vec![format!("{}-toggle", self.id)];
        for entry in &self.items {
            if entry.item.action.is_some() {
                ids.push(format!("{}-{}-action", self.id, entry.item.id));
            }
            if entry.item.dismissible {
                ids.push(format!("{}-{}-dismiss", self.id, entry.item.id));
            }
        }
        ids.into_iter().any(|id| {
            focus::handle(window, cx, &ElementId::from(SharedString::from(id))).is_focused(window)
        })
    }

    fn due_ids(&self, now: Instant) -> Vec<SharedString> {
        self.items
            .iter()
            .filter(|entry| entry.deadline().is_some_and(|deadline| deadline <= now))
            .map(|entry| entry.item.id.clone())
            .collect()
    }

    fn advance(&mut self, now: Instant, cx: &mut Context<Self>) -> bool {
        let due = self.due_ids(now);
        let mut changed = false;
        for id in due {
            if self.finish_dismiss(&id, now) {
                self.fire_dismiss(&id, cx);
                changed = true;
            }
        }
        if changed {
            self.ensure_timer(cx);
            cx.notify();
        }
        changed
    }

    fn next_deadline(&self) -> Option<Instant> {
        self.items.iter().filter_map(StackEntry::deadline).min()
    }

    /// One one-shot timer for the next deadline; nothing is polled.
    fn ensure_timer(&mut self, cx: &mut Context<Self>) {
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
            let _ = this.update(cx, |stack, cx| {
                if stack.timer_gen != generation {
                    return;
                }
                stack.scheduled = None;
                stack.advance(motion::now(), cx);
                stack.ensure_timer(cx);
            });
        })
        .detach();
    }

    // -- render helpers ------------------------------------------------------------------------

    fn chevron_rotation(&self) -> Rotation {
        match (self.direction, self.expanded) {
            (NotificationDirection::Down, false) | (NotificationDirection::Up, true) => {
                Rotation::None
            }
            (NotificationDirection::Down, true) | (NotificationDirection::Up, false) => {
                Rotation::Deg180
            }
            (NotificationDirection::Side, false) => Rotation::Deg270,
            (NotificationDirection::Side, true) => Rotation::Deg90,
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one card: theme, item, state, labels and the three callbacks"
    )]
    fn card_content(
        stack_id: &SharedString,
        theme: &Theme,
        item: &NotificationItem,
        interactive: bool,
        disabled: bool,
        labels: &NotificationLabels,
        entity: &gpui::Entity<NotificationStack>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let c = theme.colors;
        let (mark_bg, mark_fg) = match item.tone {
            NotificationTone::Success => (theme.selected_fill(), theme.on_selected()),
            NotificationTone::Error => (motion::lerp(c.surface_2, c.error, 0.12), c.error),
            NotificationTone::Neutral | NotificationTone::Info => (c.surface_3, c.text),
        };
        let mark = div()
            .flex_none()
            .size(px(32.0))
            .rounded(px(12.0))
            .bg(mark_bg)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(16.0))
            .text_color(mark_fg)
            .child(item.tone.mark());

        let title = div()
            .flex_none()
            .text_size(px(14.0))
            .font_weight(FontWeight::SEMIBOLD)
            .line_height(px(19.6))
            .child(item.title.clone());
        let mut body = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(title)
            .when_some(item.description.clone(), |d, description| {
                d.child(
                    div()
                        .mt(px(4.0))
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(c.muted)
                        .child(description),
                )
            });

        if let Some(action) = &item.action {
            let id = ElementId::from(SharedString::from(format!("{stack_id}-{}-action", item.id)));
            let focus = interactive.then(|| focus::handle(window, cx, &id));
            let press = Press::new(window, cx, &id, interactive);
            let squashing = press.squashing();
            let entity = entity.clone();
            let card_id = item.id.clone();
            let button = div()
                .id(id.clone())
                .when(squashing.is_some(), |d| d.size_full())
                .mt(px(10.0))
                .min_h(px(32.0))
                .px(px(12.0))
                .py(px(6.0))
                .rounded_full()
                .bg(c.surface_3)
                .flex()
                .items_center()
                .justify_center()
                .whitespace_nowrap()
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if disabled { c.muted } else { c.text })
                .when(interactive, |d| {
                    d.cursor_pointer()
                        .hover(move |s| s.bg(c.surface_4))
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            let card_id = card_id.clone();
                            entity.update(cx, |stack, cx| stack.trigger_action(&card_id, cx));
                        })
                })
                .child(action.label.clone());
            body = body.child(div().flex_none().child(press.finish(
                button,
                ButtonRoot {
                    id: &id,
                    focus,
                    ring_radius: 32.0,
                    ring_color: theme.focus_ring(),
                },
                window,
            )));
        }

        let dismiss = item.dismissible.then(|| {
            let id = ElementId::from(SharedString::from(format!(
                "{stack_id}-{}-dismiss",
                item.id
            )));
            let focus = interactive.then(|| focus::handle(window, cx, &id));
            let press = Press::new(window, cx, &id, interactive);
            let squashing = press.squashing();
            let entity = entity.clone();
            let card_id = item.id.clone();
            let tooltip = format!("{}: {}", labels.dismiss, item.title);
            let tooltip_theme = *theme;
            let button = div()
                .id(id.clone())
                .when(squashing.is_some(), |d| d.size_full())
                .flex_none()
                .size(px(32.0))
                .mt(px(-6.0))
                .mr(px(-6.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(20.0))
                .line_height(px(20.0))
                .text_color(if disabled { c.muted } else { c.text })
                .when(interactive, |d| {
                    d.cursor_pointer()
                        .hover(move |s| s.bg(c.surface_3))
                        .tooltip(crate::tooltip::Tooltip::text(
                            &tooltip_theme,
                            tooltip.clone(),
                        ))
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            let card_id = card_id.clone();
                            entity.update(cx, |stack, cx| {
                                stack.dismiss(&card_id, cx);
                            });
                        })
                })
                .child("×");
            press
                .finish(
                    button,
                    ButtonRoot {
                        id: &id,
                        focus,
                        ring_radius: 32.0,
                        ring_color: theme.focus_ring(),
                    },
                    window,
                )
                .into_any_element()
        });

        div()
            .w_full()
            .min_h(px(STACK_MIN_HEIGHT))
            .p(px(20.0))
            .flex()
            .flex_row()
            .items_start()
            .gap(px(12.0))
            .font_family(theme.typography.ui_family)
            .child(mark)
            .child(body)
            .children(dismiss)
            .into_any_element()
    }

    fn render_toggle(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = self.theme.colors;
        let surface = rgb(self.theme.mk_roles().surface);
        let id = ElementId::from(SharedString::from(format!("{}-toggle", self.id)));
        let entity = cx.entity();
        let enabled = !self.disabled;
        let focus = enabled.then(|| focus::handle(window, cx, &id));
        let press = Press::new(window, cx, &id, enabled);
        let squashing = press.squashing();
        let count_el = div()
            .flex_none()
            .min_w(px(20.0))
            .flex()
            .justify_center()
            .child(self.count_roll.element(window));
        let label_opacity = if let Some(start) = self.toggle_label_at {
            let progress = motion::progress(start, Duration::from_millis(250), now);
            if progress < 1.0 {
                motion::request_frame(window);
            }
            progress * progress
        } else {
            1.0
        };
        let label = div()
            .flex_none()
            .opacity(label_opacity)
            .child(self.toggle_text.clone());
        let chevron = icon_rotated(Icon::ChevronDown, self.chevron_rotation(), 16.0, c.text);
        let button = div()
            .id(id.clone())
            .when(squashing.is_some(), |d| d.size_full())
            .min_h(px(36.0))
            .px(px(14.0))
            .py(px(6.0))
            .rounded_full()
            .bg(surface)
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .whitespace_nowrap()
            .text_size(px(12.0))
            .line_height(px(16.0))
            .text_color(c.text)
            .when(self.disabled, |d| d.opacity(0.4))
            .when(enabled, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(c.surface_3))
                    .on_click(move |_, _, cx| {
                        entity.update(cx, |stack, cx| stack.toggle(cx));
                    })
            })
            .child(count_el)
            .child(label)
            .child(chevron);
        let el = press.finish(
            button,
            ButtonRoot {
                id: &id,
                focus,
                ring_radius: 18.0,
                ring_color: self.theme.focus_ring(),
            },
            window,
        );
        div()
            .w_full()
            .flex()
            .justify_center()
            .when(self.direction == NotificationDirection::Up, |d| {
                d.mb(px(16.0))
            })
            .when(self.direction != NotificationDirection::Up, |d| {
                d.mt(px(16.0))
            })
            .child(el)
            .into_any_element()
    }

    fn leaving_card(
        theme: &Theme,
        card: &LeavingCard,
        width: f32,
        now: Instant,
        window: &Window,
    ) -> AnyElement {
        let progress = motion::progress(card.started_at, STACK_EXIT, now);
        if progress < 1.0 {
            motion::request_frame(window);
        }
        let eased = ease::CLOSE.solve(progress);
        let y = card.from_y - STACK_EXIT_DISTANCE * eased;
        let scale = card.from_scale + (STACK_EXIT_SCALE - card.from_scale) * eased;
        let opacity = (1.0 - eased).clamp(0.0, 1.0);
        let height = card
            .size
            .map_or(STACK_MIN_HEIGHT, |size| f32::from(size.height));
        div()
            .absolute()
            .left(px((width - width * scale) / 2.0))
            .top(px(y))
            .w(px(width * scale))
            .h(px(height * scale))
            .rounded(px(STACK_CARD_RADIUS * scale))
            .bg(theme.colors.surface_2)
            .opacity(opacity)
            .overflow_hidden()
            .child(
                // The content is not interactive while leaving; it is painted at its natural size
                // and clipped by the smaller box (no element transform in gpui).
                Self::card_content_static(theme, &card.item),
            )
            .into_any_element()
    }

    fn card_content_static(theme: &Theme, item: &NotificationItem) -> AnyElement {
        let c = theme.colors;
        let mark_bg = match item.tone {
            NotificationTone::Success => theme.selected_fill(),
            NotificationTone::Error => motion::lerp(c.surface_2, c.error, 0.12),
            NotificationTone::Neutral | NotificationTone::Info => c.surface_3,
        };
        let mark_fg = match item.tone {
            NotificationTone::Success => theme.on_selected(),
            NotificationTone::Error => c.error,
            NotificationTone::Neutral | NotificationTone::Info => c.text,
        };
        div()
            .w_full()
            .min_h(px(STACK_MIN_HEIGHT))
            .p(px(20.0))
            .flex()
            .flex_row()
            .items_start()
            .gap(px(12.0))
            .font_family(theme.typography.ui_family)
            .child(
                div()
                    .flex_none()
                    .size(px(32.0))
                    .rounded(px(12.0))
                    .bg(mark_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(16.0))
                    .text_color(mark_fg)
                    .child(item.tone.mark()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_height(px(19.6))
                            .child(item.title.clone()),
                    )
                    .when_some(item.description.clone(), |d, description| {
                        d.child(
                            div()
                                .mt(px(4.0))
                                .text_size(px(12.0))
                                .line_height(px(18.0))
                                .text_color(c.muted)
                                .child(description),
                        )
                    }),
            )
            .into_any_element()
    }
}

fn count_roller(theme: &Theme, text: &str) -> RollingText {
    let mut rolling = RollingText::new(text)
        .font_family(theme.typography.ui_family)
        .text_size(px(12.0))
        .line_height(px(16.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.text)
        .align(RollAlign::Right);
    rolling.jump_to(text);
    rolling
}

impl Render for NotificationStack {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = motion::now();
        self.advance(now, cx);
        let focused = self.focus_within(window, cx);
        self.set_focused(focused, cx);
        self.relayout(None, now);
        self.ensure_timer(cx);
        if !motion::reduced_motion() {
            self.leaving
                .retain(|card| motion::progress(card.started_at, STACK_EXIT, now) < 1.0);
        } else {
            self.leaving.clear();
        }

        let theme = self.theme;
        let c = theme.colors;
        let entity = cx.entity();
        let deck_height = self.deck_height.tick(window);
        let front_height = self.front_height();
        let base_width = self.card_width();
        let card_shadow = self.card_shadow();
        let expanded = self.expanded;
        let direction = self.direction;
        let disabled = self.disabled;
        let labels = self.labels.clone();
        let stack_id = self.id.clone();
        let count = self.items.len();

        let mut cards: Vec<AnyElement> = Vec::with_capacity(count);
        for (index, entry) in self.items.iter().rev().enumerate() {
            let y = entry.y.tick(window);
            let mut scale = entry.scale.tick(window);
            let mut opacity = entry.opacity.tick(window);
            if let Some(start) = entry.enter_at {
                let progress = motion::progress(start, STACK_ENTER, now);
                if progress < 1.0 {
                    motion::request_frame(window);
                    let eased = ease::POP.solve(progress);
                    scale *= STACK_ENTER_SCALE + (1.0 - STACK_ENTER_SCALE) * eased;
                    opacity *= progress * progress;
                }
            }
            let peek = !expanded && index > 0;
            let width = base_width * scale;
            let radius = STACK_CARD_RADIUS * scale;
            let mut card = div()
                .absolute()
                .w(px(width))
                .rounded(px(radius))
                .bg(c.surface_2)
                .shadow(card_shadow.clone())
                .opacity(opacity.clamp(0.0, 1.0));
            card = match direction {
                NotificationDirection::Up => card.bottom(px(-y)),
                NotificationDirection::Side => card
                    .top(px(0.0))
                    .left(px(entry.slot.x + (base_width - width) / 2.0)),
                NotificationDirection::Down => card.top(px(y)),
            };
            if direction != NotificationDirection::Side {
                card = card.left(px((self.width - width) / 2.0));
            }
            if peek {
                card = card
                    .h(px(front_height))
                    .overflow_hidden()
                    .rounded(px(STACK_CARD_RADIUS));
            } else {
                let interactive = !disabled && (expanded || index == 0);
                let content = Self::card_content(
                    &stack_id,
                    &theme,
                    &entry.item,
                    interactive,
                    disabled,
                    &labels,
                    &entity,
                    window,
                    cx,
                );
                let measure_entity = entity.clone();
                let measure_id = entry.item.id.clone();
                card = card.overflow_hidden().child(
                    div().relative().child(content).child(
                        canvas(
                            move |bounds, window, cx| {
                                measure_entity.update(cx, |stack, _| {
                                    if let Some(entry) =
                                        stack.items.iter_mut().find(|e| e.item.id == measure_id)
                                        && entry.size != Some(bounds.size)
                                    {
                                        entry.size = Some(bounds.size);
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
                    ),
                );
            }
            cards.push(card.into_any_element());
        }

        let mut deck = div()
            .id(ElementId::from(SharedString::from(format!(
                "{}-deck",
                self.id
            ))))
            .relative()
            .w_full()
            .h(px(deck_height.max(0.0)))
            .children(cards);
        if count > 0 && !expanded && !disabled {
            let entity = entity.clone();
            deck = deck.cursor_pointer().on_click(move |_, _, cx| {
                entity.update(cx, |stack, cx| stack.expand(cx));
            });
        }
        for leaving in &self.leaving {
            deck = deck.child(Self::leaving_card(&theme, leaving, base_width, now, window));
        }

        let toggle = (count >= 2).then(|| self.render_toggle(now, window, cx));
        let empty = count == 0 && self.leaving.is_empty();

        let hover_entity = entity.clone();
        let mut root = div()
            .id(ElementId::from(SharedString::from(format!(
                "{}-root",
                self.id
            ))))
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(self.width))
            .font_family(theme.typography.ui_family)
            .text_color(c.text)
            .on_hover(move |hovered, _, cx| {
                let hovered = *hovered;
                hover_entity.update(cx, |stack, cx| stack.set_hovered(hovered, cx));
            });
        if direction == NotificationDirection::Up {
            root = root.children(toggle).child(deck);
        } else {
            root = root.child(deck).children(toggle);
        }
        if empty {
            root = root.child(
                div()
                    .w_full()
                    .p(px(24.0))
                    .rounded(px(STACK_CARD_RADIUS))
                    .bg(rgb(theme.mk_roles().surface))
                    .text_center()
                    .text_size(px(13.0))
                    .line_height(px(19.0))
                    .text_color(c.muted)
                    .child(self.labels.empty.clone()),
            );
        }
        crate::layout_probe::mark(
            root,
            crate::layout_probe::BoxKind::Region,
            self.id.to_string(),
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::time::Duration;

    use gpui::{Context, Render, TestAppContext, div};

    use super::*;
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{click_id, open_window, press};

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    // -- pure deck layout ---------------------------------------------------------------------

    #[test]
    fn constants_match_the_web_engine() {
        assert_eq!(STACK_TRANSITION, ms(450));
        assert_eq!(STACK_HEIGHT, ms(400));
        assert_eq!(STACK_EXIT, ms(230));
        assert_eq!(STACK_ENTER, ms(350));
        assert_eq!(STACK_AUTO_DISMISS, ms(6000));
        assert_eq!(STACK_MIN_HEIGHT, 100.0);
    }

    #[test]
    fn buried_cards_lose_4_5_percent_until_84_and_three_are_drawn() {
        assert_eq!(stack_scale(0), 1.0);
        assert!((stack_scale(1) - 0.955).abs() < 1e-6);
        assert!((stack_scale(2) - 0.91).abs() < 1e-6);
        assert!((stack_scale(3) - 0.865).abs() < 1e-6);
        assert!((stack_scale(4) - STACK_MIN_SCALE).abs() < 1e-6);
        assert!((stack_scale(20) - STACK_MIN_SCALE).abs() < 1e-6);
    }

    #[test]
    fn closed_down_deck_peeks_twelve_and_spreads_to_eighteen_when_inviting() {
        let heights = [100.0, 100.0, 100.0, 100.0, 100.0];
        let widths = [400.0; 5];
        let layout = stack_layout(false, NotificationDirection::Down, &heights, &widths, false);
        assert_eq!(
            layout.slots.iter().map(|s| s.y).collect::<Vec<_>>(),
            [0.0, 12.0, 24.0, 36.0, 36.0]
        );
        assert_eq!(
            layout.slots.iter().map(|s| s.opacity).collect::<Vec<_>>(),
            [1.0, 1.0, 1.0, 0.0, 0.0]
        );
        // Only two peeks are counted in the height.
        assert!((layout.height - 124.0).abs() < 1e-6);

        let inviting = stack_layout(false, NotificationDirection::Down, &heights, &widths, true);
        assert_eq!(
            inviting.slots.iter().map(|s| s.y).collect::<Vec<_>>(),
            [0.0, 18.0, 36.0, 54.0, 54.0]
        );
        assert!((inviting.height - 136.0).abs() < 1e-6);
        assert_eq!(stack_peek(true, true), 12.0);
    }

    #[test]
    fn open_deck_stacks_by_height_and_gap_in_every_direction() {
        let heights = [100.0, 120.0, 80.0];
        let widths = [400.0; 3];
        let down = stack_layout(true, NotificationDirection::Down, &heights, &widths, false);
        assert_eq!(
            down.slots.iter().map(|s| s.y).collect::<Vec<_>>(),
            [0.0, 108.0, 236.0]
        );
        assert!(
            down.slots
                .iter()
                .all(|s| s.scale == 1.0 && s.opacity == 1.0)
        );
        assert!((down.height - 316.0).abs() < 1e-6);

        let up = stack_layout(true, NotificationDirection::Up, &heights, &widths, false);
        assert_eq!(
            up.slots.iter().map(|s| s.y).collect::<Vec<_>>(),
            [0.0, -108.0, -236.0]
        );

        let side = stack_layout(true, NotificationDirection::Side, &heights, &widths, false);
        assert_eq!(
            side.slots.iter().map(|s| s.x).collect::<Vec<_>>(),
            [0.0, 412.0, 824.0]
        );
        assert!((side.height - 120.0).abs() < 1e-6, "tallest card");

        let closed_side =
            stack_layout(false, NotificationDirection::Side, &heights, &widths, false);
        assert_eq!(
            closed_side.slots.iter().map(|s| s.x).collect::<Vec<_>>(),
            [0.0, 12.0, 24.0]
        );
        assert!((closed_side.height - 100.0).abs() < 1e-6, "front card");
    }

    // -- model timing -------------------------------------------------------------------------

    #[test]
    fn focus_pauses_like_hover() {
        // `paused = hovered || focused || disabled` (`engine.ts:96`).
        let mut stack = NotificationStack::new(Theme::dark());
        assert!(!stack.paused());
        stack.focused = true;
        assert!(stack.paused());
        stack.focused = false;
        stack.hovered = true;
        assert!(stack.paused());
    }

    #[test]
    fn hovering_pauses_the_countdown_and_resumes_with_the_remaining_time() {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let start = motion::now();
        let mut stack = NotificationStack::new(Theme::dark());
        stack.insert(NotificationItem::new("a", "A").duration(ms(6000)), start);
        assert_eq!(stack.next_deadline(), Some(start + ms(6000)));

        // One second in, the pointer enters: the clock stops with 5 s left.
        let hovered_at = start + ms(1000);
        for entry in &mut stack.items {
            entry.pause(hovered_at);
        }
        assert_eq!(stack.next_deadline(), None);
        assert!(
            !stack
                .due_ids(start + ms(60_000))
                .contains(&SharedString::from("a"))
        );

        // Two seconds later it leaves: the deadline is the rest of the original 6 s.
        let resume_at = start + ms(3000);
        for entry in &mut stack.items {
            entry.resume(resume_at);
        }
        assert_eq!(stack.next_deadline(), Some(resume_at + ms(5000)));
        assert!(stack.due_ids(resume_at + ms(4999)).is_empty());
        assert_eq!(
            stack.due_ids(resume_at + ms(5000)),
            vec![SharedString::from("a")]
        );
    }

    #[test]
    fn a_zero_duration_never_expires_and_dismissal_keeps_an_exit_card() {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let now = motion::now();
        let mut stack = NotificationStack::new(Theme::dark());
        stack.insert(NotificationItem::new("p", "P").persistent(), now);
        assert_eq!(stack.next_deadline(), None);
        assert!(stack.due_ids(now + ms(60_000)).is_empty());

        assert!(stack.finish_dismiss("p", now));
        assert!(stack.is_empty());
        assert_eq!(stack.leaving.len(), 1, "the card floats out");
        assert!(!stack.finish_dismiss("p", now), "already gone");
    }

    #[test]
    fn reduced_motion_removes_without_a_leaving_card() {
        let _r = reduced_motion_override(true);
        let now = std::time::Instant::now();
        let mut stack = NotificationStack::new(Theme::dark());
        stack.insert(NotificationItem::new("p", "P").persistent(), now);
        assert!(stack.finish_dismiss("p", now));
        assert!(stack.leaving.is_empty());
    }

    // -- entity -------------------------------------------------------------------------------

    struct Host {
        stack: gpui::Entity<NotificationStack>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.stack.clone())
        }
    }

    fn keep(items: Vec<NotificationItem>) -> impl FnOnce(&mut Window, &mut Context<Host>) -> Host {
        move |_, cx| {
            let stack = cx.new(|_| NotificationStack::new(Theme::dark()).id("ns").items(items));
            Host { stack }
        }
    }

    #[gpui::test]
    fn two_cards_expand_by_clicking_the_toggle_and_collapse_back(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_view, vcx) = open_window(
            cx,
            keep(vec![
                NotificationItem::new("a", "A").persistent(),
                NotificationItem::new("b", "B").persistent(),
            ]),
        );
        settle(vcx);
        let stack = _view.read_with(vcx, |host, _| host.stack.clone());
        assert!(!stack.read_with(vcx, |s, _| s.is_expanded()));
        click_id(vcx, "ns-toggle");
        settle(vcx);
        assert!(stack.read_with(vcx, |s, _| s.is_expanded()));
        click_id(vcx, "ns-toggle");
        settle(vcx);
        assert!(!stack.read_with(vcx, |s, _| s.is_expanded()));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn keyboard_enter_on_the_disclosure_opens_and_frames_settle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_view, vcx) = open_window(
            cx,
            keep(vec![
                NotificationItem::new("a", "A")
                    .persistent()
                    .dismissible(false),
                NotificationItem::new("b", "B")
                    .persistent()
                    .dismissible(false),
            ]),
        );
        let stack = _view.read_with(vcx, |host, _| host.stack.clone());
        settle(vcx);
        press(vcx, "tab enter");
        settle(vcx);
        assert!(stack.read_with(vcx, |s, _| s.is_expanded()));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn dismiss_button_removes_the_card_and_the_rest_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_view, vcx) = open_window(
            cx,
            keep(vec![
                NotificationItem::new("a", "A").persistent(),
                NotificationItem::new("b", "B").persistent(),
            ]),
        );
        let stack = _view.read_with(vcx, |host, _| host.stack.clone());
        settle(vcx);
        click_id(vcx, "ns-b-dismiss");
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "the exit floats");
        settle(vcx);
        assert_eq!(stack.read_with(vcx, |s, _| s.len()), 1);
        assert_eq!(
            stack.read_with(vcx, |s, _| s.items_snapshot()[0].id.clone()),
            SharedString::from("a")
        );
        assert_idle(vcx);
    }

    #[gpui::test]
    fn pushing_animates_and_then_rests(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_view, vcx) = open_window(cx, keep(vec![]));
        let stack = _view.read_with(vcx, |host, _| host.stack.clone());
        assert_idle(vcx);
        stack.update(vcx, |s, cx| {
            s.push(NotificationItem::new("new", "Nueva").persistent(), cx)
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "the enter pops");
        settle(vcx);
        assert_eq!(stack.read_with(vcx, |s, _| s.len()), 1);
        assert_idle(vcx);
    }
}
