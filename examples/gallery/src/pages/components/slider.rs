//! slider page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::Slider;

use super::upd;
use crate::app::Gallery;
use crate::pages::P;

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
            .w(px(48.0))
            .text_size(px(12.0))
            .text_color(t.colors.muted)
            .child(format!("{v:.0} %"))
    };
    let live = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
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
    let states = p
        .row(32.0)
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
                    .on_change(|_, _, _| {}),
            ),
        );
    p.section_page(
        p.tr(
            "Valor continuo o por pasos. La marca de default_value se recupera con doble clic; flechas, RePág / AvPág, Inicio y Fin desde el teclado.",
            "Continuous or stepped value. The default_value tick is restored with a double click; arrows, PageUp / PageDown, Home and End from the keyboard.",
        ),
        vec![
            p.example(
                p.tr("En vivo", "Live"),
                Some(p.tr("El primero tiene default_value(60) y paso 1; el segundo, paso 10.", "The first has default_value(60) and step 1; the second, step 10.")),
                live,
                Some("slider"),
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}
