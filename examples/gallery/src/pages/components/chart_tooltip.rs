//! chart_tooltip page.

use std::time::Instant;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::chart::{Chart, ChartKind, ChartSeries, chart_series_color};
use mk_ui::chart_tooltip::{ChartTooltip, ChartTooltipEntry};
use mk_ui::{Button, Checkbox, motion};

use crate::app::Gallery;
use crate::pages::P;

pub struct ChartTooltipPageState {
    selected: usize,
    pinned: bool,
    share: bool,
    total: bool,
    appeared_at: Option<Instant>,
}

impl Default for ChartTooltipPageState {
    fn default() -> Self {
        Self {
            selected: 2,
            pinned: false,
            share: true,
            total: true,
            appeared_at: None,
        }
    }
}

const MONTHS: [&str; 5] = ["Ene", "Feb", "Mar", "Abr", "May"];
const REV: [f32; 5] = [120.0, 150.0, 168.75, 162.0, 194.0];
const COST: [f32; 5] = [80.0, 95.0, 91.2, 98.0, 104.0];

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let st = g.state::<ChartTooltipPageState>();
    let ix = st.selected.min(MONTHS.len() - 1);
    let pinned = st.pinned;
    let share = st.share;
    let total = st.total;
    let appeared_at = st.appeared_at;

    let c0 = chart_series_color(t, 0, 2);
    let c1 = chart_series_color(t, 1, 2);

    let entries = vec![
        ChartTooltipEntry::new("Ingresos", REV[ix], c0).previous(ix.checked_sub(1).map(|p| REV[p])),
        ChartTooltipEntry::new("Gastos", COST[ix], c1).previous(ix.checked_sub(1).map(|p| COST[p])),
    ];

    let this_share = p.this.clone();
    let this_total = p.this.clone();
    let this_pop = p.this.clone();
    let this_sel = p.this.clone();
    let this_pin = p.this.clone();
    let this_pin_live = p.this.clone();

    let controls = div()
        .w_full()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(14.0))
        .child(
            Checkbox::new("ctt-share", t)
                .checked(share)
                .label(p.tr("Mostrar % del total", "Show share %"))
                .on_change(move |v, _, cx| {
                    this_share.update(cx, |g, cx| {
                        g.state::<ChartTooltipPageState>().share = v;
                        cx.notify();
                    });
                }),
        )
        .child(
            Checkbox::new("ctt-total", t)
                .checked(total)
                .label(p.tr("Fila Total", "Total row"))
                .on_change(move |v, _, cx| {
                    this_total.update(cx, |g, cx| {
                        g.state::<ChartTooltipPageState>().total = v;
                        cx.notify();
                    });
                }),
        )
        .child(
            Button::tonal(
                "ctt-pop",
                t,
                p.tr("Animar Pop (250 ms)", "Replay Pop (250 ms)"),
            )
            .on_click(move |_, _, cx| {
                this_pop.update(cx, |g, cx| {
                    g.state::<ChartTooltipPageState>().appeared_at = Some(motion::now());
                    cx.notify();
                });
            }),
        )
        .child(
            Button::outlined(
                "ctt-pin-btn",
                t,
                if pinned {
                    p.tr("Desfijar", "Unpin")
                } else {
                    p.tr("Fijar tarjeta", "Pin card")
                },
            )
            .on_click(move |_, _, cx| {
                this_pin_live.update(cx, |g, cx| {
                    let st = g.state::<ChartTooltipPageState>();
                    st.pinned = !st.pinned;
                    cx.notify();
                });
            }),
        );

    let paired = div()
        .w_full()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(16.0))
        .child(
            div().flex_1().min_w(px(260.0)).child(
                Chart::new("ctt-chart", t)
                    .kind(ChartKind::Line)
                    .labels(MONTHS)
                    .series(vec![
                        ChartSeries::from_values("Ingresos", REV).color(c0),
                        ChartSeries::from_values("Gastos", COST).color(c1),
                    ])
                    .height(px(190.0))
                    .selected(Some(ix))
                    .show_tooltip(false)
                    .on_select(move |next, _, cx| {
                        if let Some(next_ix) = next {
                            this_sel.update(cx, |g, cx| {
                                let st = g.state::<ChartTooltipPageState>();
                                if !st.pinned {
                                    st.selected = next_ix;
                                    cx.notify();
                                }
                            });
                        }
                    }),
            ),
        )
        .child(
            ChartTooltip::new("ctt-live", t, MONTHS[ix], entries.clone())
                .pinned(pinned)
                .share(share)
                .total(total)
                .appeared_at(appeared_at)
                .format(|v| format!("${v:.2}").into())
                .on_pin(move |next, _, cx| {
                    this_pin.update(cx, |g, cx| {
                        g.state::<ChartTooltipPageState>().pinned = next;
                        cx.notify();
                    });
                }),
        );

    let demo = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(controls)
        .child(paired);

    let states = p
        .row(24.0)
        .child(
            p.cell(
                p.tr("Flotante", "Floating"),
                ChartTooltip::new("ctt-float", t, "Febrero", entries.clone())
                    .pinned(false)
                    .share(true),
            ),
        )
        .child(
            p.cell(
                p.tr("Fijado", "Pinned"),
                ChartTooltip::new("ctt-pinned", t, "Marzo", entries.clone())
                    .pinned(true)
                    .share(true),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                ChartTooltip::new("ctt-focus", t, "Abril", entries.clone())
                    .pinned(true)
                    .on_pin(|_, _, _| {}),
            ),
        )
        .child(p.cell(
            p.tr("Deshabilitado", "Disabled"),
            ChartTooltip::new("ctt-disabled", t, "Mayo", entries).disabled(true),
        ));

    p.section_page(
        p.tr(
            "Tarjeta de detalle en superficie elevada (surface_3 + outline_soft + shadow) con aparición Enter::Pop en 250 ms, variaciones ▲/▼ %, cuota del total y fijado con Icon::Pin.",
            "Elevated tooltip card (surface_3 + outline_soft + shadow) with 250 ms Enter::Pop entrance, ▲/▼ % deltas, share of total, and Icon::Pin toggling.",
        ),
        vec![
            p.example(
                p.tr("Acoplado a gráfica y fijable", "Paired with chart and pinnable"),
                Some(p.tr(
                    "Selecciona puntos en la gráfica (con show_tooltip(false)) y haz clic o pulsa Enter/Space en la tarjeta para fijar o soltar el punto activo.",
                    "Select points on the chart (with show_tooltip(false)) and click or press Enter/Space on the card to pin or release the active point.",
                )),
                demo,
                Some("chart-tooltip"),
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}
