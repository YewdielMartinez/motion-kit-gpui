//! chart page.

use std::time::Instant;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::chart::{Chart, ChartKind, ChartSeries};
use mk_ui::{Button, SegmentedControl, motion};

use crate::app::Gallery;
use crate::pages::P;

pub struct ChartPageState {
    kind_ix: usize,
    selected: Option<usize>,
    animate_from: Option<Instant>,
}

impl Default for ChartPageState {
    fn default() -> Self {
        Self {
            kind_ix: 0,
            selected: Some(2),
            animate_from: None,
        }
    }
}

fn demo_kind(ix: usize) -> ChartKind {
    match ix {
        0 => ChartKind::Line,
        1 => ChartKind::Area,
        2 => ChartKind::Bar,
        3 => ChartKind::StackedBar,
        _ => ChartKind::Composed,
    }
}

fn demo_series(kind: ChartKind) -> Vec<ChartSeries> {
    match kind {
        ChartKind::Composed => vec![
            ChartSeries::new(
                "Banda",
                vec![
                    Some(26.0),
                    Some(34.0),
                    Some(31.0),
                    None,
                    Some(38.0),
                    Some(42.0),
                ],
            )
            .kind(ChartKind::Area)
            .lower_values(vec![
                Some(16.0),
                Some(22.0),
                Some(19.0),
                None,
                Some(26.0),
                Some(30.0),
            ]),
            ChartSeries::from_values("Ventas", [20.0, 30.0, 27.0, 24.0, 35.0, 40.0])
                .kind(ChartKind::Bar),
            ChartSeries::from_values("Meta", [24.0, 28.0, 30.0, 32.0, 36.0, 38.0])
                .kind(ChartKind::Line),
        ],
        ChartKind::Area => vec![
            ChartSeries::new(
                "Ingresos",
                vec![
                    Some(28.0),
                    Some(38.0),
                    Some(34.0),
                    None,
                    Some(46.0),
                    Some(54.0),
                ],
            )
            .lower_values(vec![
                Some(14.0),
                Some(20.0),
                Some(18.0),
                None,
                Some(28.0),
                Some(32.0),
            ]),
            ChartSeries::from_values("Objetivo", [22.0, 29.0, 31.0, 35.0, 40.0, 48.0]),
        ],
        _ => vec![
            ChartSeries::new(
                "Ingresos",
                vec![
                    Some(22.0),
                    Some(31.0),
                    Some(28.0),
                    None,
                    Some(42.0),
                    Some(49.0),
                ],
            ),
            ChartSeries::from_values("Gastos", [14.0, 18.0, 16.0, 20.0, 23.0, 25.0]),
        ],
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let st = g.state::<ChartPageState>();
    let kind_ix = st.kind_ix;
    let selected = st.selected;
    let animate_from = st.animate_from;
    let kind = demo_kind(kind_ix);

    let this_kind = p.this.clone();
    let this_anim = p.this.clone();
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
            SegmentedControl::new("ch-kind", t, ["Line", "Area", "Bar", "Stacked", "Composed"])
                .selected(kind_ix)
                .on_change(move |ix, _, cx| {
                    this_kind.update(cx, |g, cx| {
                        let st = g.state::<ChartPageState>();
                        st.kind_ix = ix;
                        st.animate_from = Some(motion::now());
                        cx.notify();
                    });
                }),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    Button::tonal(
                        "ch-replay",
                        t,
                        p.tr("Reproducir entrada", "Replay entrance"),
                    )
                    .on_click(move |_, _, cx| {
                        this_anim.update(cx, |g, cx| {
                            g.state::<ChartPageState>().animate_from = Some(motion::now());
                            cx.notify();
                        });
                    }),
                )
                .child(
                    Button::outlined("ch-clear", t, p.tr("Limpiar punto", "Clear point")).on_click(
                        move |_, _, cx| {
                            this_clear.update(cx, |g, cx| {
                                g.state::<ChartPageState>().selected = None;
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
            Chart::new("ch-main", t)
                .kind(kind)
                .labels(["Ene", "Feb", "Mar", "Abr", "May", "Jun"])
                .series(demo_series(kind))
                .height(px(230.0))
                .selected(selected)
                .animate_from(animate_from)
                .format(|v| format!("${v:.0}k").into())
                .on_select(move |ix, _, cx| {
                    this_sel.update(cx, |g, cx| {
                        g.state::<ChartPageState>().selected = ix;
                        cx.notify();
                    });
                }),
        );

    let states = p
        .row(20.0)
        .child(
            p.cell(
                p.tr("Reposo", "Rest"),
                div().w(px(240.0)).child(
                    Chart::new("ch-rest", t)
                        .kind(ChartKind::Line)
                        .labels(["L", "M", "X", "J", "V"])
                        .series(vec![ChartSeries::from_values(
                            "Sesiones",
                            [12.0, 19.0, 16.0, 24.0, 29.0],
                        )])
                        .height(px(130.0))
                        .show_tooltip(false),
                ),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                div().w(px(240.0)).child(
                    Chart::new("ch-focus", t)
                        .kind(ChartKind::Bar)
                        .labels(["L", "M", "X", "J", "V"])
                        .series(vec![ChartSeries::from_values(
                            "Tareas",
                            [8.0, 14.0, 11.0, 18.0, 15.0],
                        )])
                        .height(px(130.0))
                        .selected(Some(3))
                        .show_tooltip(false),
                ),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                div().w(px(240.0)).child(
                    Chart::new("ch-disabled", t)
                        .kind(ChartKind::Area)
                        .labels(["L", "M", "X", "J", "V"])
                        .series(vec![ChartSeries::from_values(
                            "Carga",
                            [10.0, 15.0, 13.0, 20.0, 17.0],
                        )])
                        .height(px(130.0))
                        .disabled(true)
                        .show_tooltip(false),
                ),
            ),
        );

    p.section_page(
        p.tr(
            "Gráfica vectorial en canvas (Line, Area con bandas lower_values, Bar, StackedBar y Composed) con huecos None, entrada al aparecer (barrido WIPE de 700 ms en líneas, barras de 700 ms escalonadas), datos que se deslizan 600 ms y navegación por puntero o teclado.",
            "Vector canvas chart (Line, Area with lower_values bands, Bar, StackedBar, and Composed) with None gaps, an entrance on first appearance (700 ms WIPE on lines, staggered 700 ms bars), a 600 ms data glide, and pointer/keyboard navigation.",
        ),
        vec![
            p.example(
                p.tr("Tipos y datos en vivo", "Live types and data"),
                Some(p.tr(
                    "Cambia el modo para ver barras redondeadas de hasta 24 px, bandas por intervalo y huecos None. Usa las flechas, Inicio, Fin o Escape con el foco en la gráfica.",
                    "Switch modes to inspect 24 px rounded bars, range bands, and None gaps. Use Arrow keys, Home, End, or Escape when focused.",
                )),
                live,
                Some("chart"),
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}
