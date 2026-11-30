//! action_button page.

use gpui::{AnyElement, Context, Rgba, Window, div, prelude::*, px};
use mk_ui::{ActionSize, Button, Icon};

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
    let c = t.colors;
    let sizes = p
        .row(24.0)
        .child(p.cell(
            "Md · Icon::Plus",
            Button::action("act-md", t, p.tr("Nueva reserva", "New booking")).on_click(noop),
        ))
        .child(
            p.cell(
                "Lg · no_icon()",
                Button::action("act-lg", t, "Commit")
                    .no_icon()
                    .size(ActionSize::Lg)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                "icon(Icon::Send)",
                Button::action("act-send", t, p.tr("Enviar", "Send"))
                    .icon(Icon::Send)
                    .on_click(noop),
            ),
        );
    let states = p
        .row(24.0)
        .child(p.cell(
            p.tr("Reposo · hover", "Rest · hover"),
            Button::action("act-rest", t, p.tr("Reservar", "Book")).on_click(noop),
        ))
        .child(p.cell(
            p.tr("Foco de teclado", "Keyboard focus"),
            Button::action("act-focus", t, p.tr("Reservar", "Book")).on_click(noop),
        ))
        .child(p.cell(
            p.tr("Deshabilitado", "Disabled"),
            Button::action("act-off", t, p.tr("Reservar", "Book")).disabled(true),
        ));
    let chip = |label: &'static str, fill: Rgba| {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(div().size(px(16.0)).rounded_full().bg(fill))
            .child(p.caption(label))
    };
    let tones = p
        .row(20.0)
        .child(chip("accent_strong", c.accent_strong))
        .child(chip("accent_strong_hover", c.accent_strong_hover))
        .child(chip("accent_strong_press", c.accent_strong_press))
        .child(chip("accent", c.accent));
    p.section_page(
        p.tr(
            "La píldora de llamada a la acción en accent_strong (#005EEB), con degradado, sombra y press_squash al pulsar. Como máximo una por vista; su azul nunca se usa como color de texto sobre oscuro.",
            "The call-to-action pill in accent_strong (#005EEB), with gradient, shadow, and press_squash on press. At most one per view; its blue is never a text color on dark.",
        ),
        vec![
            p.example(p.tr("Tamaños e icono", "Sizes and icon"), None, sizes, Some("action-button")),
            p.example(p.tr("Estados", "States"), None, states, None),
            p.example(
                p.tr("Tonos", "Tones"),
                Some(p.tr(
                    "Con un acento propio, Theme::with_accent deriva estos tonos con contraste ≥ 4,5:1 sobre el texto blanco.",
                    "With a custom accent, Theme::with_accent derives these tones with ≥ 4.5:1 contrast against white text.",
                )),
                tones,
                None,
            ),
        ],
    )
}
