//! multi-select page.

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
        "Campo con chips de lo seleccionado y lista desplegable. Escribe para filtrar (acentos ignorados), ↑/↓ para moverte, Enter para marcar y Esc para cerrar. Al llegar al máximo el campo se sacude; Backspace en vacío arma el último chip y luego lo quita.",
        "Combobox field holding the chosen options as chips plus a filtered list. Type to filter (accents ignored), ↑/↓ to move, Enter to toggle and Esc to close. Reaching the max shakes the field; Backspace on an empty query arms the last chip and then removes it.",
    );

    let basic = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(d.multi.clone())
        .child(p.caption(p.tr(
            "Chips de 28 px (accent_soft), entrada pop, FLIP de los que quedan y salida a escala 0.8. La lista se abre desde el campo con una píldora que se desliza bajo la opción activa.",
            "28 px accent_soft chips: pop entrance, FLIP of the survivors and 0.8-scale departure. The list grows out of the field with a pill that glides under the active option.",
        )));

    let states = p
        .row(28.0)
        .child(p.cell(
            p.tr("Vacío (placeholder)", "Empty (placeholder)"),
            d.multi_empty.clone(),
        ))
        .child(p.cell(p.tr("Deshabilitado", "Disabled"), d.multi_disabled.clone()))
        .child(p.cell(p.tr("Máximo 3", "Max 3"), d.multi_max.clone()));

    let sizes = p
        .row(28.0)
        .child(p.cell(p.tr("sm (36 px)", "sm (36 px)"), d.multi_sm.clone()))
        .child(p.cell(p.tr("lg (52 px)", "lg (52 px)"), d.multi_lg.clone()))
        .child(p.cell(p.tr("outlined", "outlined"), d.multi_outlined.clone()));

    p.section_page(
        lead,
        vec![
            p.example(
                p.tr("Selección con chips", "Selection with chips"),
                Some(p.tr(
                    "Opciones agrupadas, con pista y una deshabilitada. El anillo de foco entra en 0.2 s.",
                    "Grouped options, a hint and a disabled one. The focus ring fades in over 0.2 s.",
                )),
                basic,
                Some("multi-select"),
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
            p.example(
                p.tr("Tamaños y variante", "Sizes and variant"),
                None,
                sizes,
                None,
            ),
        ],
    )
}

/// `--open`: the list of the basic multi-select.
pub fn open(g: &mut Gallery, _window: &mut Window, cx: &mut Context<Gallery>) {
    let multi = g.demo.multi.clone();
    multi.update(cx, |select, cx| select.open(cx));
}
