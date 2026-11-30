//! select page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};

use crate::app::Gallery;
use crate::pages::P;

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let d = &g.demo;
    let open = d.select.read(cx).is_open();
    let basic = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(20.0))
        .pb(px(if open { 136.0 } else { 0.0 }))
        .child(d.select.clone())
        .child(div().pt(px(10.0)).child(p.caption(p.tr(
            "Clic, Enter o Espacio para abrir.",
            "Click, Enter or Space to open.",
        ))));
    let states = p
        .row(24.0)
        .child(p.cell("placeholder", d.select_empty.clone()))
        .child(p.cell(
            p.tr("Foco de teclado", "Keyboard focus"),
            d.select_focus.clone(),
        ))
        .child(p.cell(p.tr("Deshabilitado", "Disabled"), d.select_disabled.clone()));
    let long = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(d.select_long.clone())
        .child(p.caption(p.tr(
            "120 opciones: por encima de 50 la lista se virtualiza. max_w(300) corta la etiqueta con elipsis.",
            "120 options: above 50 the list is virtualized. max_w(300) ellipsizes the label.",
        )));
    p.section_page(
        p.tr(
            "Desplegable de una opción. Es una entidad (guarda abierto / cerrado y el resaltado); emite SelectEvent al cambiar. Flechas, Enter, Esc y escribir para saltar.",
            "Single-choice dropdown. It is an entity (it keeps open / closed and the highlight); it emits SelectEvent on change. Arrows, Enter, Esc and type-ahead.",
        ),
        vec![
            p.example(
                p.tr("Con valor", "With a value"),
                Some(p.tr("Las opciones pueden llevar detalle (recomendado) o estar deshabilitadas (OLED).", "Options may carry a detail (recommended) or be disabled (OLED).")),
                basic,
                Some("select"),
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
            p.example(p.tr("Lista larga", "Long list"), None, long, None),
        ],
    )
}

/// `--open`: the list of the basic select.
pub fn open(g: &mut Gallery, _window: &mut Window, cx: &mut Context<Gallery>) {
    let select = g.demo.select.clone();
    select.update(cx, |s, cx| s.open(cx));
}
