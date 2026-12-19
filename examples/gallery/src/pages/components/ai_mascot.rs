//! ai-mascot page: the web demo of `components/ai-mascot` — a large, interactive mascot with every
//! mood, both characters and every palette, the sizes it comes in, and a simulated voice level.

use gpui::{AnyElement, ClickEvent, Context, SharedString, Window, div, prelude::*, px};
use mk_ui::{
    AiMascot, AiMascotCharacter, AiMascotPalette, AiMascotState, Button, SegmentedControl, Slider,
};

use crate::app::Gallery;
use crate::pages::P;

pub struct AiMascotDemo {
    state: AiMascotState,
    character: AiMascotCharacter,
    palette: AiMascotPalette,
    level: f32,
    simulate: bool,
    pokes: usize,
}

impl Default for AiMascotDemo {
    fn default() -> Self {
        Self {
            state: AiMascotState::Idle,
            character: AiMascotCharacter::Jelly,
            palette: AiMascotPalette::Aurora,
            level: 0.0,
            simulate: false,
            pokes: 0,
        }
    }
}

fn status_en(state: AiMascotState) -> &'static str {
    match state {
        AiMascotState::Idle => "Resting",
        AiMascotState::Listening => "Listening",
        AiMascotState::Thinking => "Thinking",
        AiMascotState::Typing => "Typing",
        AiMascotState::Speaking => "Speaking",
        AiMascotState::Happy => "Happy",
        AiMascotState::Error => "Something failed",
        AiMascotState::Sleeping => "Asleep",
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let d = g.state::<AiMascotDemo>();
    let state = d.state;
    let character = d.character;
    let palette = d.palette;
    let level = d.level;
    let simulate = d.simulate;
    let pokes = d.pokes;

    // ── Character, palette and state pickers: segmented, as the web demo's `mk-segmented`
    // states (`React.tsx`); the palette is a select there, a segment here.
    let this = p.this.clone();
    let characters = SegmentedControl::new(
        "am-characters",
        t,
        AiMascotCharacter::ALL.map(|c| c.label()),
    )
    .selected(
        AiMascotCharacter::ALL
            .iter()
            .position(|c| *c == character)
            .unwrap_or(0),
    )
    .on_change(move |ix: usize, _: &mut Window, cx: &mut gpui::App| {
        this.update(cx, |g, cx| {
            g.state::<AiMascotDemo>().character = AiMascotCharacter::ALL[ix];
            cx.notify();
        });
    });

    let this = p.this.clone();
    let palettes = SegmentedControl::new("am-palettes", t, AiMascotPalette::ALL.map(|v| v.label()))
        .selected(
            AiMascotPalette::ALL
                .iter()
                .position(|v| *v == palette)
                .unwrap_or(0),
        )
        .on_change(move |ix: usize, _: &mut Window, cx: &mut gpui::App| {
            this.update(cx, |g, cx| {
                g.state::<AiMascotDemo>().palette = AiMascotPalette::ALL[ix];
                cx.notify();
            });
        });

    let this = p.this.clone();
    let states = SegmentedControl::new(
        "am-states",
        t,
        AiMascotState::ALL.map(|v| p.tr(v.status(), status_en(v))),
    )
    .selected(
        AiMascotState::ALL
            .iter()
            .position(|v| *v == state)
            .unwrap_or(0),
    )
    .on_change(move |ix: usize, _: &mut Window, cx: &mut gpui::App| {
        this.update(cx, |g, cx| {
            g.state::<AiMascotDemo>().state = AiMascotState::ALL[ix];
            cx.notify();
        });
    });

    // ── The stage: the big mascot, its status and the interaction hint ───────────────────────
    let this = p.this.clone();
    let on_poke = move |_: &mut Window, cx: &mut gpui::App| {
        this.update(cx, |g, cx| {
            g.state::<AiMascotDemo>().pokes += 1;
            cx.notify();
        });
    };
    let stage = div()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .w_full()
        .min_h(px(260.0))
        .rounded(px(mk_theme::Radius::XL))
        .bg(t.colors.surface_2)
        .overflow_hidden()
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(14.0))
                .child(
                    AiMascot::new("am-main", t)
                        .state(state)
                        .character(character)
                        .palette(Some(palette))
                        .level(level)
                        .simulate_voice(simulate)
                        .size(148.0)
                        .interactive(true)
                        .on_poke(on_poke),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(t.colors.muted)
                        .child(p.tr(state.status(), status_en(state))),
                ),
        )
        .child(
            div()
                .absolute()
                .top(px(12.0))
                .left(px(12.0))
                .flex()
                .items_center()
                .gap(px(7.0))
                .h(px(28.0))
                .px(px(12.0))
                .rounded_full()
                .bg(t.colors.surface_4)
                .child(div().size(px(7.0)).rounded_full().bg(t.colors.muted))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .whitespace_nowrap()
                        .child(p.tr(state.status(), status_en(state))),
                ),
        )
        .child(
            div()
                .absolute()
                .bottom(px(10.0))
                .left(px(0.0))
                .right(px(0.0))
                .text_size(px(12.0))
                .text_color(t.colors.muted)
                .text_center()
                .child(match p.l {
                    crate::i18n::Lang::Es => format!("Tócala y mira cómo salta · {pokes} toques"),
                    crate::i18n::Lang::En => format!("Touch it and watch it hop · {pokes} pokes"),
                }),
        );

    // ── Voice: a slider and the playground's simulated envelope ─────────────────────────────
    let this = p.this.clone();
    let on_level = move |v: f32, _w: &mut Window, cx: &mut gpui::App| {
        this.update(cx, |g, cx| {
            g.state::<AiMascotDemo>().level = v;
            cx.notify();
        });
    };
    let this = p.this.clone();
    let on_simulate = move |_: &ClickEvent, _: &mut Window, cx: &mut gpui::App| {
        this.update(cx, |g, cx| {
            let d = g.state::<AiMascotDemo>();
            d.simulate = !d.simulate;
            cx.notify();
        });
    };
    let voice = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(14.0))
        .child(
            Slider::new("am-level", t)
                .range(0.0, 1.0)
                .value(level)
                .default_value(0.0)
                .step(0.05)
                .width(220.0)
                .format(|v| format!("{v:.2}").into())
                .on_change(on_level),
        )
        .child(
            div()
                .flex_none()
                .text_size(px(12.0))
                .text_color(t.colors.muted)
                .whitespace_nowrap()
                .child(format!("{level:.2}")),
        )
        .child(
            div().flex_none().child(
                Button::secondary(
                    "am-simulate",
                    t,
                    if simulate {
                        "Voz simulada · sí"
                    } else {
                        "Voz simulada · no"
                    },
                )
                .on_click(on_simulate),
            ),
        );

    // ── The same character at avatar sizes, all following the selectors ──────────────────────
    let mut sizes = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(18.0));
    for size in [32.0_f32, 40.0, 48.0, 56.0] {
        sizes = sizes.child(
            div()
                .flex()
                .items_center()
                .gap(px(7.0))
                .child(
                    AiMascot::new(SharedString::from(format!("am-size-{size}")), t)
                        .state(state)
                        .character(character)
                        .palette(Some(palette))
                        .level(level)
                        .simulate_voice(simulate)
                        .size(size),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(11.0))
                        .text_color(t.colors.muted)
                        .whitespace_nowrap()
                        .child(format!("{size:.0}")),
                ),
        );
    }

    // ── The assistant card of the web demo, with a second, small mascot ─────────────────────
    let card = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .p(px(12.0))
        .rounded(px(mk_theme::Radius::XL))
        .bg(t.colors.surface_2)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    AiMascot::new("am-card", t)
                        .state(state)
                        .character(character)
                        .palette(Some(palette))
                        .level(level)
                        .simulate_voice(simulate)
                        .size(44.0),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .whitespace_nowrap()
                                .child("Asistente"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(t.colors.muted)
                                .child(p.tr("En línea", "Online")),
                        ),
                ),
        )
        .child(
            div()
                .rounded(px(mk_theme::Radius::MD))
                .bg(t.colors.surface_4)
                .px(px(12.0))
                .py(px(7.0))
                .text_size(px(13.0))
                .line_height(px(20.0))
                .child(p.tr(
                    "Hola. Pregúntame algo y verás cómo lo piensa.",
                    "Hi. Ask me something and watch it think.",
                )),
        );

    let live = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_start()
                .gap(px(14.0))
                .child(div().flex_1().min_w(px(320.0)).child(stage))
                .child(div().flex_none().w(px(280.0)).child(card)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(t.colors.muted)
                        .child(p.tr("PERSONAJE", "CHARACTER")),
                )
                .child(characters),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(t.colors.muted)
                        .child(p.tr("PALETA", "PALETTE")),
                )
                .child(palettes),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(t.colors.muted)
                        .child(p.tr("ESTADO", "STATE")),
                )
                .child(states),
        )
        .child(voice);

    let all = p
        .row(32.0)
        .child(p.cell(p.tr("Los tamaños", "The sizes"), sizes));

    p.section_page(
        p.tr(
            "Una presencia de asistente con dos personajes. La gelatina es un anillo de 32 muelles: cada toque, salto o cambio de ánimo inyecta velocidad y la onda recorre el cuerpo conservando el volumen, mientras la cara vive en su propio plano y se retrasa. Cada número de la pose es un resorte, así que un cambio de estado parte de donde está el personaje: nada espera a que termine nada. Mientras vive pide un fotograma por fotograma (respirar y parpadear cuentan); con movimiento reducido o animate(false) es una pose quieta y no pide ninguno.",
            "An assistant presence with two characters. The jelly is a ring of 32 springs: every touch, hop or change of mood injects velocity and the wave travels through the body keeping its volume, while the face lives on its own plane and lags behind. Every number of the pose is a spring, so a state change starts from wherever the character is: nothing waits for anything. While alive it asks for a frame every frame (breathing and blinking count); under reduced motion or animate(false) it is a still pose and asks for none.",
        ),
        vec![
            p.example(
                p.tr("La mascota", "The mascot"),
                Some(p.tr(
                    "Toca la gelatina: se hunde donde la tocas, salta, sonríe y suelta destellos. Cambia de personaje, paleta y estado; el nivel de voz (o la voz simulada del playground) mueve «Escucha» y «Habla».",
                    "Touch the jelly: it sinks where you press, hops, smiles and sparkles. Switch character, palette and state; the voice level (or the playground's simulated voice) moves “Listening” and “Speaking”.",
                )),
                live,
                Some("ai-mascot"),
            ),
            p.example(
                p.tr("Avatar de chat", "Chat avatar"),
                Some(p.tr(
                    "Desde 24 px hasta 200 o más: el goo y el tamaño óptico de la cara se ajustan solos, así que sigue nítida a tamaño de avatar.",
                    "From 24 px to 200 or more: the goo and the face's optical size adjust themselves, so it stays crisp at avatar size.",
                )),
                all,
                None,
            ),
        ],
    )
}
