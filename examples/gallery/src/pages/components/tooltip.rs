//! tooltip page.

use gpui::{AnyElement, Context, Window, prelude::*};
use mk_ui::{Align, Button, Icon, IconButton, Pill, Side, Tooltip};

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

    let wrapped = p
        .row(16.0)
        .child(
            Tooltip::wrap(
                "tt-wrap-top",
                t,
                p.tr(
                    "Arriba · 400 ms (0 ms en gracia)",
                    "Top · 400 ms (0 ms in grace)",
                ),
                Button::tonal("tt-wbtn-top", t, p.tr("Arriba", "Top")).on_click(noop),
            )
            .side(Side::Top)
            .align(Align::Center),
        )
        .child(
            Tooltip::wrap(
                "tt-wrap-bottom",
                t,
                p.tr("Abajo · Esc cierra", "Bottom · Esc dismisses"),
                Button::tonal("tt-wbtn-bottom", t, p.tr("Abajo", "Bottom")).on_click(noop),
            )
            .side(Side::Bottom)
            .align(Align::Center),
        )
        .child(
            Tooltip::wrap(
                "tt-wrap-left",
                t,
                p.tr("Izquierda · voltea en el borde", "Left · flips at edge"),
                Button::tonal("tt-wbtn-left", t, p.tr("Izquierda", "Left")).on_click(noop),
            )
            .side(Side::Left),
        )
        .child(
            Tooltip::wrap(
                "tt-wrap-right",
                t,
                p.tr("Derecha · foco con Tab", "Right · Tab focus"),
                Button::tonal("tt-wbtn-right", t, p.tr("Derecha", "Right")).on_click(noop),
            )
            .side(Side::Right),
        );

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

    let arrows = p
        .row(16.0)
        .child(Tooltip::bubble_on_side(
            t,
            p.tr("Lado Top", "Side::Top"),
            Side::Top,
        ))
        .child(Tooltip::bubble_on_side(
            t,
            p.tr("Lado Bottom", "Side::Bottom"),
            Side::Bottom,
        ))
        .child(Tooltip::bubble_on_side(
            t,
            p.tr("Lado Left", "Side::Left"),
            Side::Left,
        ))
        .child(Tooltip::bubble_on_side(
            t,
            p.tr("Lado Right", "Side::Right"),
            Side::Right,
        ));

    p.section_page(
        p.tr(
            "Burbuja de cristal inverso con flecha direccional, retardo de 400 ms, periodo de gracia de 300 ms entre disparadores, foco por teclado y cierre con Esc.",
            "Inverse-glass help bubble with directional arrow, 400 ms delay, 300 ms grace window between triggers, keyboard focus, and Esc dismissal.",
        ),
        vec![
            p.example(
                p.tr("Hover, foco y gracia (TooltipWrap)", "Hover, focus & grace (TooltipWrap)"),
                Some(p.tr(
                    "Pasa de un botón al siguiente en menos de 300 ms para abrir al instante sin esperar el retardo.",
                    "Move from one button to the next within 300 ms to open immediately without waiting for the delay.",
                )),
                wrapped,
                Some("tooltip"),
            ),
            p.example(
                p.tr("Atajo .tooltip(..)", "Shorthand .tooltip(..)"),
                Some(p.tr(
                    "Todos los controles con .tooltip(..) usan Tooltip::text; para un div propio, Tooltip::text(&theme, texto).",
                    "Every control with .tooltip(..) uses Tooltip::text; for a raw div, Tooltip::text(&theme, text).",
                )),
                live,
                None,
            ),
            p.example(
                p.tr("Burbujas de cristal inverso", "Inverse-glass bubbles"),
                Some(p.tr(
                    "Tooltip::bubble pinta la superficie estática (admite varias líneas) para documentación.",
                    "Tooltip::bubble paints the static surface (multi-line supported) for docs.",
                )),
                bubbles,
                None,
            ),
            p.example(
                p.tr("Flecha en los cuatro lados", "Four-way directional arrows"),
                Some(p.tr(
                    "Tooltip::bubble_on_side dibuja el triángulo 12 × 6 px fuera del borde para no duplicar la transparencia.",
                    "Tooltip::bubble_on_side draws the 12 × 6 px triangle outside the edge so translucent fill never doubles.",
                )),
                arrows,
                None,
            ),
        ],
    )
}
