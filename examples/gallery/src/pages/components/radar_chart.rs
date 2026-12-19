//! radar-chart page.

use std::time::Instant;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::chart::{RadarChart, RadarGrid, RadarSeries};
use mk_ui::{Button, SegmentedControl, chart_series_color, motion};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
pub struct RadarChartPageState {
    grid_ix: usize,
    bump: bool,
    selected: Option<usize>,
    animate_from: Option<Instant>,
}

fn demo_series(bump: bool) -> Vec<RadarSeries> {
    vec![
        RadarSeries::from_values(
            "Proyecto Norte",
            [88.0, 64.0, 92.0, 72.0, 68.0, if bump { 95.0 } else { 80.0 }],
        ),
        RadarSeries::from_values(
            "Proyecto Sur",
            [62.0, 90.0, 70.0, 88.0, if bump { 88.0 } else { 56.0 }, 64.0],
        ),
    ]
}

fn grid_of(ix: usize) -> RadarGrid {
    if ix == 0 {
        RadarGrid::Polygon
    } else {
        RadarGrid::Circle
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let st = g.state::<RadarChartPageState>();
    let grid_ix = st.grid_ix;
    let bump = st.bump;
    let selected = st.selected;
    let animate_from = st.animate_from;

    let accent = t.colors.accent;
    let second = chart_series_color(t, 0, 2);

    let this_grid = p.this.clone();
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
            SegmentedControl::new("radar-grid", t, ["Polígono", "Círculo"])
                .selected(grid_ix)
                .on_change(move |ix, _, cx| {
                    this_grid.update(cx, |g, cx| {
                        g.state::<RadarChartPageState>().grid_ix = ix;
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
                    Button::tonal("radar-data", t, p.tr("Datos nuevos", "New data")).on_click(
                        move |_, _, cx| {
                            this_data.update(cx, |g, cx| {
                                let st = g.state::<RadarChartPageState>();
                                st.bump = !st.bump;
                                cx.notify();
                            });
                        },
                    ),
                )
                .child(
                    Button::outlined("radar-replay", t, p.tr("Reproducir", "Replay")).on_click(
                        move |_, _, cx| {
                            this_replay.update(cx, |g, cx| {
                                g.state::<RadarChartPageState>().animate_from = Some(motion::now());
                                cx.notify();
                            });
                        },
                    ),
                )
                .child(
                    Button::outlined("radar-clear", t, p.tr("Limpiar", "Clear")).on_click(
                        move |_, _, cx| {
                            this_clear.update(cx, |g, cx| {
                                g.state::<RadarChartPageState>().selected = None;
                                cx.notify();
                            });
                        },
                    ),
                ),
        );

    let live_series = {
        let mut list = demo_series(bump);
        if let Some(s) = list.first_mut() {
            s.color = Some(accent);
        }
        if let Some(s) = list.get_mut(1) {
            s.color = Some(second);
        }
        list
    };

    let live = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(controls)
        .child(
            RadarChart::new("radar-main", t)
                .label(p.tr("Perfil de proyectos", "Project profile"))
                .axes([
                    "Diseño", "Rapidez", "Calidad", "Soporte", "Alcance", "Claridad",
                ])
                .series(live_series)
                .max(100.0)
                .size(320.0)
                .grid(grid_of(grid_ix))
                .selected(selected)
                .animate_from(animate_from)
                .format(|v| format!("{v:.0}").into())
                .on_select(move |ix, _, cx| {
                    this_sel.update(cx, |g, cx| {
                        g.state::<RadarChartPageState>().selected = ix;
                        cx.notify();
                    });
                }),
        );

    let states = p
        .row(20.0)
        .child(
            p.cell(
                p.tr("Reposo", "Rest"),
                div().w(px(220.0)).child(
                    RadarChart::new("radar-rest", t)
                        .label("radar-rest")
                        .axes(["A", "B", "C", "D", "E"])
                        .series(vec![RadarSeries::from_values(
                            "Serie",
                            [8.0, 6.0, 7.0, 9.0, 5.0],
                        )])
                        .max(10.0)
                        .size(200.0),
                ),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                div().w(px(220.0)).child(
                    RadarChart::new("radar-focus", t)
                        .label("radar-focus")
                        .axes(["A", "B", "C", "D", "E"])
                        .series(vec![RadarSeries::from_values(
                            "Serie",
                            [8.0, 6.0, 7.0, 9.0, 5.0],
                        )])
                        .max(10.0)
                        .size(200.0)
                        .selected(Some(2)),
                ),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                div().w(px(220.0)).child(
                    RadarChart::new("radar-disabled", t)
                        .label("radar-disabled")
                        .axes(["A", "B", "C", "D", "E"])
                        .series(vec![RadarSeries::from_values(
                            "Serie",
                            [8.0, 6.0, 7.0, 9.0, 5.0],
                        )])
                        .max(10.0)
                        .size(200.0)
                        .disabled(true),
                ),
            ),
        );

    p.section_page(
        p.tr(
            "Gráfica de radar: anillos y radios finos, áreas al 18 % con borde de 2 px, crecimiento de 0,7 s escalonado 90 ms, datos que se deslizan 0,6 s, guía punteada del eje activo, punto 3→5, leyenda que enfoca una serie y navegación con flechas, Inicio, Fin y Escape.",
            "Radar chart: hairline rings and spokes, 18 % areas with a 2 px edge, a 0.7 s growth staggered by 90 ms, a 0.6 s data glide, a dotted guide on the active axis, a 3→5 point pop, a legend that focuses a series, and Arrow/Home/End/Escape navigation.",
        ),
        vec![
            p.example(
                p.tr("Perfil de dos proyectos", "Two-project profile"),
                Some(p.tr(
                    "Señala un eje o usa las flechas para recorrer las medidas; la leyenda enfoca una serie. Pulsa «Datos nuevos» para ver los polígonos deslizarse desde sus valores anteriores.",
                    "Point at an axis or use the Arrow keys to walk the measures; the legend focuses a series. Press “New data” to watch the polygons glide from their previous values.",
                )),
                live,
                Some("radar-chart"),
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}
