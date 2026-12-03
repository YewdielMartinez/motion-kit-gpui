//! radial_meter page.

use std::time::Instant;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::radial_meter::{RadialLegendPlacement, RadialMeter, RadialRing};
use mk_ui::{Button, NumberFormat, motion};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
pub struct RadialMeterPageState {
    preset_ix: usize,
    entered_at: Option<Instant>,
    selected_ring: Option<usize>,
}

const PRESETS: [([f32; 3], f32); 3] = [
    ([72.0, 56.0, 84.0], 72.0),
    ([92.0, 78.0, 64.0], 88.0),
    ([48.0, 90.0, 76.0], 46.0),
];

fn sample_rings(p: &P, vals: [f32; 3]) -> Vec<RadialRing> {
    vec![
        RadialRing::new("create", p.tr("Crear", "Create"), vals[0], 100.0),
        RadialRing::new("learn", p.tr("Aprender", "Learn"), vals[1], 100.0),
        RadialRing::new("ship", p.tr("Publicar", "Ship"), vals[2], 100.0),
    ]
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let st = g.state::<RadialMeterPageState>();
    let (ring_vals, single_val) = PRESETS[st.preset_ix % PRESETS.len()];
    let entered_at = st.entered_at;
    let selected_ring = st.selected_ring;
    let rings = sample_rings(p, ring_vals);

    let this_anim = p.this.clone();
    let this_replay = p.this.clone();
    let this_sel_bottom = p.this.clone();
    let this_sel_side = p.this.clone();

    let controls = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap(px(8.0))
        .child(
            Button::tonal(
                "rm-animate",
                t,
                p.tr("Animar nuevos valores", "Animate new values"),
            )
            .on_click(move |_, _, cx| {
                this_anim.update(cx, |g, cx| {
                    let st = g.state::<RadialMeterPageState>();
                    st.preset_ix = (st.preset_ix + 1) % PRESETS.len();
                    cx.notify();
                });
            }),
        )
        .child(
            Button::outlined(
                "rm-replay",
                t,
                p.tr("Repetir entrada (700 ms)", "Replay entrance (700 ms)"),
            )
            .on_click(move |_, _, cx| {
                this_replay.update(cx, |g, cx| {
                    g.state::<RadialMeterPageState>().entered_at = Some(motion::now());
                    cx.notify();
                });
            }),
        );

    let main_row = p
        .row(28.0)
        .child(
            p.cell(
                p.tr("Anillo único · 270°", "Single ring · 270°"),
                RadialMeter::new("rm-gauge", t)
                    .value(single_val, 100.0)
                    .sweep_degrees(270.0)
                    .size(160.0)
                    .stroke_width(12.0)
                    .number_format(NumberFormat::ES.suffix("%"))
                    .center_label("CPU")
                    .entered_at(entered_at),
            ),
        )
        .child(
            p.cell(
                p.tr("Anillo único · 360°", "Single ring · 360°"),
                RadialMeter::new("rm-full", t)
                    .value(single_val, 100.0)
                    .sweep_degrees(360.0)
                    .size(160.0)
                    .stroke_width(12.0)
                    .color(c.success)
                    .number_format(NumberFormat::ES.suffix("%"))
                    .center_label(p.tr("Memoria", "Memory"))
                    .entered_at(entered_at),
            ),
        )
        .child(
            p.cell(
                p.tr("Anillos concéntricos", "Concentric rings"),
                RadialMeter::new("rm-multi", t)
                    .sweep_degrees(360.0)
                    .size(172.0)
                    .stroke_width(12.0)
                    .rings(rings.clone())
                    .selected(selected_ring)
                    .entered_at(entered_at)
                    .on_select(move |ix, _, cx| {
                        this_sel_bottom.update(cx, |g, cx| {
                            let st = g.state::<RadialMeterPageState>();
                            st.selected_ring = if st.selected_ring == Some(ix) {
                                None
                            } else {
                                Some(ix)
                            };
                            cx.notify();
                        });
                    }),
            ),
        );

    let interactive = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(controls)
        .child(main_row);

    let side_demo = RadialMeter::new("rm-side", t)
        .sweep_degrees(270.0)
        .size(164.0)
        .stroke_width(12.0)
        .legend_placement(RadialLegendPlacement::Side)
        .rings(rings)
        .selected(selected_ring)
        .entered_at(entered_at)
        .on_select(move |ix, _, cx| {
            this_sel_side.update(cx, |g, cx| {
                let st = g.state::<RadialMeterPageState>();
                st.selected_ring = if st.selected_ring == Some(ix) {
                    None
                } else {
                    Some(ix)
                };
                cx.notify();
            });
        });

    let states = p
        .row(28.0)
        .child(
            p.cell(
                p.tr("Reposo", "Rest"),
                RadialMeter::new("rm-rest", t)
                    .value(64.0, 100.0)
                    .number_format(NumberFormat::ES.suffix("%"))
                    .center_label(p.tr("Disco", "Disk")),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                RadialMeter::new("rm-focus", t)
                    .value(78.0, 100.0)
                    .number_format(NumberFormat::ES.suffix("%"))
                    .center_label(p.tr("Red", "Network")),
            ),
        )
        .child(
            p.cell(
                "focusable(false)",
                RadialMeter::new("rm-skip", t)
                    .value(42.0, 100.0)
                    .color(c.warning)
                    .number_format(NumberFormat::ES.suffix("%"))
                    .center_label(p.tr("Decorativo", "Decorative"))
                    .focusable(false),
            ),
        );

    p.section_page(
        p.tr(
            "Medidor radial de un anillo (270° / 360°) o anillos concéntricos en canvas con extremos redondeados, barrido de 700 ms (SIGNATURE), lectura central con TweenNumber y navegación por teclado (Tab, Left/Right, Enter/Space).",
            "Single-ring gauge (270° / 360°) or concentric radial rings in canvas with rounded end-caps, 700 ms SIGNATURE sweep, TweenNumber center readout, and keyboard ring navigation (Tab, Left/Right, Enter/Space).",
        ),
        vec![
            p.example(
                p.tr("Anillo único y concéntrico", "Single and concentric rings"),
                Some(p.tr(
                    "Pulsa Animar nuevos valores para interpolar los arcos y el contador central, o pasa el cursor / usa las flechas sobre los anillos.",
                    "Click Animate new values to retarget the arcs and center counter, or hover / arrow through the rings.",
                )),
                interactive,
                Some("radial-meter"),
            ),
            p.example(
                p.tr("Leyenda lateral", "Side legend"),
                None,
                div().flex().child(side_demo),
                None,
            ),
            p.example(
                p.tr("Estados", "States"),
                Some(p.tr(
                    "El anillo de foco rodea el dial circular solo tras usar el teclado (forzado en la columna central).",
                    "The focus ring wraps the circular dial only after keyboard input (forced in the middle column).",
                )),
                states,
                None,
            ),
        ],
    )
}
