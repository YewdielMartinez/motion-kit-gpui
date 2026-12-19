//! `VoiceMessageBubble`: an incoming/outgoing voice message that composes [`WaveformPlayer`], the
//! web `components/voice-message-bubble` (`voice-message-bubble.css`, `engine.ts`, `react.tsx`).
//!
//! - **Bubble** (`voice-message-bubble.css:2-5`): `min(100%, 25rem)` wide; incoming sits left with
//!   `surface-2` and radius `32 32 32 12`, outgoing sits right (`margin-inline-start: auto`) with
//!   `surface-3` and radius `32 32 12 32`.
//! - **Content** (`:3`): a column gap 8, padding `1rem 1.25rem .75rem`; the header (author + the
//!   fixed `Mensaje de voz` caption, pushed right) and the footer (time + delivery status, pushed
//!   right) are 11 px (`:6-10`).
//! - **Player surface** (`:12-13`): the track steps one tone above the bubble, `surface-3` incoming
//!   and `surface-4` outgoing.
//! - **Entrance** (`engine.ts:69-75`): the card grows from its conversational corner with
//!   `scale .88`, `opacity 0`, `blur(12px)` and `y 10` over 0.65 s `SIGNATURE`; empty author /
//!   time / status are hidden (`engine.ts:56-63`).
//!
//! # Differences from the web
//!
//! GPUI cannot scale or blur a card: the entrance keeps the opacity fade and the 10 px rise, and
//! the corner growth is documented but skipped. Delivery is presentation only; the app owns the
//! network. All the state the web reads from `HTMLAudioElement` is supplied by the caller, exactly
//! like [`WaveformPlayer`].
//!
//! ```ignore
//! VoiceMessageBubble::new("msg", &theme)
//!     .direction(VoiceDirection::Outgoing)
//!     .author("Tú")
//!     .timestamp("10:43")
//!     .delivery(VoiceMessageStatus::Read)
//!     .peaks(peaks)
//!     .position(position)
//!     .duration(6.0)
//!     .playing(playing)
//!     .on_toggle(|_, cx| { /* app */ })
//!     .on_seek(|secs, _, cx| { /* app */ })
//! ```

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, ElementId, IntoElement, RenderOnce, SharedString, Styled, Window, div, prelude::*, px,
};
use mk_theme::{Theme, rgb};

use crate::motion::{self, Tween, ease};
use crate::waveform_player::{RateFn, SeekFn, ToggleFn, WaveformPlayer, WaveformStatus};

/// Bubble max width (`width: min(100%, 25rem)`, `voice-message-bubble.css:2`).
pub const BUBBLE_MAX_WIDTH: f32 = 400.0;
/// Content padding (`padding: 1rem 1.25rem .75rem`, `:3`).
pub const BUBBLE_PAD_TOP: f32 = 16.0;
pub const BUBBLE_PAD_X: f32 = 20.0;
pub const BUBBLE_PAD_BOTTOM: f32 = 12.0;
/// Content column gap (`gap: .5rem`, `:3`).
pub const BUBBLE_GAP: f32 = 8.0;
/// The conversational corner (`border-radius: 32px 32px 32px 12px`, `:3,5`).
pub const BUBBLE_RADIUS: f32 = 32.0;
pub const BUBBLE_TAIL_RADIUS: f32 = 12.0;
/// Header / footer text (`font-size: .6875rem`, `:6`) and gap (`gap: .375rem .75rem`, `:6`).
pub const META_FONT_SIZE: f32 = 11.0;
pub const META_GAP: f32 = 12.0;
/// Entrance (`duration: .65, ease: EASE.signature`, `engine.ts:74`).
pub const ENTRANCE_DURATION: Duration = Duration::from_millis(650);
/// Entrance rise in px (`y: 10`, `engine.ts:74`).
pub const ENTRANCE_RISE: f32 = 10.0;

/// Which side the bubble sits on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VoiceDirection {
    /// Left, `surface-2`, tail bottom-left (`voice-message-bubble.css:3`). Default.
    #[default]
    Incoming,
    /// Right, `surface-3`, tail bottom-right (`:5`).
    Outgoing,
}

/// Delivery state (`engine.ts:7`), presentation only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceMessageStatus {
    Sending,
    Sent,
    Delivered,
    Read,
    Failed,
}

impl VoiceMessageStatus {
    /// The visible label (`statusLabels`, `engine.ts:20`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Sending => "Enviando",
            Self::Sent => "Enviado",
            Self::Delivered => "Entregado",
            Self::Read => "Leído",
            Self::Failed => "No enviado",
        }
    }
}

/// The player's accessible name: the app's `label`, else `mensaje de voz de <author>`, else
/// `mensaje de voz` (`engine.ts:66`). Pure, so it is unit tested.
pub fn player_label(label: Option<&str>, author: &str) -> SharedString {
    match label {
        Some(label) if !label.is_empty() => label.to_string().into(),
        _ if !author.is_empty() => format!("mensaje de voz de {author}").into(),
        _ => "mensaje de voz".into(),
    }
}

/// A voice message around a controlled [`WaveformPlayer`].
#[derive(IntoElement)]
pub struct VoiceMessageBubble {
    id: SharedString,
    theme: Theme,
    direction: VoiceDirection,
    author: SharedString,
    timestamp: SharedString,
    caption: SharedString,
    delivery: Option<VoiceMessageStatus>,
    label: Option<SharedString>,
    peaks: Vec<f32>,
    position: f32,
    duration: f32,
    status: WaveformStatus,
    error: Option<SharedString>,
    rate: f32,
    rates: Vec<f32>,
    show_rate: bool,
    bars: usize,
    width: Option<f32>,
    focusable: bool,
    disabled: bool,
    on_toggle: Option<Rc<ToggleFn>>,
    on_seek: Option<Rc<SeekFn>>,
    on_rate: Option<Rc<RateFn>>,
}

impl VoiceMessageBubble {
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            direction: VoiceDirection::Incoming,
            author: SharedString::default(),
            timestamp: SharedString::default(),
            caption: "Mensaje de voz".into(),
            delivery: None,
            label: None,
            peaks: Vec::new(),
            position: 0.0,
            duration: 0.0,
            status: WaveformStatus::Idle,
            error: None,
            rate: 1.0,
            rates: vec![1.0, 1.5, 2.0],
            show_rate: true,
            bars: crate::waveform_player::DEFAULT_BARS,
            width: None,
            focusable: true,
            disabled: false,
            on_toggle: None,
            on_seek: None,
            on_rate: None,
        }
    }

    pub fn direction(mut self, direction: VoiceDirection) -> Self {
        self.direction = direction;
        self
    }

    /// The author name (hidden when empty).
    pub fn author(mut self, author: impl Into<SharedString>) -> Self {
        self.author = author.into();
        self
    }

    /// The visible time (hidden when empty).
    pub fn timestamp(mut self, timestamp: impl Into<SharedString>) -> Self {
        self.timestamp = timestamp.into();
        self
    }

    /// The header caption; the web hard-codes `Mensaje de voz` (`engine.ts:36`).
    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = caption.into();
        self
    }

    /// The delivery state (hidden when `None`).
    pub fn delivery(mut self, status: VoiceMessageStatus) -> Self {
        self.delivery = Some(status);
        self
    }

    /// The player's accessible name; without it, it is derived from the author.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn peaks(mut self, peaks: impl IntoIterator<Item = f32>) -> Self {
        self.peaks = peaks.into_iter().collect();
        self
    }

    pub fn position(mut self, seconds: f32) -> Self {
        self.position = seconds;
        self
    }

    pub fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }

    /// Sets [`WaveformStatus::Playing`] / [`WaveformStatus::Paused`] (last call wins).
    pub fn playing(mut self, playing: bool) -> Self {
        self.status = if playing {
            WaveformStatus::Playing
        } else {
            WaveformStatus::Paused
        };
        self
    }

    pub fn status(mut self, status: WaveformStatus) -> Self {
        self.status = status;
        self
    }

    pub fn error_message(mut self, message: impl Into<SharedString>) -> Self {
        self.status = WaveformStatus::Error;
        self.error = Some(message.into());
        self
    }

    pub fn rate(mut self, rate: f32) -> Self {
        self.rate = rate;
        self
    }

    pub fn rates(mut self, rates: impl IntoIterator<Item = f32>) -> Self {
        self.rates = rates.into_iter().collect();
        self
    }

    pub fn show_rate(mut self, show: bool) -> Self {
        self.show_rate = show;
        self
    }

    pub fn bars(mut self, bars: usize) -> Self {
        self.bars = bars;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_toggle(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    pub fn on_seek(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_seek = Some(Rc::new(f));
        self
    }

    pub fn on_rate(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_rate = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for VoiceMessageBubble {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            theme,
            direction,
            author,
            timestamp,
            caption,
            delivery,
            label,
            peaks,
            position,
            duration,
            status,
            error,
            rate,
            rates,
            show_rate,
            bars,
            width,
            focusable,
            disabled,
            on_toggle,
            on_seek,
            on_rate,
        } = self;
        let c = theme.colors;
        let roles = theme.mk_roles();
        let outgoing = direction == VoiceDirection::Outgoing;
        let bubble_bg = if outgoing {
            rgb(roles.surface_3)
        } else {
            rgb(roles.surface_2)
        };
        let wave_surface = if outgoing {
            rgb(roles.surface_4)
        } else {
            rgb(roles.surface_3)
        };

        let el_id = ElementId::from(id.clone());
        let state_key = ElementId::NamedChild(
            Box::new(el_id.clone()),
            SharedString::new_static("mk-voice-message-entrance"),
        );
        let state = window.use_keyed_state(state_key, cx, |_, _| {
            Tween::new(if motion::reduced_motion() { 1.0 } else { 0.0 })
        });
        state.update(cx, |t, _| t.to(1.0, ENTRANCE_DURATION, ease::SIGNATURE));
        let t = state.read(cx).tick(window).clamp(0.0, 1.0);
        let rise = (1.0 - t) * ENTRANCE_RISE;

        let mut player = WaveformPlayer::new(format!("{id}-player"), &theme)
            .peaks(peaks)
            .position(position)
            .duration(duration)
            .status(status)
            .rate(rate)
            .rates(rates)
            .show_rate(show_rate)
            .bars(bars)
            .surface(wave_surface)
            .focusable(focusable)
            .disabled(disabled)
            .label(player_label(
                label.as_ref().map(|s| s.as_str()),
                author.as_str(),
            ));
        if let Some(error) = error {
            player = player.error_message(error);
        }
        if let Some(width) = width {
            player = player.width(width);
        }
        if let Some(f) = on_toggle.clone() {
            player = player.on_toggle(move |window, cx| f(window, cx));
        }
        if let Some(f) = on_seek.clone() {
            player = player.on_seek(move |secs, window, cx| f(secs, window, cx));
        }
        if let Some(f) = on_rate.clone() {
            player = player.on_rate(move |rate, window, cx| f(rate, window, cx));
        }

        let has_author = !author.is_empty();
        let header = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(META_GAP))
            .text_size(px(META_FONT_SIZE))
            .text_color(c.muted)
            .when(has_author, |d| d.justify_between())
            .when(!has_author, |d| d.justify_end())
            .when(has_author, move |d| {
                d.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(c.text)
                        .child(author),
                )
            })
            .child(div().flex_none().whitespace_nowrap().child(caption));

        let has_time = !timestamp.is_empty();
        let mut footer = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap(px(META_GAP))
            .text_size(px(META_FONT_SIZE))
            .text_color(c.muted);
        if has_time {
            footer = footer.child(div().flex_none().whitespace_nowrap().child(timestamp));
        }
        if let Some(delivery) = delivery {
            footer = footer.child(
                div()
                    .flex_none()
                    .text_color(c.accent)
                    .whitespace_nowrap()
                    .child(delivery.label()),
            );
        }

        let content = div()
            .relative()
            .top(px(rise))
            .opacity(t)
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(BUBBLE_GAP))
            .pt(px(BUBBLE_PAD_TOP))
            .px(px(BUBBLE_PAD_X))
            .pb(px(BUBBLE_PAD_BOTTOM))
            .bg(bubble_bg)
            .rounded_tl(px(BUBBLE_RADIUS))
            .rounded_tr(px(BUBBLE_RADIUS))
            .when(outgoing, |d| {
                d.rounded_br(px(BUBBLE_TAIL_RADIUS))
                    .rounded_bl(px(BUBBLE_RADIUS))
            })
            .when(!outgoing, |d| {
                d.rounded_br(px(BUBBLE_RADIUS))
                    .rounded_bl(px(BUBBLE_TAIL_RADIUS))
            })
            .child(header)
            .child(player)
            .child(footer);

        let root = div()
            .id(el_id)
            .w_full()
            .max_w(px(BUBBLE_MAX_WIDTH))
            .min_w_0()
            .flex()
            .flex_col()
            .font_family(theme.typography.ui_family)
            .text_color(c.text)
            .when(outgoing, |d| d.ml_auto())
            .child(content);

        crate::layout_probe::mark(
            root,
            crate::layout_probe::BoxKind::Region,
            id.to_string(),
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{AnyElement, Context, Render, TestAppContext, Window, div, px};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::BoxKind;
    use crate::motion::testing as mtest;
    use crate::testing;

    #[test]
    fn delivery_labels_match_the_web() {
        assert_eq!(VoiceMessageStatus::Sending.label(), "Enviando");
        assert_eq!(VoiceMessageStatus::Sent.label(), "Enviado");
        assert_eq!(VoiceMessageStatus::Delivered.label(), "Entregado");
        assert_eq!(VoiceMessageStatus::Read.label(), "Leído");
        assert_eq!(VoiceMessageStatus::Failed.label(), "No enviado");
    }

    #[test]
    fn player_label_falls_back_to_the_author() {
        assert_eq!(player_label(Some("nota"), "Ana").as_ref(), "nota");
        assert_eq!(player_label(None, "Ana").as_ref(), "mensaje de voz de Ana");
        assert_eq!(player_label(None, "").as_ref(), "mensaje de voz");
        assert_eq!(player_label(Some(""), "").as_ref(), "mensaje de voz");
    }

    type BuildFn = Box<dyn Fn(&mut Window, &mut Context<Host>) -> AnyElement>;

    struct Host {
        build: BuildFn,
    }

    impl Render for Host {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(520.0))
                .p(px(24.0))
                .child((self.build)(window, cx))
        }
    }

    fn open_host(
        cx: &mut TestAppContext,
        build: impl Fn(&mut Window, &mut Context<Host>) -> AnyElement + 'static,
    ) -> (gpui::Entity<Host>, &mut gpui::VisualTestContext) {
        testing::open_window(cx, |_, _| Host {
            build: Box::new(build),
        })
    }

    #[gpui::test]
    fn bubble_settles_idle_after_the_entrance(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let _r = mtest::reduced_motion_override(false);
        let t = Theme::dark();
        let (_h, vcx) = open_host(cx, move |_, _| {
            VoiceMessageBubble::new("voice", &t)
                .author("Ana")
                .timestamp("10:42")
                .delivery(VoiceMessageStatus::Sent)
                .peaks(vec![0.2, 0.6, 0.9])
                .duration(6.0)
                .bars(20)
                .on_toggle(|_, _| {})
                .on_seek(|_, _, _| {})
                .into_any_element()
        });
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn bubble_passes_layout_audit_and_shows_meta(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let _r = mtest::reduced_motion_override(true);
        let t = Theme::dark();
        let (_h, vcx) = open_host(cx, move |_, _| {
            VoiceMessageBubble::new("voice", &t)
                .author("Ana")
                .timestamp("10:42")
                .delivery(VoiceMessageStatus::Read)
                .peaks(vec![0.2, 0.6, 0.9, 0.4])
                .position(1.0)
                .duration(6.0)
                .bars(24)
                .on_toggle(|_, _| {})
                .on_seek(|_, _, _| {})
                .into_any_element()
        });
        mtest::assert_idle(vcx);
        let frame = measure(vcx, 520.0, 260.0);
        let shown: Vec<&str> = frame.texts.iter().map(|t| t.text.as_str()).collect();
        assert!(shown.contains(&"Leído"), "status text: {shown:?}");
        assert!(shown.contains(&"Ana"), "author text: {shown:?}");
        assert!(shown.contains(&"Mensaje de voz"), "caption: {shown:?}");
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "voice", &[], &mut bad);
        assert!(bad.is_empty(), "layout issues: {bad:?}");
    }

    #[gpui::test]
    fn outgoing_bubble_sits_further_right_than_incoming(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let _r = mtest::reduced_motion_override(true);
        let t = Theme::dark();
        let incoming = move |_: &mut Window, _: &mut Context<Host>| {
            VoiceMessageBubble::new("incoming", &t)
                .author("Ana")
                .timestamp("10:42")
                .duration(6.0)
                .peaks(vec![0.3, 0.8])
                .bars(16)
                .on_toggle(|_, _| {})
                .into_any_element()
        };
        let (_h, vcx) = open_host(cx, incoming);
        let frame = measure(vcx, 520.0, 200.0);
        let left = |label: &str| {
            frame
                .boxes
                .iter()
                .find(|b| b.kind == BoxKind::Region && b.label == label)
                .map(|b| f32::from(b.bounds.origin.x))
        };
        let incoming_x = left("incoming").expect("incoming region");
        assert!(incoming_x < 40.0, "incoming starts left: {incoming_x}");

        let outgoing = move |_: &mut Window, _: &mut Context<Host>| {
            VoiceMessageBubble::new("outgoing", &t)
                .direction(VoiceDirection::Outgoing)
                .author("Tú")
                .timestamp("10:43")
                .delivery(VoiceMessageStatus::Read)
                .duration(6.0)
                .peaks(vec![0.3, 0.8])
                .bars(16)
                .on_toggle(|_, _| {})
                .into_any_element()
        };
        let (_h2, vcx2) = open_host(cx, outgoing);
        let frame2 = measure(vcx2, 520.0, 200.0);
        let outgoing_x = frame2
            .boxes
            .iter()
            .find(|b| b.kind == BoxKind::Region && b.label == "outgoing")
            .map(|b| f32::from(b.bounds.origin.x))
            .expect("outgoing region");
        assert!(
            outgoing_x > incoming_x + 60.0,
            "outgoing pushed right: {outgoing_x} vs {incoming_x}"
        );
    }

    #[gpui::test]
    fn toggle_is_forwarded(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let _r = mtest::reduced_motion_override(true);
        let t = Theme::dark();
        let hits = Rc::new(Cell::new(0));
        let hits2 = hits.clone();
        let (_h, vcx) = open_host(cx, move |_, _| {
            let hits3 = hits2.clone();
            VoiceMessageBubble::new("voice", &t)
                .author("Ana")
                .duration(6.0)
                .peaks(vec![0.2, 0.5])
                .on_toggle(move |_, _| hits3.set(hits3.get() + 1))
                .into_any_element()
        });
        mtest::assert_idle(vcx);
        testing::click_id(vcx, "voice-player-toggle");
        assert_eq!(hits.get(), 1);
    }
}
