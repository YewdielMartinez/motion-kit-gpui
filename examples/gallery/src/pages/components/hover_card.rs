//! hover-card page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{Button, HoverCard, Pill, Side};

use super::noop;
use crate::app::Gallery;
use crate::pages::P;

fn preview_body(p: &P) -> AnyElement {
    let t = &p.t;
    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .text_size(px(15.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(p.tr("Estudio Nova", "Studio Nova")),
        )
        .child(div().text_size(px(12.0)).opacity(0.82).child(p.tr(
            "Diseño de producto · 12 personas",
            "Product design · 12 people",
        )))
        .child(div().text_size(px(13.0)).line_height(px(19.0)).child(p.tr(
            "Sistema de diseño para escritorio: tokens, movimiento y una línea de cristal.",
            "A desktop design system: tokens, motion and one glass line.",
        )))
        .child(
            Button::tonal("hc-panel-open", t, p.tr("Abrir estudio", "Open studio"))
                .on_click(noop)
                .into_any_element(),
        )
        .into_any_element()
}

pub fn render(
    _g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;

    let top = HoverCard::new(
        "hc-top",
        t,
        Button::tonal("hc-top-trigger", t, p.tr("Ver estudio", "View studio")).on_click(noop),
    )
    .side(Side::Top)
    .child(preview_body(p));

    let bottom = HoverCard::new(
        "hc-bottom",
        t,
        Pill::new("hc-bottom-trigger", t)
            .icon(mk_ui::Icon::Info)
            .label(p.tr("Ficha del proyecto", "Project card"))
            .on_click(noop),
    )
    .side(Side::Bottom)
    .child(preview_body(p));

    let disabled = HoverCard::new(
        "hc-disabled",
        t,
        Button::tonal("hc-disabled-trigger", t, p.tr("Deshabilitada", "Disabled")).disabled(true),
    )
    .side(Side::Top)
    .disabled(true)
    .child(p.tr("No debería abrirse.", "It should not open."));

    let live = p
        .row(24.0)
        .child(p.cell(p.tr("Arriba · foco con Tab", "Top · Tab focus"), top))
        .child(p.cell(
            p.tr("Abajo · voltea si no cabe", "Bottom · flips if needed"),
            bottom,
        ))
        .child(p.cell(p.tr("Deshabilitada", "Disabled"), disabled));

    let preview = HoverCard::preview(t).width(304.0).child(preview_body(p));

    p.section_page(
        p.tr(
            "Vista previa no modal: el puntero abre a los 120 ms y cierra a los 140 ms; el foco de teclado la abre al instante y sin animación. Entra a escala 0.7 y sale a 0.3, se voltea cerca de los bordes y deja pasar el puntero del disparador a la tarjeta.",
            "Non-modal preview: the pointer opens after 120 ms and closes after 140 ms; keyboard focus opens it at once and without animation. It enters at 0.7 and folds to 0.3, flips near the edges and lets the pointer travel from the trigger into the card.",
        ),
        vec![
            p.example(
                p.tr("Hover y teclado", "Hover and keyboard"),
                Some(p.tr(
                    "Pasa el puntero o pulsa Tab; Esc cierra y devuelve el foco. El contenido del panel admite foco.",
                    "Hover or press Tab; Esc closes and returns the focus. The panel content can take focus.",
                )),
                live,
                Some("hover-card"),
            ),
            p.example(
                p.tr("Superficie (cristal inverso)", "Surface (inverse glass)"),
                Some(p.tr(
                    "GPUI no tiene blur por elemento: el tinte al 86 % y el filo interior al 30 % mantienen el contraste (ver el README).",
                    "GPUI has no per-element blur: the 86 % tint and the 30 % inner hairline keep the contrast (see the README).",
                )),
                div().pt(px(8.0)).child(preview),
                None,
            ),
        ],
    )
}
