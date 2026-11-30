//! swatch page.

use gpui::{AnyElement, Context, Window, prelude::*};
use mk_theme::rgb;
use mk_ui::SwatchRow;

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
    let accents = crate::app::ACCENTS.map(rgb);
    let live = SwatchRow::new("sw-live", t, accents)
        .selected(Some(g.demo.swatch))
        .on_select(upd(&p.this, |d, ix| d.swatch = ix));
    let edge = SwatchRow::new(
        "sw-edge",
        t,
        [0xFFFFFF, 0xF4F4F6, 0x1B1B1F, 0x000000, 0x00AAFF].map(rgb),
    );
    let states = p
        .row(32.0)
        .child(p.cell(
            p.tr("Sin selección", "No selection"),
            SwatchRow::new("sw-none", t, accents[..3].to_vec()),
        ))
        .child(
            p.cell(
                p.tr("Foco de teclado (2.º)", "Keyboard focus (2nd)"),
                SwatchRow::new("sw-focus", t, accents[..3].to_vec())
                    .selected(Some(0))
                    .on_select(|_, _, _| {}),
            ),
        );
    p.section_page(
        p.tr(
            "Fila de muestras redondas para elegir un acento. La elegida lleva un anillo del color del texto.",
            "Row of round swatches to pick an accent. The chosen one gets a text-colored ring.",
        ),
        vec![
            p.example(p.tr("Acentos", "Accents"), None, live, Some("swatch")),
            p.example(
                p.tr("Contraste con la superficie", "Contrast with the surface"),
                Some(p.tr("Una muestra que se funde con el fondo (< 1,5:1) recibe un anillo outline_soft, en cualquier modo.", "A swatch that melts into the background (< 1.5:1) gets an outline_soft ring, in every mode.")),
                edge,
                None,
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}
