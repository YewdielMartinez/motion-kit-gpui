//! `Chat`: glass bubbles over a live background, a 64 px composer and a bottom fade, the web
//! `components/chat` (`README.md`, `chat.css`, `engine.ts`, `motion/chat.ts`, demo
//! `apps/playground/src/demos/chat`).
//!
//! - **Bubbles** (`chat.css:43-74`): the user's bubble is `on-background` at 62 % with the
//!   background as ink, aligned right; the assistant's is the background at 58 % with `on-surface`
//!   ink, aligned left; both use a 32 px radius, 16/24 padding, 16 px / 500 text and at most 80 %
//!   of the list (100 % for the assistant below 680 px). The web blurs 16 px behind them
//!   (`backdrop-filter`); GPUI has no element blur, so the translucent fills stand in and the
//!   caller decides what shows through (pair it with a `ChatBackground`).
//! - **New message** (`motion/chat.ts:30-72`): the bubble grows from its speaker's side (`scale
//!   .5 -> 1`, 0.7 s signature, 60 ms apart when several arrive) while its words rise (16 px,
//!   0.25 s `back.out(1)`, 50 ms apart). The 24/6 px blurs become opacity (the kit's documented
//!   stand-in, `docs/teoria-de-diseno.md` §8.3).
//! - **Thinking** (`engine.ts:181-217`): `pending()` shows "Pensando…" only after 500 ms, with a
//!   1.1 s sheen sweeping across; `reply()` grows that gap into the answer (0.7 s, no text scale)
//!   while the answer's words rise.
//! - **Composer** (`chat.css:132-202`): starts at 64 px and grows with its text (0.18 s
//!   `power2.out`, capped at 40 % of the chat), `Enter` sends, `Shift+Enter` makes a line, the
//!   round 64 px send/mic buttons glow on keyboard focus, and the mic pulses every 1.5 s while
//!   recording (the app decides; there is no audio here).
//! - **Confirmation bar** (`chat.css:215-229`): flows in from 20 px above and its words rise
//!   100 ms apart.
//!
//! The app owns the conversation and drives it: `add(role, text)`, `pending()`, `reply(text)`,
//! `confirm(...)`, `set_recording(on)`. `Enter`/the send button emit [`ChatEvent::Send`]; nothing
//! is added automatically, exactly like the web `mk:send` + `chat.add()` demo.
//!
//! The root is transparent on purpose: another layer (`ChatBackground`, built in parallel) sits
//! *behind* the chat, and the 64 px fade at the bottom is painted over the messages with the
//! theme background (GPUI has no `mask-image`); use [`Chat::fade`]`(false)` when the background
//! must stay visible to the very edge.
//!
//! Everything is customisable: [`ChatColors::themed`] is the web palette for a theme and
//! [`ChatMetrics::default`] the web measurements, both overridable field by field (the web's
//! `--mk-chat-*` properties, `chat.css:4-9`) through [`Chat::colors`] / [`Chat::metrics`] and
//! live with [`Chat::set_colors`] / [`Chat::set_metrics`]. The send button uses the web's rounded
//! up arrow (`icons.ts:13`, `M12 19V5M5.5 11.5L12 5l6.5 6.5`, stroke 2): the stroke icon set's
//! `send` is exactly that path, so the action icons render with [`IconSet::Stroke`].
//!
//! ```ignore
//! let chat = cx.new(|cx| {
//!     Chat::new("assistant", theme, cx)
//!         .placeholder("Escribe un mensaje…")
//!         .thinking_label("Pensando…")
//!         .mic(true)
//! });
//! cx.subscribe(&chat, |this, _, ev: &ChatEvent, cx| match ev {
//!     ChatEvent::Send { text } => { /* this.add user, pending, then reply */ }
//!     ChatEvent::Mic => { /* toggle recording in the host */ }
//!     ChatEvent::Confirm { .. } => {}
//! })
//! .detach();
//! // in render: div().h(px(544.)).child(chat.clone())
//! ```

mod motion;
mod style;

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, Entity, EventEmitter, FontWeight, Hsla,
    IntoElement, ParentElement, Pixels, Render, Rgba, ScrollHandle, SharedString, Size, Stateful,
    Styled, Subscription, Window, canvas, div, linear_color_stop, linear_gradient, point,
    prelude::*, px, relative, size, transparent_black,
};
use mk_icons::{Icon, IconSet};
use mk_theme::Theme;

use crate::measure::MeasuredWidth;
use crate::text_field::{EnterMode, TextArea, TextField, TextFieldEvent};

pub use motion::{
    BubblePose, CHAT_ACTION_BG_ALPHA, CHAT_ACTION_DISABLED, CHAT_ACTION_GAP, CHAT_ACTION_ICON,
    CHAT_ACTION_RADIUS, CHAT_ACTION_SIZE, CHAT_ASSISTANT_BG_ALPHA, CHAT_ASSISTANT_MAX_W,
    CHAT_BUBBLE_BACKDROP_BLUR, CHAT_BUBBLE_BLUR, CHAT_BUBBLE_ENTER, CHAT_BUBBLE_FONT,
    CHAT_BUBBLE_LINE_HEIGHT, CHAT_BUBBLE_MAX_W, CHAT_BUBBLE_PAD_X, CHAT_BUBBLE_PAD_Y,
    CHAT_BUBBLE_RADIUS, CHAT_BUBBLE_STAGGER, CHAT_BUBBLE_START_SCALE, CHAT_COMPOSER_FONT,
    CHAT_COMPOSER_GAP, CHAT_COMPOSER_GROW, CHAT_COMPOSER_LINE_HEIGHT, CHAT_COMPOSER_MAX_FRACTION,
    CHAT_COMPOSER_MIN_HEIGHT, CHAT_COMPOSER_PAD, CHAT_COMPOSER_PAD_X, CHAT_COMPOSER_PAD_Y,
    CHAT_CONFIRM_FLOW_BLUR, CHAT_CONFIRM_FLOW_DURATION, CHAT_CONFIRM_FLOW_Y, CHAT_CONFIRM_GAP,
    CHAT_CONFIRM_MARGIN_BOTTOM, CHAT_CONFIRM_MARGIN_X, CHAT_CONFIRM_PAD_X, CHAT_CONFIRM_PAD_Y,
    CHAT_CONFIRM_RADIUS, CHAT_CONFIRM_WORD_STAGGER, CHAT_FADE, CHAT_FOCUS_OFFSET, CHAT_FOCUS_RING,
    CHAT_GLOW_PERIOD, CHAT_GLOW_WIDTH, CHAT_MESSAGES_GAP, CHAT_MESSAGES_PAD_BOTTOM,
    CHAT_MESSAGES_PAD_TOP, CHAT_MESSAGES_PAD_X, CHAT_NARROW_BELOW, CHAT_PENDING_DELAY, CHAT_RADIUS,
    CHAT_RECORDING_BG_ALPHA, CHAT_RECORDING_MIN_OPACITY, CHAT_RECORDING_PERIOD,
    CHAT_SCROLL_DURATION, CHAT_SYSTEM_FONT, CHAT_SYSTEM_INK_ALPHA, CHAT_SYSTEM_MAX_W,
    CHAT_SYSTEM_PAD_X, CHAT_SYSTEM_PAD_Y, CHAT_THINKING_GAP, CHAT_THINKING_ICON,
    CHAT_USER_BG_ALPHA, CHAT_WORD_BACK_OVERSHOOT, CHAT_WORD_BLUR, CHAT_WORD_DURATION,
    CHAT_WORD_RISE, CHAT_WORD_STAGGER, FlowPose, MorphPose, WordPose, bubble_pose_at,
    chat_scroll_ease, flow_pose_at, glow_left_fraction, power2_out, recording_opacity,
    reply_morph_at, word_pose_at,
};
pub use style::{ChatColorField, ChatColors, ChatMetrics};

/// Who speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatRole {
    User,
    Assistant,
    /// A centered notice (no bubble): "No hay micrófono disponible."
    System,
}

/// One message of the conversation.
#[derive(Clone, Debug, PartialEq)]
pub struct ChatMessage {
    pub id: u64,
    pub role: ChatRole,
    pub text: SharedString,
    /// Per-message bubble fill, overriding [`ChatColors`] (e.g. a red "error" bubble).
    pub bg: Option<Rgba>,
    /// Per-message ink, overriding [`ChatColors`].
    pub fg: Option<Rgba>,
}

/// The stroke set of the action icons (the web's `iconSvg` is a 24 px stroke SVG, `icons.ts:24`).
/// The stroke `send` is the rounded up arrow the web uses (`icons.ts:13`) instead of the pixel
/// set's paper plane.
pub const CHAT_ACTION_ICON_SET: IconSet = IconSet::Stroke;

/// A button of the confirmation bar (the web `.mk-button--primary` / `--text`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatConfirmButton {
    pub label: SharedString,
    pub primary: bool,
}

impl ChatConfirmButton {
    pub fn primary(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            primary: true,
        }
    }

    pub fn text(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            primary: false,
        }
    }
}

/// What the chat tells its host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatEvent {
    /// `Enter` (or the send button) with non-empty text. Add the user's message with
    /// [`Chat::add`], call [`Chat::pending`] and later [`Chat::reply`].
    Send { text: SharedString },
    /// The microphone button was pressed (the host owns recording).
    Mic,
    /// A confirmation-bar button was pressed (`index` in the bar's button list).
    Confirm { index: usize },
}

impl EventEmitter<ChatEvent> for Chat {}

/// A run of text in a bubble line, for the word-by-word rise.
enum Token {
    Spaces(usize),
    Word(String),
}

/// Shared measured size (a bubble's natural box, the composer's natural height).
#[derive(Clone, Default)]
struct Measured(Rc<Cell<Option<Size<Pixels>>>>);

impl Measured {
    fn get(&self) -> Option<Size<Pixels>> {
        self.0.get()
    }

    /// Invisible full-size probe inside a `relative` element; records its box and asks one more
    /// frame when it changed (not a counted animation frame).
    fn probe(&self) -> impl IntoElement + use<> {
        let cell = self.0.clone();
        canvas(
            move |bounds, window, _| {
                let now = bounds.size;
                if cell.get() != Some(now) {
                    cell.set(Some(now));
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
    }
}

#[derive(Clone)]
struct MorphFrom {
    from: Option<Size<Pixels>>,
    started: Instant,
}

struct MessageAnim {
    enter_at: Option<Instant>,
    enter_index: usize,
    words_at: Option<Instant>,
    from_pending: Option<MorphFrom>,
    measured: Measured,
}

impl MessageAnim {
    fn rest() -> Self {
        Self {
            enter_at: None,
            enter_index: 0,
            words_at: None,
            from_pending: None,
            measured: Measured::default(),
        }
    }
}

struct ConfirmBar {
    text: SharedString,
    buttons: Vec<ChatConfirmButton>,
    started: Instant,
}

/// The controlled chat. The host keeps the conversation but the chat owns the rendering,
/// `TextField` composer, pending timer and all the animation state.
pub struct Chat {
    id: SharedString,
    theme: Theme,
    colors: ChatColors,
    metrics: ChatMetrics,
    send_icon: Icon,
    mic_icon: Icon,
    send_label: SharedString,
    mic_label: SharedString,
    font_family: Option<SharedString>,
    /// The font family as a `&'static str` for the composer theme (`Typography` is static); the
    /// caller's string is leaked once per distinct value, which is fine for a UI font choice.
    font_family_static: Option<&'static str>,
    disabled: bool,
    composer: Entity<TextField>,
    messages: Vec<ChatMessage>,
    anims: Vec<MessageAnim>,
    next_id: u64,
    pending_since: Option<Instant>,
    pending_shown: bool,
    pending_shown_at: Option<Instant>,
    pending_size: Measured,
    confirm: Option<ConfirmBar>,
    recording: bool,
    mic_enabled: bool,
    clear_on_send: bool,
    placeholder: SharedString,
    placeholder_applied: bool,
    thinking: SharedString,
    scroll: ScrollHandle,
    scroll_from: Option<(f32, Instant)>,
    composer_painted: f32,
    composer_from: f32,
    composer_natural: Option<f32>,
    composer_started: Option<Instant>,
    composer_measured: Measured,
    /// The theme handed to the composer (base theme with the custom text/placeholder/font).
    composer_theme: Option<Theme>,
    /// Font size / line height the composer was built with (rebuilt if metrics change them).
    composer_font_applied: f32,
    composer_line_applied: f32,
    root_height: Rc<Cell<Option<f32>>>,
    width: MeasuredWidth,
    fade: bool,
    fade_color: Option<Rgba>,
    /// Events raised during an update, delivered after it finishes (the host may then update
    /// the chat from its handler without re-entering).
    outbox: Vec<ChatEvent>,
    _sub: Subscription,
}

fn new_composer(
    theme: Theme,
    font_size: f32,
    line_height: f32,
    placeholder: SharedString,
    cx: &mut Context<Chat>,
) -> Entity<TextField> {
    cx.new(|cx| {
        TextArea::area(theme, cx)
            .bare()
            .font_size(font_size)
            .line_height(line_height)
            .enter_mode(EnterMode::Submit)
            .lines(1, 10)
            .placeholder(placeholder)
    })
}

fn subscribe_composer(composer: &Entity<TextField>, cx: &mut Context<Chat>) -> Subscription {
    cx.subscribe(composer, |chat, _field, ev: &TextFieldEvent, cx| match ev {
        TextFieldEvent::Submit => chat.submit(cx),
        TextFieldEvent::Changed => cx.notify(),
        _ => {}
    })
}

impl Chat {
    /// A chat with an empty conversation. The `TextField` composer follows `theme`.
    pub fn new(id: impl Into<SharedString>, theme: Theme, cx: &mut Context<Self>) -> Self {
        crate::init(cx);
        let composer = new_composer(
            theme,
            CHAT_COMPOSER_FONT,
            CHAT_COMPOSER_LINE_HEIGHT,
            "Escribe un mensaje…".into(),
            cx,
        );
        let sub = subscribe_composer(&composer, cx);
        Self {
            id: id.into(),
            theme,
            colors: ChatColors::themed(&theme),
            metrics: ChatMetrics::default(),
            send_icon: Icon::Send,
            mic_icon: Icon::Mic,
            send_label: "Enviar".into(),
            mic_label: "Micrófono".into(),
            font_family: None,
            font_family_static: None,
            disabled: false,
            composer,
            messages: Vec::new(),
            anims: Vec::new(),
            next_id: 0,
            pending_since: None,
            pending_shown: false,
            pending_shown_at: None,
            pending_size: Measured::default(),
            confirm: None,
            recording: false,
            mic_enabled: false,
            clear_on_send: true,
            placeholder: "Escribe un mensaje…".into(),
            placeholder_applied: true,
            thinking: "Pensando…".into(),
            scroll: ScrollHandle::new(),
            scroll_from: None,
            composer_painted: CHAT_COMPOSER_MIN_HEIGHT,
            composer_from: CHAT_COMPOSER_MIN_HEIGHT,
            composer_natural: None,
            composer_started: None,
            composer_measured: Measured::default(),
            composer_theme: None,
            composer_font_applied: CHAT_COMPOSER_FONT,
            composer_line_applied: CHAT_COMPOSER_LINE_HEIGHT,
            root_height: Rc::new(Cell::new(None)),
            width: MeasuredWidth::new(CHAT_NARROW_BELOW),
            fade: true,
            fade_color: None,
            outbox: Vec::new(),
            _sub: sub,
        }
    }

    // ----- builders -------------------------------------------------------------------------

    /// Placeholder of the composer (web default "Escribe un mensaje...").
    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self.placeholder_applied = false;
        self
    }

    /// Label after the sparkle while waiting ("Pensando...").
    pub fn thinking_label(mut self, text: impl Into<SharedString>) -> Self {
        self.thinking = text.into();
        self
    }

    /// Shows the microphone button (`<mk-chat mic>`); its click emits [`ChatEvent::Mic`].
    pub fn mic(mut self, on: bool) -> Self {
        self.mic_enabled = on;
        self
    }

    /// Clear the composer after a send (web default: `clearOnSend: true`).
    pub fn clear_on_send(mut self, on: bool) -> Self {
        self.clear_on_send = on;
        self
    }

    /// The 64 px fade at the bottom (on by default; the web always masks). Off lets a
    /// `ChatBackground` reach the very bottom edge.
    pub fn fade(mut self, on: bool) -> Self {
        self.fade = on;
        self
    }

    /// Colour of the bottom fade (defaults to the theme background).
    pub fn fade_color(mut self, color: Rgba) -> Self {
        self.fade_color = Some(color);
        self
    }

    /// Every painted colour ([`ChatColors::themed`] is the web default). Fields set here are kept
    /// across [`Chat::set_theme`].
    pub fn colors(mut self, colors: ChatColors) -> Self {
        self.colors = colors;
        self
    }

    /// Every painted size ([`ChatMetrics::default`] is the web measurement).
    pub fn metrics(mut self, metrics: ChatMetrics) -> Self {
        self.metrics = metrics;
        self.composer_started = None;
        self
    }

    /// Icon of the send button (default [`Icon::Send`]: the web's rounded up arrow in the stroke
    /// set, `icons.ts:13`). Rendered with [`CHAT_ACTION_ICON_SET`].
    pub fn send_icon(mut self, icon: Icon) -> Self {
        self.send_icon = icon;
        self
    }

    /// Icon of the microphone button (default [`Icon::Mic`], `icons.ts:14`).
    pub fn mic_icon(mut self, icon: Icon) -> Self {
        self.mic_icon = icon;
        self
    }

    /// Accessible name of the send button (web `aria-label="Enviar"`, `element.ts:58`).
    pub fn send_label(mut self, label: impl Into<SharedString>) -> Self {
        self.send_label = label.into();
        self
    }

    /// Accessible name of the microphone button (web `aria-label="Micrófono"`, `element.ts:51`).
    pub fn mic_label(mut self, label: impl Into<SharedString>) -> Self {
        self.mic_label = label.into();
        self
    }

    /// Font family of the bubbles and text (defaults to `Theme::typography.ui_family`, DM Sans).
    pub fn font_family(mut self, family: impl Into<SharedString>) -> Self {
        let family = family.into();
        self.font_family_static = Some(Box::leak(family.to_string().into_boxed_str()));
        self.font_family = Some(family);
        self
    }

    /// Disables both round action buttons (`:disabled { opacity: .6 }`, `chat.css:189-192`).
    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }

    // ----- host API -------------------------------------------------------------------------

    /// The conversation, in order.
    pub fn messages(&self) -> &[ChatMessage] {
        &self.messages
    }

    /// The internal composer (for focus, text and tests).
    pub fn composer(&self) -> Entity<TextField> {
        self.composer.clone()
    }

    /// Painted height of the composer right now.
    pub fn composer_height(&self) -> f32 {
        self.composer_painted
    }

    /// Whether an answer is on its way.
    pub fn is_pending(&self) -> bool {
        self.pending_since.is_some()
    }

    /// Whether "Pensando…" is on screen (the answer took more than 500 ms).
    pub fn pending_shown(&self) -> bool {
        self.pending_shown
    }

    /// Whether the confirmation bar is on screen.
    pub fn confirming(&self) -> bool {
        self.confirm.is_some()
    }

    /// Whether the host is recording (the mic button pulses).
    pub fn is_recording(&self) -> bool {
        self.recording
    }

    /// The current palette (including the caller's overrides).
    pub fn palette(&self) -> &ChatColors {
        &self.colors
    }

    /// The current measurements.
    pub fn measurements(&self) -> &ChatMetrics {
        &self.metrics
    }

    /// The icon of the send button (default [`Icon::Send`], the web's up arrow).
    pub fn send_icon_kind(&self) -> Icon {
        self.send_icon
    }

    /// The icon of the microphone button.
    pub fn mic_icon_kind(&self) -> Icon {
        self.mic_icon
    }

    /// Accessible name of the send button.
    pub fn send_button_label(&self) -> &SharedString {
        &self.send_label
    }

    /// Accessible name of the microphone button.
    pub fn mic_button_label(&self) -> &SharedString {
        &self.mic_label
    }

    /// The `(fill, ink)` a bubble is painted with right now (role defaults plus any per-message
    /// override); `None` when `index` is out of range. Used by tests and screenshot tooling.
    pub fn message_colors(&self, index: usize) -> Option<(Rgba, Rgba)> {
        self.messages
            .get(index)
            .map(|msg| self.message_colors_of(msg))
    }

    /// The debug selector of a message bubble (`chat-msg-<chat id>-<message id>`), for tests and
    /// screenshot tooling.
    pub fn bubble_selector(&self, message_id: u64) -> String {
        format!("chat-bubble-{}-{}", self.id, message_id)
    }

    /// Appends a message; it enters on its own (0.7 s bubble + words).
    pub fn add(&mut self, role: ChatRole, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let now = crate::motion::now();
        self.push(role, text.into(), Some(now), 0, None, None);
        self.scroll_to_latest(cx);
    }

    /// Appends a message with its own bubble colours (special bubbles; the role still decides the
    /// alignment). Both `bg` and `fg` are painted exactly as given, so include the alpha you want.
    pub fn add_styled(
        &mut self,
        role: ChatRole,
        text: impl Into<SharedString>,
        bg: Rgba,
        fg: Rgba,
        cx: &mut Context<Self>,
    ) {
        let now = crate::motion::now();
        self.push(role, text.into(), Some(now), 0, Some(bg), Some(fg));
        self.scroll_to_latest(cx);
    }

    /// Adds history: quiet by default, or with the 60 ms bubble stagger of `animateExisting`.
    pub fn add_history(
        &mut self,
        messages: impl IntoIterator<Item = (ChatRole, SharedString)>,
        animate: bool,
        cx: &mut Context<Self>,
    ) {
        let now = crate::motion::now();
        for (index, (role, text)) in messages.into_iter().enumerate() {
            let start = animate.then_some(now);
            self.push(role, text, start, index, None, None);
        }
        cx.notify();
    }

    /// "Pensando…" after 500 ms (a fast answer never shows it).
    pub fn pending(&mut self, cx: &mut Context<Self>) {
        self.pending_since = Some(crate::motion::now());
        if !self.pending_shown {
            self.pending_shown_at = None;
        }
        self.scroll_to_latest(cx);
    }

    /// Adds the assistant answer. If the placeholder was showing, it grows out of that gap
    /// (FLIP geometry, 0.7 s, the text keeps its size); otherwise it enters normally.
    pub fn reply(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let now = crate::motion::now();
        let from = (self.pending_shown && self.pending_size.get().is_some()).then(|| MorphFrom {
            from: self.pending_size.get(),
            started: now,
        });
        self.pending_since = None;
        self.pending_shown = false;
        self.pending_shown_at = None;
        let id = self.next_id;
        self.next_id += 1;
        self.messages.push(ChatMessage {
            id,
            role: ChatRole::Assistant,
            text: text.into(),
            bg: None,
            fg: None,
        });
        let mut anim = MessageAnim::rest();
        anim.words_at = Some(now);
        if let Some(from) = from {
            anim.from_pending = Some(from);
        } else {
            anim.enter_at = Some(now);
            anim.enter_index = 0;
        }
        self.anims.push(anim);
        self.scroll_to_latest(cx);
    }

    /// Drops a confirmation bar in (flow + word rise) with its buttons.
    pub fn confirm(
        &mut self,
        text: impl Into<SharedString>,
        buttons: Vec<ChatConfirmButton>,
        cx: &mut Context<Self>,
    ) {
        self.confirm = Some(ConfirmBar {
            text: text.into(),
            buttons,
            started: crate::motion::now(),
        });
        cx.notify();
    }

    /// Removes the confirmation bar (a button press does it too; the web removes the element).
    pub fn clear_confirm(&mut self, cx: &mut Context<Self>) {
        if self.confirm.take().is_some() {
            cx.notify();
        }
    }

    /// The microphone pulse while the host records (1.5 s, 1 -> .6 -> 1).
    pub fn set_recording(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.recording != on {
            self.recording = on;
            cx.notify();
        }
    }

    /// Sends the composer's text now (Enter and the send button do the same).
    pub fn submit(&mut self, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).text().trim().to_owned();
        if text.is_empty() {
            return;
        }
        self.outbox.push(ChatEvent::Send {
            text: SharedString::from(text),
        });
        if self.clear_on_send {
            let composer = self.composer.clone();
            // The submit event is emitted from the field's own listener; clearing the field here
            // would re-enter its update, so it runs right after.
            cx.defer(move |cx| composer.update(cx, |field, cx| field.set_text("", cx)));
        }
        cx.notify();
    }

    /// Scrolls to the newest message in 0.35 s.
    pub fn scroll_to_latest(&mut self, cx: &mut Context<Self>) {
        let from = f32::from(self.scroll.offset().y);
        self.scroll_from = Some((from, crate::motion::now()));
        cx.notify();
    }

    /// Replaces the palette live. Fields fixed with the chainable setters stay fixed across
    /// later theme changes; the rest keep following the theme.
    pub fn set_colors(&mut self, colors: ChatColors, cx: &mut Context<Self>) {
        if self.colors != colors {
            self.colors = colors;
            self.sync_composer_theme(cx);
            cx.notify();
        }
    }

    /// Replaces the measurements live (the composer is rebuilt when its font changes).
    pub fn set_metrics(&mut self, metrics: ChatMetrics, cx: &mut Context<Self>) {
        if self.metrics != metrics {
            self.metrics = metrics;
            self.sync_composer_font(cx);
            self.composer_started = None;
            cx.notify();
        }
    }

    /// Follows theme changes: re-derives every colour the caller did not fix, and forwards the
    /// new theme to the composer.
    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        if self.theme == theme {
            return;
        }
        self.theme = theme;
        self.colors = self.colors.merge_defaults(&ChatColors::themed(&theme));
        self.sync_composer_font(cx);
        cx.notify();
    }

    /// Rebuilds the composer when [`ChatMetrics::composer_font_size`] changed (the `TextField`
    /// font size is fixed at construction), keeping its text and placeholder.
    fn sync_composer_font(&mut self, cx: &mut Context<Self>) {
        let font = self.metrics.composer_font_size;
        let line = self.metrics.composer_line_height();
        if (font - self.composer_font_applied).abs() < f32::EPSILON
            && (line - self.composer_line_applied).abs() < f32::EPSILON
        {
            self.sync_composer_theme(cx);
            return;
        }
        let text = self.composer.read(cx).text().to_owned();
        let theme = self.composer_theme_value();
        let composer = new_composer(theme, font, line, self.placeholder.clone(), cx);
        if !text.is_empty() {
            composer.update(cx, |field, cx| field.set_text(&text, cx));
        }
        let sub = subscribe_composer(&composer, cx);
        self.composer = composer;
        self._sub = sub;
        self.composer_font_applied = font;
        self.composer_line_applied = line;
        self.composer_natural = None;
        self.composer_measured = Measured::default();
        self.composer_theme = Some(theme);
    }

    /// The base theme with the custom composer text, placeholder and font.
    fn composer_theme_value(&self) -> Theme {
        let mut theme = self.theme;
        theme.colors.text = self.colors.composer_text;
        theme.colors.outline = self.colors.placeholder;
        if let Some(family) = self.font_family_static {
            theme.typography.ui_family = family;
        }
        theme
    }

    /// Pushes the composer colours/font to the `TextField` only when they changed.
    fn sync_composer_theme(&mut self, cx: &mut Context<Self>) {
        let theme = self.composer_theme_value();
        if self.composer_theme == Some(theme) {
            return;
        }
        self.composer_theme = Some(theme);
        self.composer
            .update(cx, |field, cx| field.set_theme(theme, cx));
    }

    fn push(
        &mut self,
        role: ChatRole,
        text: SharedString,
        enter_at: Option<Instant>,
        enter_index: usize,
        bg: Option<Rgba>,
        fg: Option<Rgba>,
    ) {
        let id = self.next_id;
        self.next_id += 1;
        self.messages.push(ChatMessage {
            id,
            role,
            text,
            bg,
            fg,
        });
        let mut anim = MessageAnim::rest();
        if let Some(start) = enter_at {
            anim.enter_at = Some(start);
            anim.enter_index = enter_index;
            anim.words_at = Some(start + CHAT_BUBBLE_STAGGER * (enter_index as u32));
        }
        self.anims.push(anim);
    }

    // ----- rendering helpers ----------------------------------------------------------------

    fn root_width(&self) -> f32 {
        self.width.width().unwrap_or(640.0)
    }

    fn font_family_value(&self) -> SharedString {
        self.font_family
            .clone()
            .unwrap_or_else(|| SharedString::from(self.theme.typography.ui_family))
    }

    /// Role default plus any per-message override.
    fn message_colors_of(&self, msg: &ChatMessage) -> (Rgba, Rgba) {
        let c = self.colors;
        let (bg, fg) = match msg.role {
            ChatRole::User => (c.user_bg, c.user_fg),
            ChatRole::Assistant => (c.assistant_bg, c.assistant_fg),
            ChatRole::System => {
                let mut none = c.user_bg;
                none.a = 0.0;
                (none, c.system_fg)
            }
        };
        (msg.bg.unwrap_or(bg), msg.fg.unwrap_or(fg))
    }

    fn bubble_max_px(&self, role: ChatRole, narrow: bool) -> f32 {
        let max_w = match role {
            ChatRole::System => CHAT_SYSTEM_MAX_W,
            ChatRole::Assistant if narrow => CHAT_ASSISTANT_MAX_W,
            _ => self.metrics.bubble_max_width,
        };
        let list = (self.root_width() - self.metrics.messages_pad * 2.0).max(80.0);
        (list * max_w).max(40.0)
    }

    fn bubble_shell(
        &self,
        role: ChatRole,
        colors: (Rgba, Rgba),
        max_px: Option<f32>,
        content: impl IntoElement,
    ) -> Div {
        let (bg, fg) = colors;
        let m = self.metrics;
        let mut shell = div()
            .relative()
            .flex_none()
            .min_w(px(0.0))
            .font_family(self.font_family_value())
            .text_color(fg);
        shell = match role {
            ChatRole::System => shell
                .px(px(CHAT_SYSTEM_PAD_X))
                .py(px(CHAT_SYSTEM_PAD_Y))
                .text_size(px(CHAT_SYSTEM_FONT))
                .text_center(),
            _ => shell
                .px(px(m.bubble_pad_x))
                .py(px(m.bubble_pad_y))
                .rounded(px(m.bubble_radius))
                .bg(bg)
                .text_size(px(m.bubble_font_size))
                .font_weight(FontWeight::MEDIUM)
                .line_height(px(m.bubble_line_height)),
        };
        if let Some(max) = max_px {
            shell = shell.max_w(px(max));
        }
        shell.child(content)
    }

    fn words(
        &self,
        text: &str,
        start: Option<Instant>,
        stagger: Duration,
        now: Instant,
    ) -> (Div, bool) {
        let m = self.metrics;
        let family = self.font_family_value();
        let mut rows = div().flex().flex_col();
        let mut running = false;
        let mut index = 0usize;
        let space_w = m.bubble_font_size * 0.28;
        let line_h = m.bubble_line_height;
        for line in text.split('\n') {
            let mut row = div().flex().flex_row().flex_wrap().items_start();
            if line.is_empty() {
                row = row.child(div().h(px(line_h)));
            }
            // Words and runs of spaces, in order; each word may be cut into paint chunks so a
            // very long word does not become one huge div.
            let mut tokens: Vec<Token> = Vec::new();
            let mut word = String::new();
            let mut spaces = 0usize;
            for ch in line.chars() {
                if ch == ' ' || ch == '\t' {
                    if !word.is_empty() {
                        tokens.push(Token::Word(std::mem::take(&mut word)));
                    }
                    spaces += 1;
                } else {
                    if spaces > 0 {
                        tokens.push(Token::Spaces(spaces));
                        spaces = 0;
                    }
                    word.push(ch);
                }
            }
            if !word.is_empty() {
                tokens.push(Token::Word(word));
            }
            if spaces > 0 {
                tokens.push(Token::Spaces(spaces));
            }
            for token in tokens {
                match token {
                    Token::Spaces(n) => {
                        row = row.child(div().flex_none().w(px(space_w * n as f32)).h(px(line_h)));
                    }
                    Token::Word(word) => {
                        const CHUNK: usize = 24;
                        let chars: Vec<char> = word.chars().collect();
                        let chunks = chars.len().div_ceil(CHUNK);
                        for chunk in 0..chunks {
                            let from = chunk * CHUNK;
                            let to = (from + CHUNK).min(chars.len());
                            let piece: String = chars[from..to].iter().collect();
                            let pose = word_pose_at(start, index, stagger, now);
                            running |= pose.running;
                            row = row.child(
                                div().relative().flex_none().child(
                                    div()
                                        .relative()
                                        .top(px(pose.y))
                                        .opacity(pose.opacity)
                                        .whitespace_nowrap()
                                        .font_family(family.clone())
                                        .child(SharedString::from(piece)),
                                ),
                            );
                            index += 1;
                        }
                    }
                }
            }
            rows = rows.child(row);
        }
        (rows, running)
    }

    fn message_el(&self, index: usize, now: Instant, narrow: bool) -> (AnyElement, bool) {
        let msg = &self.messages[index];
        let anim = &self.anims[index];
        let max = self.bubble_max_px(msg.role, narrow);
        let natural = anim.measured.get();
        let bubble = self.message_colors_of(msg);

        // A reply that replaced "Pensando…": grow that gap into the answer (no text scale).
        if let Some(from) = &anim.from_pending {
            let (words, math_running) =
                self.words(&msg.text, anim.words_at, CHAT_WORD_STAGGER, now);
            if let (Some(from_size), Some(nat)) = (from.from, natural) {
                let p = reply_morph_at(from.started, now);
                let w = from_size.width + (nat.width - from_size.width) * p.progress;
                let h = from_size.height + (nat.height - from_size.height) * p.progress;
                let shell = self
                    .bubble_shell(msg.role, bubble, None, words)
                    .w(w)
                    .h(h)
                    .overflow_hidden()
                    .debug_selector({
                        let id = self.id.clone();
                        let mid = msg.id;
                        move || format!("chat-bubble-{id}-{mid}")
                    });
                return (
                    self.align_row(msg.role, shell.into_any_element()),
                    p.running || math_running,
                );
            }
            // Measure the natural box first.
            let shell = self
                .bubble_shell(msg.role, bubble, Some(max), words)
                .opacity(0.0)
                .debug_selector({
                    let id = self.id.clone();
                    let mid = msg.id;
                    move || format!("chat-bubble-{id}-{mid}")
                })
                .child(anim.measured.probe());
            return (self.align_row(msg.role, shell.into_any_element()), true);
        }

        let pose = bubble_pose_at(anim.enter_at, anim.enter_index, now);
        let (words, words_running) = self.words(&msg.text, anim.words_at, CHAT_WORD_STAGGER, now);
        if pose.running && natural.is_none() {
            let shell = self
                .bubble_shell(msg.role, bubble, Some(max), words)
                .opacity(0.0)
                .debug_selector({
                    let id = self.id.clone();
                    let mid = msg.id;
                    move || format!("chat-bubble-{id}-{mid}")
                })
                .child(anim.measured.probe());
            return (self.align_row(msg.role, shell.into_any_element()), true);
        }
        if pose.running {
            let nat = natural.unwrap_or_else(|| size(px(max), px(self.metrics.bubble_line_height)));
            let shell = self
                .bubble_shell(msg.role, bubble, None, words)
                .debug_selector({
                    let id = self.id.clone();
                    let mid = msg.id;
                    move || format!("chat-bubble-{id}-{mid}")
                });
            let scaled = scale_from_side(
                shell,
                nat,
                pose.scale,
                msg.role == ChatRole::User,
                pose.opacity,
            );
            return (self.align_row(msg.role, scaled.into_any_element()), true);
        }
        let shell = self
            .bubble_shell(msg.role, bubble, Some(max), words)
            .debug_selector({
                let id = self.id.clone();
                let mid = msg.id;
                move || format!("chat-bubble-{id}-{mid}")
            });
        (
            self.align_row(msg.role, shell.into_any_element()),
            words_running,
        )
    }

    fn align_row(&self, role: ChatRole, el: AnyElement) -> AnyElement {
        div()
            .w_full()
            .flex()
            .when(role == ChatRole::User, |d| d.justify_end())
            .when(role == ChatRole::Assistant, |d| d.justify_start())
            .when(role == ChatRole::System, |d| d.justify_center())
            .child(el)
            .into_any_element()
    }

    fn pending_el(&self, now: Instant, narrow: bool) -> (AnyElement, bool) {
        let c = self.colors;
        let max = self.bubble_max_px(ChatRole::Assistant, narrow);
        let start = self.pending_shown_at.unwrap_or(now);
        let pose = bubble_pose_at(Some(start), 0, now);
        let thinking = div()
            .flex()
            .items_center()
            .gap(px(CHAT_THINKING_GAP))
            .child(crate::icon_in(
                CHAT_ACTION_ICON_SET,
                Icon::Sparkle,
                CHAT_THINKING_ICON,
                c.assistant_fg,
            ))
            .child(self.thinking.clone());
        let glow = (!crate::motion::reduced_motion()).then(|| {
            let phase = crate::motion::loop_phase(CHAT_GLOW_PERIOD);
            let sheen: Hsla = c.thinking_glow.into();
            div()
                .absolute()
                .top(px(0.0))
                .bottom(px(0.0))
                .left(relative(glow_left_fraction(phase)))
                .w(relative(CHAT_GLOW_WIDTH))
                .flex()
                // The web paints transparent -> colour -> transparent; two halves make that peak.
                .child(div().flex_1().h_full().bg(linear_gradient(
                    90.0,
                    linear_color_stop(transparent_black(), 0.0),
                    linear_color_stop(sheen, 1.0),
                )))
                .child(div().flex_1().h_full().bg(linear_gradient(
                    90.0,
                    linear_color_stop(sheen, 0.0),
                    linear_color_stop(transparent_black(), 1.0),
                )))
                .child(
                    canvas(
                        |_, _, _| (),
                        |_, _, window, _| {
                            crate::motion::loop_frame(window, CHAT_GLOW_PERIOD);
                        },
                    )
                    .absolute()
                    .size_full(),
                )
        });
        let pending_id = self.id.clone();
        let mut shell = self
            .bubble_shell(
                ChatRole::Assistant,
                (c.assistant_bg, c.assistant_fg),
                Some(max),
                thinking,
            )
            .overflow_hidden()
            .debug_selector(move || format!("chat-pending-{pending_id}"));
        if let Some(glow) = glow {
            shell = shell.child(glow);
        }
        let natural = self.pending_size.get();
        let el = if pose.running && natural.is_none() {
            shell
                .opacity(0.0)
                .child(self.pending_size.probe())
                .into_any_element()
        } else if pose.running {
            let nat = natural.unwrap_or_else(|| size(px(max), px(self.metrics.bubble_line_height)));
            scale_from_side(shell, nat, pose.scale, false, pose.opacity).into_any_element()
        } else {
            shell.into_any_element()
        };
        // The sheen keeps the activity loop alive while the answer is missing.
        let running = !crate::motion::reduced_motion();
        (self.align_row(ChatRole::Assistant, el), running)
    }

    fn confirm_el(&self, now: Instant, entity: Entity<Chat>) -> (AnyElement, bool) {
        let Some(bar) = &self.confirm else {
            return (div().into_any_element(), false);
        };
        let flow = flow_pose_at(bar.started, now);
        let (words, running) =
            self.words(&bar.text, Some(bar.started), CHAT_CONFIRM_WORD_STAGGER, now);
        let c = self.colors;
        let m = self.metrics;
        let mut row = div()
            .mx(px(CHAT_CONFIRM_MARGIN_X))
            .mb(px(CHAT_CONFIRM_MARGIN_BOTTOM))
            .px(px(CHAT_CONFIRM_PAD_X))
            .py(px(CHAT_CONFIRM_PAD_Y))
            .rounded(px(CHAT_CONFIRM_RADIUS))
            .bg(c.confirm_bg)
            .text_color(c.confirm_fg)
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(CHAT_CONFIRM_GAP))
            .font_family(self.font_family_value())
            .text_size(px(m.bubble_font_size))
            .child(words);
        for (ix, button) in bar.buttons.iter().enumerate() {
            let label = button.label.clone();
            let id = format!("chat-confirm-{}-{ix}", self.id);
            let theme = self.theme;
            let primary = button.primary;
            let target = entity.clone();
            let action = move |_: &ClickEvent, _: &mut Window, app: &mut App| {
                target.update(app, |chat, cx| {
                    chat.confirm = None;
                    chat.outbox.push(ChatEvent::Confirm { index: ix });
                    cx.notify();
                });
            };
            let el: AnyElement = if primary {
                crate::Button::primary(id, &theme, label)
                    .on_click(action)
                    .into_any_element()
            } else {
                crate::Button::text(id, &theme, label)
                    .on_click(action)
                    .into_any_element()
            };
            row = row.child(el);
        }
        let bar_id = self.id.clone();
        let el = row
            .relative()
            .top(px(flow.y))
            .opacity(flow.opacity)
            .debug_selector(move || format!("chat-confirm-bar-{bar_id}"))
            .into_any_element();
        (el, flow.running || running)
    }

    fn scroll_step(&mut self, now: Instant) -> bool {
        let Some((from, start)) = self.scroll_from else {
            return false;
        };
        let target = -f32::from(self.scroll.max_offset().height);
        if crate::motion::reduced_motion() {
            // Reduced motion: jump to the bottom. The first frame still has last layout's
            // offset, so keep going until the target stops moving.
            self.scroll.set_offset(point(px(0.0), px(target)));
            if (target - from).abs() > 0.5 {
                self.scroll_from = Some((target, now));
                return true;
            }
            self.scroll_from = None;
            return false;
        }
        let p = crate::motion::progress(start, CHAT_SCROLL_DURATION, now);
        let y = from + (target - from) * chat_scroll_ease(p);
        self.scroll.set_offset(point(px(0.0), px(y)));
        if p >= 1.0 {
            self.scroll_from = None;
            false
        } else {
            true
        }
    }

    fn composer_step(&mut self, now: Instant) -> (f32, bool) {
        if let Some(measured) = self.composer_measured.get() {
            let measured = f32::from(measured.height);
            match self.composer_natural {
                // The first layout is the resting height, exactly like `fitComposer` on mount: it
                // sets the height and does not animate (`motion/chat.ts:74-83`).
                None => {
                    self.composer_from = measured;
                    self.composer_painted = measured;
                    self.composer_natural = Some(measured);
                }
                Some(natural) if natural != measured => {
                    self.composer_from = self.composer_painted;
                    self.composer_natural = Some(measured);
                    self.composer_started = Some(now);
                }
                Some(_) => {}
            }
        }
        let min = self.metrics.composer_min_height;
        let cap = self
            .root_height
            .get()
            .map_or(f32::INFINITY, |h| (h * CHAT_COMPOSER_MAX_FRACTION).max(min));
        let target = self.composer_natural.unwrap_or(min).clamp(min, cap);
        let (height, running) = match self.composer_started {
            Some(start) => {
                let p = crate::motion::progress(start, CHAT_COMPOSER_GROW, now);
                if p >= 1.0 {
                    self.composer_started = None;
                    (target, false)
                } else {
                    (
                        self.composer_from + (target - self.composer_from) * power2_out(p),
                        true,
                    )
                }
            }
            None => (target, false),
        };
        (height, running)
    }

    fn action_button(
        &self,
        id: String,
        icon: Icon,
        window: &mut Window,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Chat, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let c = self.colors;
        let m = self.metrics;
        let recording = self.recording && icon == self.mic_icon;
        let bg = if recording {
            c.recording_bg
        } else {
            c.action_bg
        };
        let pulse = if recording && !crate::motion::reduced_motion() {
            recording_opacity(crate::motion::loop_phase(CHAT_RECORDING_PERIOD))
        } else {
            1.0
        };
        let opacity = if self.disabled {
            CHAT_ACTION_DISABLED
        } else {
            pulse
        };
        let element_id = ElementId::from(SharedString::from(id));
        // A disabled button is not a tab stop (web `:disabled`).
        let handle = (!self.disabled).then(|| crate::focus::handle(window, cx, &element_id));
        let accent = c.focus_ring;
        // The 1.5 s recording pulse is an activity loop: only while the button is recording.
        let keep_alive = (recording && !crate::motion::reduced_motion()).then(|| {
            canvas(
                |_, _, _| (),
                |_, _, window, _| {
                    crate::motion::loop_frame(window, CHAT_RECORDING_PERIOD);
                },
            )
            .absolute()
            .size_full()
        });
        let hover = c.action_hover_bg;
        let disabled = self.disabled;
        let el = div()
            .id(element_id.clone())
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .w(px(m.action_size))
            .h(px(m.action_size))
            .rounded(px(m.action_radius()))
            .bg(bg)
            .text_color(c.action_fg)
            .opacity(opacity)
            .children(keep_alive)
            .child(crate::icon_in(
                CHAT_ACTION_ICON_SET,
                icon,
                m.action_icon_size,
                c.action_fg,
            ))
            .when(!disabled, |d| {
                d.cursor_pointer()
                    .when(!recording, |d| {
                        d.hover(move |s| s.bg(hover))
                            .active(move |s| s.bg(hover).opacity(0.9))
                    })
                    .on_click(cx.listener(move |chat, _: &ClickEvent, _, cx| {
                        on_click(chat, cx);
                    }))
            });
        crate::focus::wire(el, handle, &element_id, m.action_radius(), accent)
    }
}

impl Render for Chat {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = crate::motion::now();
        let m = self.metrics;
        let narrow = self.width.narrow(window);
        // Builders are applied after `new`; reflect a metrics font change before laying out.
        self.sync_composer_font(cx);
        self.sync_composer_theme(cx);
        if !self.outbox.is_empty() {
            // Delivered after this update so a host can call `add` / `set_recording` from its
            // handler without re-entering the chat.
            for event in std::mem::take(&mut self.outbox) {
                cx.defer_in(window, move |_chat, _, cx| cx.emit(event));
            }
        }
        if !self.placeholder_applied {
            self.placeholder_applied = true;
            let text = self.placeholder.clone();
            self.composer
                .update(cx, |field, cx| field.set_placeholder(text, cx));
        }

        // "Pensando…" appears when the answer has taken more than 500 ms.
        if !self.pending_shown
            && self
                .pending_since
                .is_some_and(|since| now.saturating_duration_since(since) >= CHAT_PENDING_DELAY)
        {
            self.pending_shown = true;
            self.pending_shown_at = Some(now);
            self.scroll_to_latest(cx);
        }

        let mut running = self.scroll_step(now);
        let (composer_h, composer_running) = self.composer_step(now);
        self.composer_painted = composer_h;
        running |= composer_running;

        // Frames only while something runs; a fast answer never shows the placeholder.
        if !self.pending_shown
            && self
                .pending_since
                .is_some_and(|since| now.saturating_duration_since(since) < CHAT_PENDING_DELAY)
        {
            crate::motion::request_frame(window);
        }

        let mut list = div()
            .id(ElementId::Name(format!("chat-messages-{}", self.id).into()))
            .flex()
            .flex_col()
            .w_full()
            .gap(px(m.messages_gap))
            .px(px(m.messages_pad))
            .pt(px(m.messages_pad))
            .pb(px(CHAT_MESSAGES_PAD_BOTTOM));
        for index in 0..self.messages.len() {
            let (el, msg_running) = self.message_el(index, now, narrow);
            list = list.child(el);
            running |= msg_running;
        }
        if self.pending_shown {
            let (el, pending_running) = self.pending_el(now, narrow);
            list = list.child(el);
            running |= pending_running;
        }

        let scroller = div()
            .id(ElementId::Name(format!("chat-scroll-{}", self.id).into()))
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(list);

        let fade_bg = self.fade_color.unwrap_or(self.colors.fade);
        let fade = self.fade.then(|| {
            div()
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .h(px(m.fade_height))
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(with_alpha(fade_bg, 0.0), 0.0),
                    linear_color_stop(with_alpha(fade_bg, 1.0), 1.0),
                ))
        });

        let entity = cx.entity();
        let (confirm, confirm_running) = self.confirm_el(now, entity);
        running |= confirm_running;

        // Composer -------------------------------------------------------------------------
        let composer = self.composer.clone();
        let natural_input = div()
            .relative()
            .w_full()
            .px(px(CHAT_COMPOSER_PAD_X))
            .py(px(CHAT_COMPOSER_PAD_Y))
            .child(composer)
            .child(self.composer_measured.probe());
        let input = div()
            .relative()
            .flex_1()
            .min_w(px(0.0))
            .h(px(composer_h))
            .overflow_hidden()
            .child(natural_input);

        let send = self.action_button(
            format!("chat-send-{}", self.id),
            self.send_icon,
            window,
            cx,
            |chat, cx| chat.submit(cx),
        );
        let mic = self.mic_enabled.then(|| {
            self.action_button(
                format!("chat-mic-{}", self.id),
                self.mic_icon,
                window,
                cx,
                |_chat, cx| cx.emit(ChatEvent::Mic),
            )
        });
        let buttons = div()
            .flex_none()
            .flex()
            .gap(px(CHAT_ACTION_GAP))
            .children(mic)
            .child(send);

        let composer_row = div()
            .flex_none()
            .flex()
            .items_end()
            .gap(px(CHAT_COMPOSER_GAP))
            .p(px(CHAT_COMPOSER_PAD))
            .child(input)
            .child(buttons);

        // The messages area and its 64 px fade, then the bar and the composer.
        let height_cell = self.root_height.clone();
        let root_probe = canvas(
            move |bounds, window, _| {
                let h = f32::from(bounds.size.height);
                if height_cell.get() != Some(h) {
                    height_cell.set(Some(h));
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full();

        if running {
            crate::motion::request_frame(window);
        }

        let messages = div()
            .relative()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .child(scroller)
            .children(fade);

        div()
            .id(ElementId::Name(format!("chat-{}", self.id).into()))
            .debug_selector({
                let id = self.id.to_string();
                move || format!("chat-root-{id}")
            })
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .min_h(px(0.0))
            .overflow_hidden()
            .rounded(px(m.radius))
            .font_family(self.font_family_value())
            .text_color(self.colors.composer_text)
            .child(root_probe)
            .child(self.width.probe())
            .child(messages)
            .child(confirm)
            .child(composer_row)
    }
}

/// A bubble shrunk around `s` from the speaker's side, centred vertically. GPUI has no transform, so
/// the content re-flows inside the smaller box; at rest (s = 1) this is the natural bubble.
fn scale_from_side(
    el: impl IntoElement,
    natural: Size<Pixels>,
    s: f32,
    right: bool,
    opacity: f32,
) -> Div {
    let s = s.clamp(0.0, 2.0);
    let (w, h) = (f32::from(natural.width), f32::from(natural.height));
    let dx = w * ((1.0 - s) / 2.0);
    let dy = h * ((1.0 - s) / 2.0);
    let inner = div()
        .absolute()
        .top(px(dy))
        .w(px(w * s))
        .h(px(h * s))
        .overflow_hidden()
        .child(el);
    let inner = if right {
        // Origin `100% 50%`.
        inner.left(px(w * (1.0 - s)))
    } else {
        inner.left(px(dx))
    };
    div()
        .relative()
        .flex_none()
        .w(px(w))
        .h(px(h))
        .opacity(opacity)
        .child(inner)
}

fn with_alpha(color: Rgba, alpha: f32) -> Hsla {
    let mut color = color;
    color.a = (color.a * alpha).clamp(0.0, 1.0);
    color.into()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    use gpui::{
        Context, Entity, IntoElement, Render, Subscription, TestAppContext, Window, div, px,
    };
    use mk_theme::{Theme, rgb};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{click_id, open_window, press, type_text};

    type Events = Rc<RefCell<Vec<ChatEvent>>>;

    struct Harness {
        chat: Entity<Chat>,
        events: Events,
        _sub: Subscription,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            mark(
                div()
                    .w_full()
                    .h_full()
                    .p(px(16.0))
                    .flex()
                    .child(self.chat.clone()),
                BoxKind::Region,
                "root",
                false,
            )
        }
    }

    fn host(
        cx: &mut TestAppContext,
    ) -> (Entity<Chat>, &mut crate::testing::VisualTestContext, Events) {
        let events: Events = Rc::default();
        let for_sub = events.clone();
        let for_view = events;
        let (view, vcx) = open_window(cx, move |window, cx| {
            let chat = cx.new(|cx| Chat::new("chat-test", Theme::dark(), cx).mic(true));
            let sub = cx.subscribe(&chat, move |_: &mut Harness, _, ev: &ChatEvent, _| {
                for_sub.borrow_mut().push(ev.clone());
            });
            chat.read(cx).composer().read(cx).focus(window);
            Harness {
                chat,
                events: for_view,
                _sub: sub,
            }
        });
        let (chat, events) = view.read_with(vcx, |h, _| (h.chat.clone(), h.events.clone()));
        (chat, vcx, events)
    }

    fn composer_text(chat: &Entity<Chat>, vcx: &crate::testing::VisualTestContext) -> String {
        chat.read_with(vcx, |chat, cx| chat.composer.read(cx).text().to_string())
    }

    #[gpui::test]
    fn empty_chat_is_idle_and_has_a_64px_composer(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (chat, vcx, _) = host(cx);
        assert_idle(vcx);
        assert!(chat.read_with(vcx, |chat, _| chat.messages().is_empty()));
        let h = chat.read_with(vcx, |chat, _| chat.composer_height());
        assert!((64.0..80.0).contains(&h), "composer at rest is {h}");
        assert!(!chat.read_with(vcx, |chat, _| chat.pending_shown()));
    }

    #[gpui::test]
    fn add_pending_and_reply_are_controlled_by_the_host(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (chat, vcx, _) = host(cx);
        assert_idle(vcx);

        chat.update(vcx, |chat, cx| chat.add(ChatRole::User, "Hola", cx));
        assert_eq!(chat.read_with(vcx, |chat, _| chat.messages().len()), 1);
        assert_eq!(
            chat.read_with(vcx, |chat, _| chat.messages()[0].role),
            ChatRole::User
        );
        settle(vcx);
        assert_idle(vcx);

        chat.update(vcx, |chat, cx| chat.pending(cx));
        advance(Duration::from_millis(400));
        render_frame(vcx);
        assert!(!chat.read_with(vcx, |chat, _| chat.pending_shown()));

        advance(Duration::from_millis(200));
        render_frame(vcx);
        assert!(chat.read_with(vcx, |chat, _| chat.pending_shown()));

        chat.update(vcx, |chat, cx| chat.reply("¿Qué hacemos hoy?", cx));
        assert!(!chat.read_with(vcx, |chat, _| chat.is_pending()));
        assert_eq!(chat.read_with(vcx, |chat, _| chat.messages().len()), 2);
        assert_eq!(
            chat.read_with(vcx, |chat, _| chat.messages()[1].role),
            ChatRole::Assistant
        );
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn a_fast_reply_never_shows_the_placeholder(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (chat, vcx, _) = host(cx);
        chat.update(vcx, |chat, cx| chat.pending(cx));
        advance(Duration::from_millis(300));
        render_frame(vcx);
        chat.update(vcx, |chat, cx| chat.reply("Rápido", cx));
        advance(Duration::from_millis(400));
        render_frame(vcx);
        assert!(!chat.read_with(vcx, |chat, _| chat.pending_shown()));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn enter_sends_and_shift_enter_adds_a_line(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (chat, vcx, events) = host(cx);
        type_text(vcx, "hola");
        press(vcx, "shift-enter");
        type_text(vcx, "mundo");
        assert_eq!(composer_text(&chat, vcx), "hola\nmundo");
        assert!(events.borrow().is_empty(), "shift+enter must not send");

        press(vcx, "enter");
        render_frame(vcx);
        assert_eq!(
            events.borrow().as_slice(),
            &[ChatEvent::Send {
                text: SharedString::from("hola\nmundo")
            }]
        );
        assert_eq!(composer_text(&chat, vcx), "");
        assert!(
            chat.read_with(vcx, |chat, _| chat.messages().is_empty()),
            "the chat never adds messages on its own"
        );
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn the_composer_grows_with_its_text(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (chat, vcx, _) = host(cx);
        assert_idle(vcx);
        let h0 = chat.read_with(vcx, |chat, _| chat.composer_height());
        assert!((64.0..80.0).contains(&h0), "composer at rest is {h0}");

        type_text(vcx, "una línea");
        press(vcx, "shift-enter");
        type_text(vcx, "dos");
        press(vcx, "shift-enter");
        type_text(vcx, "tres");
        settle(vcx);
        let grown = chat.read_with(vcx, |chat, _| chat.composer_height());
        assert!(grown > 80.0, "composer should grow, got {grown}");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_lands_and_stays_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (chat, vcx, _) = host(cx);
        assert_idle(vcx);
        chat.update(vcx, |chat, cx| {
            chat.add(ChatRole::User, "Sin animación", cx);
            chat.pending(cx);
            chat.reply("Al instante", cx);
            chat.confirm(
                "¿Borro la tarea?",
                vec![ChatConfirmButton::primary("Borrar")],
                cx,
            );
        });
        assert_idle(vcx);
        assert!(!chat.read_with(vcx, |chat, _| chat.pending_shown()));
        assert!(chat.read_with(vcx, |chat, _| chat.confirming()));
    }

    struct EchoHost {
        chat: Entity<Chat>,
        _sub: Subscription,
    }

    impl Render for EchoHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w_full().h_full().child(self.chat.clone())
        }
    }

    #[gpui::test]
    fn a_host_can_update_the_chat_from_its_send_handler(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |window, cx| {
            let chat = cx.new(|cx| Chat::new("echo", Theme::dark(), cx));
            let sub = cx.subscribe(&chat, |_: &mut EchoHost, chat, ev: &ChatEvent, cx| {
                if let ChatEvent::Send { text } = ev {
                    // The natural host reaction: answer the event by driving the same chat.
                    chat.update(cx, |chat, cx| {
                        chat.add(ChatRole::User, text.clone(), cx);
                        chat.pending(cx);
                    });
                }
            });
            chat.read(cx).composer().read(cx).focus(window);
            EchoHost { chat, _sub: sub }
        });
        let chat = view.read_with(vcx, |host, _| host.chat.clone());
        type_text(vcx, "hola");
        press(vcx, "enter");
        render_frame(vcx);
        assert_eq!(
            chat.read_with(vcx, |chat, _| chat.messages().len()),
            1,
            "the host's add ran from the Send handler"
        );
        assert!(chat.read_with(vcx, |chat, _| chat.is_pending()));
    }

    #[gpui::test]
    fn the_microphone_pulses_only_while_recording(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (chat, vcx, _) = host(cx);
        assert_idle(vcx);

        chat.update(vcx, |chat, cx| chat.set_recording(true, cx));
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "the recording pulse is an activity loop"
        );
        chat.update(vcx, |chat, cx| chat.set_recording(false, cx));
        assert_idle(vcx);

        let _reduced = reduced_motion_override(true);
        chat.update(vcx, |chat, cx| chat.set_recording(true, cx));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn a_confirmation_button_emits_its_index_and_closes_the_bar(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (chat, vcx, events) = host(cx);
        chat.update(vcx, |chat, cx| {
            chat.confirm(
                "¿Borro la tarea?",
                vec![
                    ChatConfirmButton::primary("Borrar"),
                    ChatConfirmButton::text("Cancelar"),
                ],
                cx,
            );
        });
        settle(vcx);
        assert!(chat.read_with(vcx, |chat, _| chat.confirming()));
        click_id(vcx, "chat-confirm-chat-test-0");
        settle(vcx);
        assert_eq!(
            events.borrow().last(),
            Some(&ChatEvent::Confirm { index: 0 })
        );
        assert!(!chat.read_with(vcx, |chat, _| chat.confirming()));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn messages_pass_the_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (chat, vcx, _) = host(cx);
        chat.update(vcx, |chat, cx| {
            chat.add(ChatRole::Assistant, "Hola. Escríbeme algo para probar el chat.", cx);
            chat.add(
                ChatRole::User,
                "Quiero una respuesta larga que tenga que envolver dentro de la burbuja sin partir ninguna palabra por la mitad ni salirse.",
                cx,
            );
            chat.add(ChatRole::System, "No hay micrófono disponible.", cx);
            chat.add(ChatRole::Assistant, "Listo, lo he movido a «Hecho».", cx);
        });
        settle(vcx);
        assert_idle(vcx);

        let frame = measure(vcx, 560.0, 520.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        // The bubbles add 16 px of padding above and below plus the 12 px list gap (44 px, the
        // web's exact spacing, `chat.css:34,50`), so the flow-gap heuristic does not apply.
        audit_scene(&at, &frame, "root", &[], &mut bad);
        assert!(bad.is_empty(), "layout issues: {bad:?}");
    }

    #[gpui::test]
    fn set_colors_recolors_the_bubble_and_explicit_survives_a_theme_change(
        cx: &mut TestAppContext,
    ) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (chat, vcx, _) = host(cx);
        chat.update(vcx, |chat, cx| chat.add(ChatRole::User, "Hola", cx));
        settle(vcx);

        let dark = ChatColors::themed(&Theme::dark());
        assert_eq!(
            chat.read_with(vcx, |chat, _| chat.message_colors(0).unwrap()),
            (dark.user_bg, dark.user_fg)
        );

        let custom = rgb(0x112233);
        chat.update(vcx, |chat, cx| {
            chat.set_colors(ChatColors::themed(&Theme::dark()).user_bg(custom), cx)
        });
        assert_eq!(
            chat.read_with(vcx, |chat, _| chat.message_colors(0).unwrap().0),
            custom
        );

        // The assistant bubble keeps following the theme; the pinned user fill does not.
        chat.update(vcx, |chat, cx| chat.set_theme(Theme::light(), cx));
        chat.update(vcx, |chat, cx| chat.add(ChatRole::Assistant, "Hola", cx));
        settle(vcx);
        let light = ChatColors::themed(&Theme::light());
        let (user_bg, _) = chat.read_with(vcx, |chat, _| chat.message_colors(0).unwrap());
        let (assistant_bg, _) = chat.read_with(vcx, |chat, _| chat.message_colors(1).unwrap());
        assert_eq!(user_bg, custom);
        assert_eq!(assistant_bg, light.assistant_bg);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn a_styled_message_paints_its_own_colors(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (chat, vcx, _) = host(cx);
        let (bg, fg) = (rgb(0x330000), rgb(0xFFFFFF));
        chat.update(vcx, |chat, cx| {
            chat.add_styled(ChatRole::Assistant, "No se pudo enviar.", bg, fg, cx)
        });
        assert_eq!(
            chat.read_with(vcx, |chat, _| chat.message_colors(0).unwrap()),
            (bg, fg)
        );
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn the_send_icon_is_the_web_up_arrow(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (chat, vcx, _) = host(cx);
        assert_eq!(
            chat.read_with(vcx, |chat, _| chat.send_icon_kind()),
            Icon::Send
        );
        assert_eq!(CHAT_ACTION_ICON_SET, IconSet::Stroke);
        // The stroke `send` is exactly the web path (`icons.ts:13`); the pixel set is a plane.
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../mk_icons/assets/icons-stroke/send.svg");
        let svg = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        assert!(
            svg.contains("M12 19V5M5.5 11.5L12 5l6.5 6.5"),
            "stroke send.svg is not the web arrow: {svg}"
        );
    }

    #[gpui::test]
    fn set_metrics_resizes_the_composer_live(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (chat, vcx, _) = host(cx);
        assert_idle(vcx);
        chat.update(vcx, |chat, cx| {
            chat.set_metrics(
                ChatMetrics {
                    composer_min_height: 96.0,
                    ..ChatMetrics::default()
                },
                cx,
            )
        });
        settle(vcx);
        let h = chat.read_with(vcx, |chat, _| chat.composer_height());
        assert!(h >= 96.0, "composer should be at least 96 px, got {h}");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn long_messages_pass_the_layout_audit_at_360_and_720(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (chat, vcx, _) = host(cx);
        chat.update(vcx, |chat, cx| {
            chat.add(
                ChatRole::Assistant,
                "Hola. Esta respuesta es larga a propósito para comprobar que envuelve por palabras y no se sale de su burbuja en ningún ancho.",
                cx,
            );
            chat.add(
                ChatRole::User,
                "Y esta pregunta del usuario también es larga: quiero ver que la burbuja respeta el 80 % del ancho y ninguna palabra se parte por la mitad.",
                cx,
            );
            chat.add(ChatRole::System, "No hay micrófono disponible en este equipo.", cx);
        });
        settle(vcx);
        assert_idle(vcx);

        let at = |s: &str| s.to_string();
        for (width, height) in [(360.0, 560.0), (720.0, 560.0)] {
            let frame = measure(vcx, width, height);
            let mut bad = Vec::new();
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "root", &[], &mut bad);
            assert!(bad.is_empty(), "width {width}: layout issues {bad:?}");
        }
    }

    #[gpui::test]
    fn builder_metrics_and_font_apply_on_first_render(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |window, cx| {
            let chat = cx.new(|cx| {
                Chat::new("font-chat", Theme::dark(), cx)
                    .mic(true)
                    .font_family("Geist Mono")
                    .metrics(ChatMetrics {
                        composer_font_size: 30.0,
                        ..ChatMetrics::default()
                    })
            });
            chat.read(cx).composer().read(cx).focus(window);
            let _sub = cx.subscribe(&chat, |_: &mut EchoHost, _, _: &ChatEvent, _| {});
            EchoHost { chat, _sub }
        });
        let chat = view.read_with(vcx, |h, _| h.chat.clone());
        settle(vcx);
        assert_idle(vcx);
        assert!(chat.read_with(vcx, |chat, _| chat.composer_height()) >= 64.0);
    }
}
