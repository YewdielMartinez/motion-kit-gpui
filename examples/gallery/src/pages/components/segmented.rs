//! segmented page.

use gpui::{AnyElement, Context, Window, div, prelude::*};
use mk_ui::{Icon, Segment, SegmentedControl};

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
    let basic = SegmentedControl::new(
        "seg-basic",
        t,
        [
            p.tr("Sistema", "System"),
            p.tr("Oscuro", "Dark"),
            p.tr("Claro", "Light"),
        ],
    )
    .selected(d.seg)
    .on_change(upd(&p.this, |d, ix| d.seg = ix));
    let icons = SegmentedControl::new(
        "seg-icons",
        t,
        [
            Segment::new(p.tr("Lista", "List")).icon(Icon::Files),
            Segment::new(p.tr("Mapa", "Map")).icon(Icon::Map),
            Segment::new(p.tr("Historial", "History")).icon(Icon::History),
        ],
    )
    .compact(true)
    .selected(d.seg_view)
    .on_change(upd(&p.this, |d, ix| d.seg_view = ix));
    let states = p
        .row(24.0)
        .child(
            p.cell(
                p.tr("Reposo", "Rest"),
                SegmentedControl::new("seg-rest", t, ["A", "B", "C"])
                    .selected(0)
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado (segmento 2)", "Keyboard focus (segment 2)"),
                SegmentedControl::new("seg-focus", t, ["A", "B", "C"])
                    .selected(0)
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                "compact(true)",
                SegmentedControl::new("seg-compact", t, ["A", "B", "C"])
                    .compact(true)
                    .selected(2)
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                SegmentedControl::new("seg-disabled", t, ["A", "B", "C"])
                    .selected(0)
                    .disabled(true)
                    .on_change(|_, _, _| {}),
            ),
        );
    p.section_page(
        p.tr(
            "Elección exclusiva entre pocas opciones en una pista cápsula (surface_2). El indicador (selected_fill / on_selected) se desliza con SIGNATURE en 450 ms, como slideIndicator del web; Tab y las flechas mueven el foco y la selección.",
            "Exclusive choice between a few options on a capsule track (surface_2). The indicator (selected_fill / on_selected) slides with SIGNATURE in 450 ms, like the web slideIndicator; Tab and arrow keys move focus and selection.",
        ),
        vec![
            p.example(p.tr("Básico", "Basic"), None, div().flex().child(basic), Some("segmented")),
            p.example(p.tr("Con iconos, compacto", "With icons, compact"), None, div().flex().child(icons), Some("segmented-icons")),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}
