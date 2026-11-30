//! slider page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{RangeSlider, Slider};

use super::upd;
use crate::app::Gallery;
use crate::pages::P;

struct RangeDemo {
    start: f32,
    end: f32,
}

impl Default for RangeDemo {
    fn default() -> Self {
        Self {
            start: 20.0,
            end: 75.0,
        }
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let d = &g.demo;
    let value_label = |v: f32| {
        div()
            .w(px(52.0))
            .text_size(px(12.0))
            .text_color(t.colors.muted)
            .whitespace_nowrap()
            .child(format!("{v:.0} %"))
    };
    let live = div()
        .pt(px(24.0))
        .flex()
        .flex_col()
        .gap(px(24.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(
                    Slider::new("sl-volume", t)
                        .range(0.0, 100.0)
                        .value(d.volume)
                        .default_value(60.0)
                        .step(1.0)
                        .width(260.0)
                        .bubble_always(true)
                        .format(|v| format!("{v:.0} %").into())
                        .on_change(upd(&p.this, |d, v| d.volume = v)),
                )
                .child(value_label(d.volume)),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(
                    Slider::new("sl-opacity", t)
                        .range(0.0, 100.0)
                        .value(d.opacity)
                        .step(10.0)
                        .width(260.0)
                        .on_change(upd(&p.this, |d, v| d.opacity = v)),
                )
                .child(value_label(d.opacity)),
        );

    let (rs_start, rs_end) = {
        let rs = g.state::<RangeDemo>();
        (rs.start, rs.end)
    };
    let this = p.this.clone();
    let range_demo = div()
        .pt(px(24.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .child(
            RangeSlider::new("sl-range", t)
                .range(0.0, 100.0)
                .values(rs_start, rs_end)
                .min_gap(10.0)
                .step(5.0)
                .width(260.0)
                .bubble_always(true)
                .format(|v| format!("{v:.0} €").into())
                .on_change(move |start, end, _, cx| {
                    this.update(cx, |g, cx| {
                        let rs = g.state::<RangeDemo>();
                        rs.start = start;
                        rs.end = end;
                        cx.notify();
                    });
                }),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(t.colors.muted)
                .whitespace_nowrap()
                .child(format!("{rs_start:.0} – {rs_end:.0} €")),
        );

    let states = p
        .row(32.0)
        .pt(px(20.0))
        .child(
            p.cell(
                p.tr("Reposo", "Rest"),
                Slider::new("sl-rest", t)
                    .value(0.3)
                    .width(160.0)
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                Slider::new("sl-focus", t)
                    .value(0.6)
                    .width(160.0)
                    .bubble_always(true)
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                Slider::new("sl-disabled", t)
                    .value(0.45)
                    .width(160.0)
                    .disabled(true)
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Rango deshabilitado", "Disabled range"),
                RangeSlider::new("sl-range-disabled", t)
                    .range(0.0, 100.0)
                    .values(25.0, 75.0)
                    .width(160.0)
                    .disabled(true)
                    .on_change(|_, _, _, _| {}),
            ),
        );

    p.section_page(
        p.tr(
            "Valor continuo o por pasos con burbuja RollingText. La marca de default_value se recupera con doble clic; flechas, RePág / AvPág, Inicio y Fin desde el teclado.",
            "Continuous or stepped value with a RollingText bubble. The default_value tick is restored with a double click; arrows, PageUp / PageDown, Home and End from the keyboard.",
        ),
        vec![
            p.example(
                p.tr("En vivo", "Live"),
                Some(p.tr(
                    "El primero tiene default_value(60), paso 1 y burbuja siempre visible; el segundo muestra la burbuja al arrastrar o enfocar.",
                    "The first has default_value(60), step 1 and bubble_always(true); the second reveals its bubble while dragging or focused.",
                )),
                live,
                Some("slider"),
            ),
            p.example(
                p.tr("Rango (dos pulgares)", "Range (two thumbs)"),
                Some(p.tr(
                    "Dos paradas de Tab (<id>-0 y <id>-1), separación mínima min_gap(10) y burbuja en cada pulgar.",
                    "Two Tab stops (<id>-0 and <id>-1), min_gap(10) clamping without crossing, and a RollingText bubble per thumb.",
                )),
                range_demo,
                Some("range-slider"),
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}
