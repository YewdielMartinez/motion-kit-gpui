//! waveform-player page: the web audio demo (one synthesized sound) with simulated playback.
//!
//! The kit never decodes audio, so the page runs a 50 ms timer that advances the controlled
//! `position` while the demo is playing, mirroring what an `HTMLAudioElement` would report.

use std::time::Duration;

use gpui::{AnyElement, App, Context, Entity, FontWeight, Window, div, prelude::*, px};

use crate::app::Gallery;
use crate::pages::P;
use mk_theme::Theme;
use mk_ui::{WaveformPlayer, WaveformStatus};

/// The web demo's precomputed peaks (`apps/playground/src/demos/waveform-player/audio.ts:4`).
pub const PEAKS: [f32; 72] = [
    0.309, 0.854, 0.999, 0.950, 0.473, 0.026, 0.312, 0.852, 1.000, 0.949, 0.474, 0.027, 0.305,
    0.859, 1.000, 0.953, 0.473, 0.025, 0.307, 0.853, 0.999, 0.949, 0.468, 0.026, 0.307, 0.859,
    0.999, 0.950, 0.473, 0.025, 0.307, 0.861, 1.000, 0.948, 0.470, 0.026, 0.307, 0.859, 1.000,
    0.950, 0.467, 0.024, 0.305, 0.859, 1.000, 0.953, 0.473, 0.025, 0.310, 0.855, 1.000, 0.951,
    0.467, 0.025, 0.306, 0.859, 1.000, 0.954, 0.469, 0.024, 0.305, 0.859, 1.000, 0.953, 0.473,
    0.025, 0.307, 0.853, 0.999, 0.949, 0.468, 0.026,
];

const DURATION: f32 = 6.0;

struct WaveformDemo {
    position: f32,
    playing: bool,
    rate: f32,
    run: u64,
}

impl Default for WaveformDemo {
    fn default() -> Self {
        Self {
            position: 0.0,
            playing: false,
            rate: 1.0,
            run: 0,
        }
    }
}

fn spawn_play(this: Entity<Gallery>, run: u64, cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(50))
                .await;
            let cont = this
                .update(cx, |g, cx| {
                    if g.page.id() != "waveform-player" {
                        g.state::<WaveformDemo>().playing = false;
                        return false;
                    }
                    let d = g.state::<WaveformDemo>();
                    if d.run != run || !d.playing {
                        return false;
                    }
                    d.position = (d.position + 0.05 * d.rate).min(DURATION);
                    if d.position >= DURATION {
                        d.playing = false;
                    }
                    cx.notify();
                    d.playing
                })
                .unwrap_or(false);
            if !cont {
                break;
            }
        }
    })
    .detach();
}

fn status_of(position: f32, playing: bool) -> WaveformStatus {
    if playing {
        WaveformStatus::Playing
    } else if position >= DURATION {
        WaveformStatus::Ended
    } else if position > 0.0 {
        WaveformStatus::Paused
    } else {
        WaveformStatus::Ready
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let d = g.state::<WaveformDemo>();
    let (position, playing, rate) = (d.position, d.playing, d.rate);
    let status = status_of(position, playing);
    let status_text = match status {
        WaveformStatus::Playing => p.tr("Reproduciendo", "Playing"),
        WaveformStatus::Ended => p.tr("Prueba finalizada", "Test finished"),
        WaveformStatus::Paused => p.tr("En pausa", "Paused"),
        WaveformStatus::Error => p.tr("Error al cargar", "Load error"),
        _ => p.tr("Listo para escuchar", "Ready to listen"),
    };

    let this = p.this.clone();
    let on_toggle = move |_w: &mut Window, cx: &mut App| {
        let run = this.update(cx, |g, cx| {
            let d = g.state::<WaveformDemo>();
            if d.playing {
                d.playing = false;
                cx.notify();
                None
            } else {
                if d.position >= DURATION {
                    d.position = 0.0;
                }
                d.playing = true;
                d.run = d.run.wrapping_add(1);
                let run = d.run;
                cx.notify();
                Some(run)
            }
        });
        if let Some(run) = run {
            spawn_play(this.clone(), run, cx);
        }
    };
    let this = p.this.clone();
    let on_seek = move |secs: f32, _w: &mut Window, cx: &mut App| {
        this.update(cx, |g, cx| {
            let d = g.state::<WaveformDemo>();
            d.position = secs;
            if secs < DURATION && !d.playing {
                // Seeking away from the end leaves it paused, like the web engine.
                d.playing = false;
            }
            cx.notify();
        });
    };
    let rates = [1.0f32, 1.5, 2.0];
    let this = p.this.clone();
    let on_rate = move |next: f32, _w: &mut Window, cx: &mut App| {
        this.update(cx, |g, cx| {
            g.state::<WaveformDemo>().rate = next;
            cx.notify();
        });
    };

    let header = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(10.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.colors.accent)
                .child("AUDIO · 01"),
        )
        .child(
            div()
                .text_size(px(26.0))
                .font_weight(FontWeight::MEDIUM)
                .child(p.tr("Un momento para ti", "A moment for you")),
        )
        .child(
            div()
                .max_w(px(560.0))
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(t.colors.muted)
                .child(p.tr(
                    "Una pausa breve. Recorre el sonido, cambia el ritmo y vuelve a escucharlo.",
                    "A short pause. Scan the sound, change the pace and listen again.",
                )),
        );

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
            "Sonido de prueba original sintetizado · sin voz humana",
            "Original synthesized test sound · no human voice",
        )))
        .child(div().flex_none().whitespace_nowrap().child(status_text));

    let live = div()
        .w_full()
        .max_w(px(608.0))
        .flex()
        .flex_col()
        .gap(px(24.0))
        .child(header)
        .child(
            WaveformPlayer::new("wave-demo", t)
                .peaks(PEAKS)
                .position(position)
                .duration(DURATION)
                .status(status)
                .rate(rate)
                .rates(rates)
                .bars(56)
                .width(520.0)
                .label(p.tr("sonido de prueba sintetizado", "synthesized test sound"))
                .on_toggle(on_toggle)
                .on_seek(on_seek)
                .on_rate(on_rate),
        )
        .child(footer);

    p.section_page(
        p.tr(
            "Reproductor controlado con onda de barras redondeadas, cabezal recortado y búsqueda por clic, arrastre o teclado. El kit no descodifica audio: la página simula la reproducción con un temporizador de 50 ms, como haría un HTMLAudioElement.",
            "A controlled player with a rounded-bar waveform, a cut-out head and seeking by click, drag or keyboard. The kit does not decode audio: the page simulates playback with a 50 ms timer, as an HTMLAudioElement would.",
        ),
        vec![
            p.example(
                p.tr("En vivo", "Live"),
                Some(p.tr(
                    "Pulsa reproducir y deja que el cabezal cruce las barras; cambia la velocidad o busca un instante.",
                    "Press play and let the head cross the bars; change the pace or seek to an instant.",
                )),
                showcase(t, live),
                Some("waveform-player"),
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
