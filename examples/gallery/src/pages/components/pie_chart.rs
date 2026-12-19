//! pie-chart page.

use std::time::Instant;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::chart::{PieChart, PieSlice};
use mk_ui::{Button, SegmentedControl, motion};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
pub struct PieChartPageState {
    mode_ix: usize,
    bump: bool,
    selected: Option<usize>,
    animate_from: Option<Instant>,
}

fn demo_slices(bump: bool) -> Vec<PieSlice> {
    let base = if bump { 1.35 } else { 1.0 };
    vec![
        PieSlice::new("Tienda", (480.0_f32 * base).round()),
        PieSlice::new("En línea", 320.0),
        PieSlice::new("Mayoreo", if bump { 260.0 } else { 180.0 }),
    ]
}

fn donut_of(mode_ix: usize) -> f32 {
    if mode_ix == 0 { 0.64 } else { 0.0 }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let st = g.state::<PieChartPageState>();
    let mode_ix = st.mode_ix;
    let bump = st.bump;
    let selected = st.selected;
    let animate_from = st.animate_from;

    let this_mode = p.this.clone();
    let this_data = p.this.clone();
    let this_replay = p.this.clone();
    let this_clear = p.this.clone();
    let this_sel = p.this.clone();

    let controls = div()
        .w_full()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            SegmentedControl::new("pie-mode", t, ["Donut", "Pie"])
                .selected(mode_ix)
                .on_change(move |ix, _, cx| {
                    this_mode.update(cx, |g, cx| {
                        g.state::<PieChartPageState>().mode_ix = ix;
                        cx.notify();
                    });
                }),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(
                    Button::tonal("pie-data", t, p.tr("Datos nuevos", "New data")).on_click(
                        move |_, _, cx| {
                            this_data.update(cx, |g, cx| {
                                let st = g.state::<PieChartPageState>();
                                st.bump = !st.bump;
                                cx.notify();
                            });
                        },
                    ),
                )
                .child(
                    Button::outlined("pie-replay", t, p.tr("Reproducir", "Replay")).on_click(
                        move |_, _, cx| {
                            this_replay.update(cx, |g, cx| {
                                g.state::<PieChartPageState>().animate_from = Some(motion::now());
                                cx.notify();
                            });
                        },
                    ),
                )
                .child(
                    Button::outlined("pie-clear", t, p.tr("Limpiar", "Clear")).on_click(
                        move |_, _, cx| {
                            this_clear.update(cx, |g, cx| {
                                g.state::<PieChartPageState>().selected = None;
                                cx.notify();
                            });
                        },
                    ),
                ),
        );

    let live = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(controls)
        .child(
            PieChart::new("pie-main", t)
                .label(p.tr("Ingresos por canal", "Revenue by channel"))
                .data(demo_slices(bump))
                .donut(donut_of(mode_ix))
                .size(260.0)
                .total_label(p.tr("Ingresos", "Revenue"))
                .selected(selected)
                .animate_from(animate_from)
                .format(|v| format!("${v:.0}").into())
                .on_select(move |ix, _, cx| {
                    this_sel.update(cx, |g, cx| {
                        g.state::<PieChartPageState>().selected = ix;
                        cx.notify();
                    });
                }),
        );

    let states = p
        .row(20.0)
        .child(
            p.cell(
                p.tr("Reposo", "Rest"),
                div().w(px(200.0)).child(
                    PieChart::new("pie-rest", t)
                        .data(demo_slices(false))
                        .donut(0.62)
                        .size(180.0)
                        .label("pie-rest"),
                ),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                div().w(px(200.0)).child(
                    PieChart::new("pie-focus", t)
                        .data(demo_slices(false))
                        .donut(0.0)
                        .size(180.0)
                        .label("pie-focus")
                        .selected(Some(1)),
                ),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                div().w(px(200.0)).child(
                    PieChart::new("pie-disabled", t)
                        .data(demo_slices(false))
                        .donut(0.62)
                        .size(180.0)
                        .label("pie-disabled")
                        .disabled(true),
                ),
            ),
        );

    p.section_page(
        p.tr(
            "Gráfica circular o donut: barrido de entrada de 0,9 s, datos que se deslizan 0,6 s, la porción elegida se separa y las demás se atenúan, total o porción en el centro, leyenda y navegación con flechas, Inicio, Fin y Escape.",
            "Pie or donut chart: a 0.9 s entrance sweep, a 0.6 s data glide, the chosen slice pulled out while the others dim, the total or the slice named in the middle, a legend, and Arrow/Home/End/Escape navigation.",
        ),
        vec![
            p.example(
                p.tr("Donut y pie", "Donut and pie"),
                Some(p.tr(
                    "Cambia entre donut y pie o pulsa «Datos nuevos» para ver las porciones deslizarse desde sus ángulos anteriores. Con el foco en la gráfica usa las flechas, Inicio, Fin o Escape.",
                    "Switch between donut and pie, or press “New data” to watch the slices glide from their previous angles. With the chart focused, use the Arrow keys, Home, End, or Escape.",
                )),
                live,
                Some("pie-chart"),
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}
