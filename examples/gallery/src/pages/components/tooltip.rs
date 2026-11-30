//! tooltip page.

use gpui::{AnyElement, Context, Window, prelude::*};
use mk_ui::{Button, Icon, IconButton, Pill, Tooltip};

use super::noop;
use crate::app::Gallery;
use crate::pages::P;

pub fn render(
    _g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let live = p
        .row(16.0)
        .child(
            IconButton::new("tt-info", t, Icon::Info)
                .tooltip(p.tr("Información", "Information"))
                .on_click(noop),
        )
        .child(
            Button::tonal("tt-btn", t, p.tr("Guardar", "Save"))
                .tooltip("Ctrl+S")
                .on_click(noop),
        )
        .child(
            Pill::compact("tt-pill", t)
                .label("Tokens 12.4M")
                .tooltip(p.tr(
                    "Facturable: 12.4M\nEntrada 1.2M · Salida 2.1M\nestimado",
                    "Billable: 12.4M\nInput 1.2M · Output 2.1M\nestimated",
                )),
        );
    let bubbles = p
        .row(16.0)
        .child(Tooltip::bubble(t, p.tr("Copiar código", "Copy code")))
        .child(Tooltip::bubble(
            t,
            p.tr(
                "Facturable: 12.4M\nCaché (lecturas): 84M\nestimado",
                "Billable: 12.4M\nCache (reads): 84M\nestimated",
            ),
        ));
    p.section_page(
        p.tr(
            "Burbuja de ayuda al pasar el cursor. Todos los componentes con .tooltip(..) usan esta misma vista; para un div propio, Tooltip::text.",
            "Help bubble on hover. Every component with .tooltip(..) uses this same view; for your own div, Tooltip::text.",
        ),
        vec![
            p.example(p.tr("Pasa el cursor", "Hover these"), None, live, Some("tooltip")),
            p.example(
                p.tr("La burbuja", "The bubble"),
                Some(p.tr("Tooltip::bubble la pinta sin hover, para documentación. Admite varias líneas.", "Tooltip::bubble paints it without hover, for docs. Multi-line is fine.")),
                bubbles,
                None,
            ),
        ],
    )
}
