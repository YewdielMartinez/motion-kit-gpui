//! button page.

use gpui::{AnyElement, Context, Window, prelude::*};
use mk_ui::{Button, GhostButton, Icon};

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
    let variants = p
        .row(24.0)
        .child(p.cell(
            "primary",
            Button::primary("btn-p", t, p.tr("Guardar", "Save")).on_click(noop),
        ))
        .child(
            p.cell(
                "tonal",
                Button::tonal("btn-t", t, p.tr("Borrador", "Draft"))
                    .icon(Icon::Edit)
                    .on_click(noop),
            ),
        )
        .child(p.cell(
            "ghost",
            Button::ghost("btn-g", t, p.tr("Cancelar", "Cancel")).on_click(noop),
        ))
        .child(
            p.cell(
                "primary + icon",
                Button::primary("btn-pi", t, p.tr("Nuevo hilo", "New thread"))
                    .icon(Icon::Plus)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                "GhostButton",
                GhostButton::new("btn-gb", t, p.tr("Limpiar", "Clear"))
                    .icon(Icon::Close)
                    .on_click(noop),
            ),
        );
    let states = p
        .row(24.0)
        .child(p.cell(
            p.tr("Reposo", "Rest"),
            Button::tonal("btn-rest", t, "Button").on_click(noop),
        ))
        .child(p.cell(
            p.tr("Hover · pasa el cursor", "Hover · move the pointer"),
            Button::tonal("btn-hover", t, "Button").on_click(noop),
        ))
        .child(p.cell(
            p.tr("Foco de teclado", "Keyboard focus"),
            Button::tonal("btn-focus", t, "Button").on_click(noop),
        ))
        .child(p.cell(
            p.tr("Deshabilitado", "Disabled"),
            Button::tonal("btn-off", t, "Button").disabled(true),
        ))
        .child(
            p.cell(
                p.tr("Con tooltip", "With tooltip"),
                Button::tonal("btn-tip", t, "Button")
                    .tooltip("Ctrl+S")
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                "focusable(false)",
                Button::tonal("btn-skip", t, "Button")
                    .focusable(false)
                    .on_click(noop),
            ),
        );
    p.section_page(
        p.tr(
            "Botón de texto en tres pesos. Sin estado propio: quien lo usa guarda el valor y vuelve a pintar desde on_click. Cada botón es una parada de Tab con anillo de foco solo para teclado.",
            "Text button in three weights. Stateless: the caller keeps the value and re-renders from on_click. Every button is a Tab stop with a keyboard-only focus ring.",
        ),
        vec![
            p.example(p.tr("Variantes", "Variants"), None, variants, Some("button-variants")),
            p.example(
                p.tr("Estados", "States"),
                Some(p.tr(
                    "El anillo aparece solo tras usar el teclado (aquí está forzado). No hay estado de carga: pon un StatusGlyph o un Spinner al lado.",
                    "The ring only shows after keyboard use (forced here). There is no loading state: put a StatusGlyph or Spinner next to it.",
                )),
                states,
                Some("button-states"),
            ),
        ],
    )
}
