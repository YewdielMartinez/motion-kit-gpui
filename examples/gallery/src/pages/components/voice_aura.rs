//! voice-aura page: the web `voice-aura` demo (a voice-assistant card whose colour field rises
//! from the bottom, state and palette controls, level / speed / expressiveness sliders, show and
//! hide).

use gpui::{AnyElement, ClickEvent, Context, Window, div, prelude::*, px};
use mk_theme::{Mode, Theme, rgb};
use mk_ui::{
    Button, Icon, IconButton, SegmentedControl, Slider, VoiceAura, VoiceAuraColors, VoiceAuraState,
};

use crate::app::Gallery;
use crate::pages::P;

struct VoiceAuraDemo {
    state: VoiceAuraState,
    visible: bool,
    level: f32,
    speed: f32,
    expressiveness: f32,
    spectrum: bool,
}

impl Default for VoiceAuraDemo {
    fn default() -> Self {
        Self {
            state: VoiceAuraState::Idle,
            visible: true,
            level: 0.45,
            speed: 1.0,
            expressiveness: 0.6,
            spectrum: false,
        }
    }
}

const STATES: [(VoiceAuraState, &str, &str); 4] = [
    (VoiceAuraState::Idle, "Reposo", "Idle"),
    (VoiceAuraState::Listening, "Escucha", "Listen"),
    (VoiceAuraState::Thinking, "Piensa", "Think"),
    (VoiceAuraState::Speaking, "Habla", "Speak"),
];

fn line(state: VoiceAuraState, p: &P) -> &'static str {
    match state {
        VoiceAuraState::Idle => p.tr("¿En qué te ayudo hoy?", "How can I help you today?"),
        VoiceAuraState::Listening => p.tr("Te escucho…", "I'm listening…"),
        VoiceAuraState::Thinking => p.tr("Revisando tu agenda…", "Checking your calendar…"),
        VoiceAuraState::Speaking => p.tr(
            "Mañana a las 9 tienes la revisión con Ana. Te dejé la agenda lista.",
            "Tomorrow at 9 you have the review with Ana. I left the agenda ready.",
        ),
    }
}

fn status(state: VoiceAuraState, p: &P) -> &'static str {
    match state {
        VoiceAuraState::Idle => p.tr("En espera", "Standing by"),
        VoiceAuraState::Listening => p.tr("Escuchando", "Listening"),
        VoiceAuraState::Thinking => p.tr("Pensando", "Thinking"),
        VoiceAuraState::Speaking => p.tr("Hablando", "Speaking"),
    }
}

/// `--mk-chart-1, --mk-chart-7, --mk-chart-5`: the web demo's second palette.
fn spectrum_colors() -> VoiceAuraColors {
    VoiceAuraColors::new(rgb(0x3987E5), rgb(0x9085E9), rgb(0xE87BA4))
}

fn palette(d: &VoiceAuraDemo) -> Option<VoiceAuraColors> {
    d.spectrum.then(spectrum_colors)
}

fn stage(t: &Theme, p: &P, d: &VoiceAuraDemo, id: &'static str, line_size: f32) -> AnyElement {
    let c = t.colors;
    let live = matches!(
        d.state,
        VoiceAuraState::Listening | VoiceAuraState::Speaking
    );
    let dot = if live { c.accent } else { c.muted };
    let this = p.this.clone();
    let mic = move |_: &ClickEvent, _: &mut Window, cx: &mut gpui::App| {
        this.update(cx, |g, cx| {
            let d = g.state::<VoiceAuraDemo>();
            d.state = if d.state == VoiceAuraState::Listening {
                VoiceAuraState::Idle
            } else {
                VoiceAuraState::Listening
            };
            d.visible = true;
            cx.notify();
        });
    };

    let mut aura = VoiceAura::new(gpui::ElementId::Name(format!("{id}-aura").into()), t)
        .state(d.state)
        .level(d.level)
        .speed(d.speed)
        .expressiveness(d.expressiveness)
        .visible(d.visible);
    if let Some(colors) = palette(d) {
        aura = aura.colors(colors);
    }

    div()
        .relative()
        .w_full()
        .h(px(360.0))
        .overflow_hidden()
        .rounded(px(32.0))
        .border_1()
        .border_color(c.outline_soft)
        .bg(c.surface_1)
        .child(aura)
        .child(
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .h_full()
                .p(px(24.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(14.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(c.muted)
                                .child(p.tr("Asistente", "Assistant")),
                        )
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .h(px(32.0))
                                .px(px(14.0))
                                .rounded_full()
                                .bg(c.surface_2)
                                .child(div().flex_none().size(px(8.0)).rounded_full().bg(dot))
                                .child(
                                    div()
                                        .flex_none()
                                        .whitespace_nowrap()
                                        .text_size(px(13.0))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(c.text)
                                        .child(status(d.state, p)),
                                ),
                        ),
                )
                .child(
                    div().flex_1().flex().items_center().child(
                        // `max-width: 20ch` (`demo.css:81-89`): the line takes the row up to it
                        // instead of shrinking to its longest word.
                        div()
                            .flex_1()
                            .min_w_0()
                            .max_w(px(380.0))
                            .text_size(px(line_size))
                            .line_height(px(line_size * 1.12))
                            .text_color(c.text)
                            .child(line(d.state, p)),
                    ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(12.0))
                        .child({
                            let button = IconButton::new(format!("{id}-mic"), t, Icon::Mic)
                                // `.aura-demo__mic`: 4rem round glass button.
                                .size(64.0)
                                .glass(true)
                                .tooltip(p.tr(
                                    "Micrófono (simulado en la galería)",
                                    "Microphone (simulated in the gallery)",
                                ))
                                .on_click(mic);
                            if d.state == VoiceAuraState::Listening {
                                button.active(true)
                            } else {
                                button
                            }
                        }),
                ),
        )
        .into_any_element()
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    let d = g.state::<VoiceAuraDemo>();
    let state = d.state;
    let visible = d.visible;
    let level = d.level;
    let speed = d.speed;
    let expressiveness = d.expressiveness;
    let spectrum = d.spectrum;

    let this = p.this.clone();
    let choose_state = move |ix: usize, _: &mut Window, cx: &mut gpui::App| {
        this.update(cx, |g, cx| {
            g.state::<VoiceAuraDemo>().state = STATES[ix].0;
            cx.notify();
        });
    };
    let this = p.this.clone();
    let choose_palette = move |ix: usize, _: &mut Window, cx: &mut gpui::App| {
        this.update(cx, |g, cx| {
            g.state::<VoiceAuraDemo>().spectrum = ix == 1;
            cx.notify();
        });
    };
    let this = p.this.clone();
    let toggle_visible = move |_: &ClickEvent, _: &mut Window, cx: &mut gpui::App| {
        this.update(cx, |g, cx| {
            let d = g.state::<VoiceAuraDemo>();
            d.visible = !d.visible;
            cx.notify();
        });
    };
    let set_level = {
        let this = p.this.clone();
        move |v: f32, _: &mut Window, cx: &mut gpui::App| {
            this.update(cx, |g, cx| {
                g.state::<VoiceAuraDemo>().level = v;
                cx.notify();
            });
        }
    };
    let set_speed = {
        let this = p.this.clone();
        move |v: f32, _: &mut Window, cx: &mut gpui::App| {
            this.update(cx, |g, cx| {
                g.state::<VoiceAuraDemo>().speed = v;
                cx.notify();
            });
        }
    };
    let set_expressiveness = {
        let this = p.this.clone();
        move |v: f32, _: &mut Window, cx: &mut gpui::App| {
            this.update(cx, |g, cx| {
                g.state::<VoiceAuraDemo>().expressiveness = v;
                cx.notify();
            });
        }
    };

    let state_tabs =
        SegmentedControl::new("aura-states", &t, STATES.map(|(_, es, en)| p.tr(es, en)))
            .selected(STATES.iter().position(|(s, _, _)| *s == state).unwrap_or(0))
            .on_change(choose_state);
    let palette_tabs = SegmentedControl::new(
        "aura-palette",
        &t,
        [p.tr("Tema", "Theme"), p.tr("Espectro", "Spectrum")],
    )
    .selected(if spectrum { 1 } else { 0 })
    .on_change(choose_palette);

    let controls = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(div().flex_none().child(state_tabs))
                .child(div().flex_none().child(palette_tabs)),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(24.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .min_w(px(220.0))
                        .flex_1()
                        .child(
                            div()
                                .whitespace_nowrap()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(c.muted)
                                .child(p.tr("Nivel de voz", "Voice level")),
                        )
                        .child(
                            Slider::new("aura-level", &t)
                                .range(0.0, 1.0)
                                .step(0.01)
                                .value(level)
                                .width(240.0)
                                .format(|v| format!("{v:.2}").into())
                                .on_change(set_level),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .min_w(px(220.0))
                        .flex_1()
                        .child(
                            div()
                                .whitespace_nowrap()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(c.muted)
                                .child(p.tr("Velocidad", "Speed")),
                        )
                        .child(
                            Slider::new("aura-speed", &t)
                                .range(0.0, 3.0)
                                .step(0.1)
                                .value(speed)
                                .width(240.0)
                                .format(|v| format!("{v:.1}×").into())
                                .on_change(set_speed),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .min_w(px(220.0))
                        .flex_1()
                        .child(
                            div()
                                .whitespace_nowrap()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(c.muted)
                                .child(p.tr("Expresividad", "Expressiveness")),
                        )
                        .child(
                            Slider::new("aura-expressiveness", &t)
                                .range(0.0, 1.0)
                                .step(0.05)
                                .value(expressiveness)
                                .width(240.0)
                                .format(|v| format!("{v:.2}").into())
                                .on_change(set_expressiveness),
                        ),
                )
                .child(
                    div().flex_none().child(
                        Button::secondary(
                            "aura-visible",
                            &t,
                            if visible {
                                p.tr("Ocultar", "Hide")
                            } else {
                                p.tr("Mostrar", "Show")
                            },
                        )
                        .on_click(toggle_visible),
                    ),
                ),
        )
        .child(
            div().max_w(px(680.0)).text_size(px(13.0)).line_height(px(20.0)).text_color(c.muted).child(
                p.tr(
                    "El aura es decorativa y vive bajo el contenido. El nivel se mueve con el deslizador; el micrófono simula el estado de escucha (la galería no captura audio). Al cambiar de estado, tamaño, apertura y ritmo se suavizan y los colores se funden en 0,9 s.",
                    "The aura is decorative and lives under the content. The level follows the slider; the microphone simulates the listening state (the gallery does not capture audio). On a state change, size, spread and tempo ease and the colours crossfade over 0.9 s.",
                ),
            ),
        );

    let live = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(stage(&t, p, d, "aura-live", 30.0))
        .child(controls);

    // The four states side by side.
    let mut states_grid = p.row(20.0);
    for (value, label, _) in STATES {
        let preview = div()
            .relative()
            .w(px(260.0))
            .h(px(150.0))
            .overflow_hidden()
            .rounded(px(24.0))
            .border_1()
            .border_color(c.outline_soft)
            .bg(c.surface_1)
            .child(
                VoiceAura::new(
                    gpui::ElementId::Name(format!("aura-state-{}", value.index()).into()),
                    &t,
                )
                .state(value)
                .level(0.7)
                .height(0.75)
                .animate(false),
            )
            .child(
                div().relative().p(px(14.0)).child(
                    div()
                        .whitespace_nowrap()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(c.text)
                        .child(p.tr(
                            label,
                            match value {
                                VoiceAuraState::Idle => "Idle",
                                VoiceAuraState::Listening => "Listen",
                                VoiceAuraState::Thinking => "Think",
                                VoiceAuraState::Speaking => "Speak",
                            },
                        )),
                ),
            )
            .into_any_element();
        states_grid = states_grid.child(p.cell(p.tr(label, label), preview));
    }

    // Colours and height.
    let mono = VoiceAuraColors::monochrome(t.mode == Mode::Light);
    let palette_demo = p
        .row(20.0)
        .child(
            p.cell(
                p.tr("Paleta del tema", "Theme palette"),
                div()
                    .relative()
                    .w(px(260.0))
                    .h(px(150.0))
                    .overflow_hidden()
                    .rounded(px(24.0))
                    .bg(c.surface_1)
                    .child(
                        VoiceAura::new("aura-p-theme", &t)
                            .state(VoiceAuraState::Speaking)
                            .level(0.8)
                            .height(0.8)
                            .animate(false),
                    ),
            ),
        )
        .child(
            p.cell(
                p.tr("Espectro", "Spectrum"),
                div()
                    .relative()
                    .w(px(260.0))
                    .h(px(150.0))
                    .overflow_hidden()
                    .rounded(px(24.0))
                    .bg(c.surface_1)
                    .child(
                        VoiceAura::new("aura-p-spectrum", &t)
                            .state(VoiceAuraState::Speaking)
                            .level(0.8)
                            .height(0.8)
                            .animate(false)
                            .colors(spectrum_colors()),
                    ),
            ),
        )
        .child(
            p.cell(
                p.tr("Monocroma", "Monochrome"),
                div()
                    .relative()
                    .w(px(260.0))
                    .h(px(150.0))
                    .overflow_hidden()
                    .rounded(px(24.0))
                    .bg(c.surface_1)
                    .child(
                        VoiceAura::new("aura-p-mono", &t)
                            .state(VoiceAuraState::Thinking)
                            .level(0.6)
                            .height(0.8)
                            .animate(false)
                            .colors(mono),
                    ),
            ),
        )
        .child(
            p.cell(
                p.tr("Altura 35 %", "Height 35 %"),
                div()
                    .relative()
                    .w(px(260.0))
                    .h(px(150.0))
                    .overflow_hidden()
                    .rounded(px(24.0))
                    .bg(c.surface_1)
                    .child(
                        VoiceAura::new("aura-p-low", &t)
                            .state(VoiceAuraState::Listening)
                            .level(0.9)
                            .height(0.35)
                            .animate(false),
                    ),
            ),
        );

    p.section_page(
        p.tr(
            "Un campo de color vivo anclado al borde inferior de su contenedor, como el aura de un asistente de voz. Cinco manchas suaves y un suelo brillante derivan a su propio ritmo; el nivel de la voz sube, aviva, hincha desde el centro y acelera el campo. Respira en reposo, escucha, piensa y habla, y funde colores en 0,9 s al cambiar de estado. Es decorativa: nunca recibe clics y vive bajo el contenido.",
            "A living colour field anchored to the bottom edge of its container, like a voice assistant's aura. Five soft blobs and a bright floor drift on their own clock; the voice's level lifts, brightens, swells from the centre and speeds the field up. It breathes at rest, listens, thinks and speaks, and crossfades colours over 0.9 s on a state change. Decorative: it never takes clicks and lives under the content.",
        ),
        vec![
            p.example(
                p.tr("Demo", "Demo"),
                Some(p.tr(
                    "Cambia de estado, de paleta y mueve el nivel. «Ocultar» la hunde con la curva blur-away (0,55 s) y «Mostrar» la sube desde abajo (curva pop, 0,9 s); ambas se pueden interrumpir. Con movimiento reducido queda un degradado quieto cuya altura sigue el nivel.",
                    "Switch states and palette, and move the level. “Hide” sinks it with the blur-away curve (0.55 s) and “Show” rises it from the bottom (pop curve, 0.9 s); both can be interrupted. Under reduced motion a still gradient remains whose height follows the level.",
                )),
                live,
                Some("voice-aura"),
            ),
            p.example(
                p.tr("Los cuatro estados", "The four states"),
                Some(p.tr(
                    "Reposo respira despacio; escucha junta las manchas en una columna; piensa es un brillo lento que las recorre; habla las abre a lo ancho con una onda.",
                    "Idle breathes slowly; listening gathers the blobs into a column; thinking is a slow shimmer that travels across them; speaking spreads them wide with a ripple.",
                )),
                states_grid,
                None,
            ),
            p.example(
                p.tr("Colores y altura", "Colours and height"),
                Some(p.tr(
                    "Por defecto usa el acento y los secundario/terciario del tema; en OLED es monocroma. Cualquier paleta de hasta tres colores se pasa con `colors` o `state_colors`, y `height` fija su fracción del contenedor.",
                    "By default it uses the theme's accent and its secondary/tertiary; in OLED it is monochrome. Any palette of up to three colours is passed with `colors` or `state_colors`, and `height` sets its fraction of the container.",
                )),
                palette_demo,
                None,
            ),
        ],
    )
}
