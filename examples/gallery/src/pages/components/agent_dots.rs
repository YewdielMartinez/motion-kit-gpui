//! agent-dots page (the web voice-dots control showcase).

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{AgentDots, AgentDotsState, Button};

use crate::app::Gallery;
use crate::pages::P;

pub struct AgentDotsDemo {
    state: AgentDotsState,
}

impl Default for AgentDotsDemo {
    fn default() -> Self {
        Self {
            state: AgentDotsState::Idle,
        }
    }
}

const STATES: [(AgentDotsState, &str, &str); 4] = [
    (AgentDotsState::Idle, "En espera", "Idle"),
    (AgentDotsState::Listening, "Escuchando", "Listening"),
    (AgentDotsState::Thinking, "Pensando", "Thinking"),
    (AgentDotsState::Speaking, "Hablando", "Speaking"),
];

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = p.t;
    let state = g.state::<AgentDotsDemo>().state;

    let mut tabs = div().flex().flex_row().flex_wrap().gap(px(8.0));
    for (value, label, key) in STATES {
        let this = p.this.clone();
        let button = if state == value {
            Button::tonal(format!("ad-tab-{key}"), &t, label)
        } else {
            Button::secondary(format!("ad-tab-{key}"), &t, label)
        }
        .on_click(move |_, _, cx| {
            this.update(cx, |g, cx| {
                g.state::<AgentDotsDemo>().state = value;
                cx.notify();
            });
        });
        tabs = tabs.child(div().flex_none().child(button));
    }

    let stage = div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(12.0))
        .py(px(18.0))
        .child(
            AgentDots::new("ad-main", &t)
                .state(state)
                .size(15.0)
                .simulate_listening(true),
        )
        .child(
            div()
                .text_size(px(13.0))
                .text_color(t.colors.muted)
                .child(state.label()),
        );

    let live = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(tabs)
        .child(stage);

    let mut parallel = p.row(32.0);
    for (value, label, _) in STATES {
        let preview = AgentDots::new(
            match value {
                AgentDotsState::Idle => "ad-p-idle",
                AgentDotsState::Listening => "ad-p-listening",
                AgentDotsState::Thinking => "ad-p-thinking",
                AgentDotsState::Speaking => "ad-p-speaking",
            },
            &t,
        )
        .state(value)
        .size(12.0)
        .simulate_listening(true);
        parallel = parallel.child(p.cell(label, preview));
    }

    let variants = p
        .row(32.0)
        .child(
            p.cell(
                p.tr("Colorido (6)", "Colorful (6)"),
                AgentDots::new("ad-colorful", &t)
                    .state(AgentDotsState::Speaking)
                    .count(6)
                    .size(12.0)
                    .colorful(true),
            ),
        )
        .child(
            p.cell(
                p.tr("Tres puntos · 18 px", "Three dots · 18 px"),
                AgentDots::new("ad-three", &t)
                    .state(AgentDotsState::Listening)
                    .count(3)
                    .size(18.0)
                    .simulate_listening(true),
            ),
        )
        .child(
            p.cell(
                p.tr("Seis puntos · 9 px", "Six dots · 9 px"),
                AgentDots::new("ad-six", &t)
                    .state(AgentDotsState::Thinking)
                    .count(6)
                    .size(9.0),
            ),
        );

    p.section_page(
        p.tr(
            "Puntos que respiran, escuchan, piensan y hablan. Cada punto sigue su altura con un resorte que sube rápido y baja despacio, así cada sílaba rebota. Solo se piden fotogramas mientras el componente está pintado; con movimiento reducido se quedan quietos y el color cuenta el estado.",
            "Dots that breathe, listen, think and speak. Each dot follows its height with a spring that rises fast and falls slower, so every syllable bounces. Frames are asked only while the component is painted; under reduced motion the dots stay still and the colour tells the state.",
        ),
        vec![
            p.example(
                p.tr("Estados", "States"),
                Some(p.tr(
                    "Cambia de estado con los botones. En «Escuchando» el nivel de entrada está simulado como en el playground (0.12 + 0.7·|sen(t/420 ms + i)|); en una app real se pasa setLevel o se analiza el micrófono.",
                    "Switch states with the buttons. In “Listening” the input level is simulated as in the playground (0.12 + 0.7·|sin(t/420 ms + i)|); a real app passes setLevel or analyses the microphone.",
                )),
                live,
                Some("agent-dots"),
            ),
            p.example(
                p.tr("Los cuatro a la vez", "All four at once"),
                None,
                parallel,
                None,
            ),
            p.example(
                p.tr("Color y tamaños", "Colour and sizes"),
                Some(p.tr(
                    "«Colorful» usa los seis colores de gráfica del web; los puntos van de 3 a 6 y el tamaño es libre.",
                    "“Colorful” uses the web's six chart colours; dots go from 3 to 6 and the size is free.",
                )),
                variants,
                None,
            ),
        ],
    )
}
