//! tag-input page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};

use crate::app::Gallery;
use crate::pages::P;

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let d = &g.demo;
    let lead = p.tr(
        "Entrada de etiquetas libres con sugerencias difusas. Enter o coma crea una etiqueta; pegar «a, b; c» crea cada una. Un duplicado sacude y anilla el chip que ya la tiene; un rechazo (máximo, restricción o validación) sacude el campo y escribe el motivo debajo.",
        "Free-form tag input with fuzzy suggestions. Enter or a comma adds a tag; pasting “a, b; c” adds each. A duplicate shakes and rings the chip that already has it; a refusal (max, restriction or validation) shakes the field and writes the reason below.",
    );

    let basic = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(d.tags.clone())
        .child(p.caption(p.tr(
            "Las sugerencias no toman el foco: se eligen con ↑/↓ y Enter o con el ratón. Backspace en vacío arma el último chip y el siguiente Backspace lo quita.",
            "Suggestions never take the focus: pick them with ↑/↓ and Enter or with the pointer. Backspace on an empty input arms the last chip; the next Backspace removes it.",
        )));

    let states = p
        .row(28.0)
        .child(p.cell(
            p.tr("Con sugerencias", "With suggestions"),
            d.tags_suggest.clone(),
        ))
        .child(p.cell(p.tr("Deshabilitado", "Disabled"), d.tags_disabled.clone()))
        .child(p.cell(
            p.tr("Máximo 2 (prueba un tercero)", "Max 2 (try a third)"),
            d.tags_max.clone(),
        ));

    let sizes = p
        .row(28.0)
        .child(p.cell(p.tr("lg (52 px)", "lg (52 px)"), d.tags_lg.clone()));

    p.section_page(
        lead,
        vec![
            p.example(
                p.tr("Etiquetas con chips", "Tags with chips"),
                Some(p.tr(
                    "Escribe para ver la lista marcada; la píldora bajo la sugerencia activa se desliza en 0.3 s.",
                    "Type to see the marked list; the pill under the active suggestion glides in 0.3 s.",
                )),
                basic,
                Some("tag-input"),
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
            p.example(p.tr("Tamaños", "Sizes"), None, sizes, None),
        ],
    )
}
