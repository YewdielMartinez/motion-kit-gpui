//! meter page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{DitherMeter, Slider};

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
    let c = t.colors;
    let row = |label: String, m: DitherMeter| {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(16.0))
            .child(div().w(px(110.0)).child(p.caption(label)))
            .child(m)
    };
    let values = div().flex().flex_col().gap(px(10.0)).children(
        [None, Some(0.0), Some(0.3), Some(0.55), Some(1.0)]
            .into_iter()
            .map(|v| {
                row(
                    v.map_or(p.tr("sin datos", "no data").to_string(), |v| {
                        format!("{:.0} %", v * 100.0)
                    }),
                    DitherMeter::new(t).value(v),
                )
            }),
    );
    let live = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            Slider::new("mt-slider", t)
                .range(0.0, 1.0)
                .value(g.demo.meter)
                .step(0.01)
                .width(260.0)
                .on_change(upd(&p.this, |d, v| d.meter = v)),
        )
        .child(row(
            format!("{:.0} %", g.demo.meter * 100.0),
            DitherMeter::new(t).value(Some(g.demo.meter)),
        ))
        .child(row(
            "segments(16)".into(),
            DitherMeter::new(t).segments(16).value(Some(g.demo.meter)),
        ))
        .child(row(
            "accent(success)".into(),
            DitherMeter::new(t)
                .accent(c.success)
                .value(Some(g.demo.meter)),
        ))
        .child(row(
            "accent(warning)".into(),
            DitherMeter::new(t)
                .accent(c.warning)
                .value(Some(g.demo.meter)),
        ));
    p.section_page(
        p.tr(
            "Medidor de segmentos en pixel art: el borde del valor se dibuja con dither. Para cuotas, uso de contexto y progreso que no necesita un número.",
            "Pixel-art segment meter: the value's edge is drawn with dither. For quotas, context usage and progress that needs no number.",
        ),
        vec![
            p.example(p.tr("Valores", "Values"), None, values, Some("meter")),
            p.example(p.tr("En vivo", "Live"), Some(p.tr("Mueve el slider.", "Move the slider.")), live, None),
        ],
    )
}
