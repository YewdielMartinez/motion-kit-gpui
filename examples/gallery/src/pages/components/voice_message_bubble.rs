//! voice-message-bubble page: the web conversation demo (incoming + outgoing), with simulated
//! playback per bubble and a button that re-plays the entrance.

use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Entity, FontWeight, SharedString, Window, div, prelude::*, px,
};

use super::waveform_player::PEAKS;
use crate::app::Gallery;
use crate::pages::P;
use mk_theme::Theme;
use mk_ui::{VoiceDirection, VoiceMessageBubble, VoiceMessageStatus, WaveformStatus};

const DURATION: f32 = 6.0;

#[derive(Clone, Copy)]
struct Play {
    position: f32,
    playing: bool,
    rate: f32,
    run: u64,
}

impl Default for Play {
    fn default() -> Self {
        Self {
            position: 0.0,
            playing: false,
            rate: 1.0,
            run: 0,
        }
    }
}

#[derive(Default)]
struct VoiceDemo {
    incoming: Play,
    outgoing: Play,
    revision: u32,
}

fn play_mut(g: &mut Gallery, outgoing: bool) -> &mut Play {
    let d = g.state::<VoiceDemo>();
    if outgoing {
        &mut d.outgoing
    } else {
        &mut d.incoming
    }
}

fn status_of(play: Play) -> WaveformStatus {
    if play.playing {
        WaveformStatus::Playing
    } else if play.position >= DURATION {
        WaveformStatus::Ended
    } else if play.position > 0.0 {
        WaveformStatus::Paused
    } else {
        WaveformStatus::Ready
    }
}

fn spawn_play(this: Entity<Gallery>, outgoing: bool, run: u64, cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(50))
                .await;
            let cont = this
                .update(cx, |g, cx| {
                    if g.page.id() != "voice-message-bubble" {
                        play_mut(g, outgoing).playing = false;
                        return false;
                    }
                    let play = play_mut(g, outgoing);
                    if play.run != run || !play.playing {
                        return false;
                    }
                    play.position = (play.position + 0.05 * play.rate).min(DURATION);
                    if play.position >= DURATION {
                        play.playing = false;
                    }
                    cx.notify();
                    play.playing
                })
                .unwrap_or(false);
            if !cont {
                break;
            }
        }
    })
    .detach();
}

fn toggle_handler(this: Entity<Gallery>, outgoing: bool) -> impl Fn(&mut Window, &mut App) {
    move |_w: &mut Window, cx: &mut App| {
        let run = this.update(cx, |g, cx| {
            let play = play_mut(g, outgoing);
            if play.playing {
                play.playing = false;
                cx.notify();
                None
            } else {
                if play.position >= DURATION {
                    play.position = 0.0;
                }
                play.playing = true;
                play.run = play.run.wrapping_add(1);
                let run = play.run;
                cx.notify();
                Some(run)
            }
        });
        if let Some(run) = run {
            spawn_play(this.clone(), outgoing, run, cx);
        }
    }
}

fn seek_handler(this: Entity<Gallery>, outgoing: bool) -> impl Fn(f32, &mut Window, &mut App) {
    move |secs: f32, _w: &mut Window, cx: &mut App| {
        this.update(cx, |g, cx| {
            play_mut(g, outgoing).position = secs;
            cx.notify();
        });
    }
}

fn rate_handler(this: Entity<Gallery>, outgoing: bool) -> impl Fn(f32, &mut Window, &mut App) {
    move |next: f32, _w: &mut Window, cx: &mut App| {
        this.update(cx, |g, cx| {
            play_mut(g, outgoing).rate = next;
            cx.notify();
        });
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let d = g.state::<VoiceDemo>();
    let (incoming, outgoing, revision) = (d.incoming, d.outgoing, d.revision);
    let this = p.this.clone();

    let bubble = |side: SharedString,
                  author: SharedString,
                  time: SharedString,
                  outgoing_side: bool,
                  play: Play,
                  delivery: Option<VoiceMessageStatus>| {
        let mut b = VoiceMessageBubble::new(format!("voice-{side}-{revision}"), t)
            .direction(if outgoing_side {
                VoiceDirection::Outgoing
            } else {
                VoiceDirection::Incoming
            })
            .author(author)
            .timestamp(time)
            .status(status_of(play))
            .peaks(PEAKS)
            .position(play.position)
            .duration(DURATION)
            .rate(play.rate)
            .bars(40)
            .label(if outgoing_side {
                p.tr("prueba de sonido saliente", "outgoing test sound")
            } else {
                p.tr("prueba de sonido entrante", "incoming test sound")
            })
            .on_toggle(toggle_handler(this.clone(), outgoing_side))
            .on_seek(seek_handler(this.clone(), outgoing_side))
            .on_rate(rate_handler(this.clone(), outgoing_side));
        if let Some(delivery) = delivery {
            b = b.delivery(delivery);
        }
        b
    };

    let messages = div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(20.0))
        .w_full()
        .child(bubble(
            "in".into(),
            p.tr("Estudio", "Studio").into(),
            "10:42".into(),
            false,
            incoming,
            None,
        ))
        .child(bubble(
            "out".into(),
            p.tr("Tú", "You").into(),
            "10:43".into(),
            true,
            outgoing,
            Some(VoiceMessageStatus::Read),
        ));

    let header = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(10.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.colors.accent)
                .child(p.tr("CONVERSACIÓN · 02", "CONVERSATION · 02")),
        )
        .child(
            div()
                .text_size(px(26.0))
                .font_weight(FontWeight::MEDIUM)
                .child(p.tr(
                    "Un mensaje que puedes escuchar",
                    "A message you can listen to",
                )),
        )
        .child(
            div()
                .max_w(px(560.0))
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(t.colors.muted)
                .child(p.tr(
                    "Dos direcciones, el mismo control: reproduce y busca un momento sin salir de la conversación.",
                    "Two directions, one control: play and seek an instant without leaving the conversation.",
                )),
        );

    let this = p.this.clone();
    let replay = move |_: &gpui::ClickEvent, _w: &mut Window, cx: &mut App| {
        this.update(cx, |g, cx| {
            let d = g.state::<VoiceDemo>();
            d.incoming = Play::default();
            d.outgoing = Play::default();
            d.revision = d.revision.wrapping_add(1);
            cx.notify();
        });
    };

    let action = mk_ui::Pill::new("voice-replay", t)
        .label(p.tr("Volver a mostrar mensajes ↗", "Show messages again ↗"))
        .on_click(replay);

    let footer = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(16.0))
        .pt(px(16.0))
        .border_t_1()
        .border_color(t.colors.outline_soft)
        .text_size(px(11.0))
        .text_color(t.colors.muted)
        .child(div().min_w_0().flex_1().child(p.tr(
            "Ambos mensajes usan un sonido de prueba sintetizado · sin voz humana",
            "Both messages use a synthesized test sound · no human voice",
        )))
        .child(
            div()
                .flex_none()
                .whitespace_nowrap()
                .child(p.tr("Archivo local · 6 s", "Local file · 6 s")),
        );

    let live = div()
        .w_full()
        .max_w(px(608.0))
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(header)
        .child(messages)
        .child(div().flex().child(action))
        .child(footer);

    p.section_page(
        p.tr(
            "Burbuja entrante o saliente con autor, hora y estado de entrega, que compone el reproductor de onda. Los mensajes vacíos se ocultan; la burbuja crece desde su esquina conversacional en 0,65 s SIGNATURE (aquí sin escala ni desenfoque, que GPUI no aplica).",
            "An incoming or outgoing bubble with author, time and delivery status that composes the waveform player. Empty fields hide; the bubble grows from its conversational corner over 0.65 s SIGNATURE (here without scale or blur, which GPUI cannot apply).",
        ),
        vec![
            p.example(
                p.tr("En vivo", "Live"),
                Some(p.tr(
                    "Cada mensaje simula su propia reproducción; «Volver a mostrar» reinicia el tiempo y relanza la entrada.",
                    "Each message simulates its own playback; “Show again” resets the time and replays the entrance.",
                )),
                showcase(t, live),
                Some("voice-message-bubble"),
            ),
        ],
    )
}

/// The demo sits on the page surface (`surface_0`) as on the web playground, so the track's
/// `--mk-wave-surface` (and the bubbles' `surface-2/3`) read against it instead of matching the
/// gallery card.
fn showcase(t: &Theme, inner: impl IntoElement) -> impl IntoElement {
    div()
        .w_full()
        .rounded(px(32.0))
        .border_1()
        .border_color(t.colors.outline_soft)
        .bg(t.colors.surface_0)
        .p(px(24.0))
        .child(inner)
}
