//! button page.

use gpui::{AnyElement, Context, Window, prelude::*};
use mk_ui::{Button, ButtonSize, GhostButton, Icon};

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
        .child(p.cell(
            "secondary",
            Button::secondary("btn-s", t, p.tr("Aplicar", "Apply")).on_click(noop),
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
            "outlined",
            Button::outlined("btn-o", t, p.tr("Editar", "Edit")).on_click(noop),
        ))
        .child(p.cell(
            "text",
            Button::text("btn-x", t, p.tr("Ver más", "See more")).on_click(noop),
        ))
        .child(p.cell(
            "ghost",
            Button::ghost("btn-g", t, p.tr("Cancelar", "Cancel")).on_click(noop),
        ))
        .child(
            p.cell(
                "GhostButton",
                GhostButton::new("btn-gb", t, p.tr("Limpiar", "Clear"))
                    .icon(Icon::Close)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                "roll + icon",
                Button::roll("btn-roll", t, p.tr("Explorar", "Explore"))
                    .icon(Icon::ArrowUpRight)
                    .on_click(noop),
            ),
        );
    let sizes = p
        .row(24.0)
        .child(
            p.cell(
                "Sm · 28 px (r 12)",
                Button::primary("btn-sm", t, p.tr("Compacto", "Compact"))
                    .size(ButtonSize::Sm)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                "Md · 32 px (capsule)",
                Button::primary("btn-md", t, p.tr("Estándar", "Standard"))
                    .size(ButtonSize::Md)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                "Lg · 40 px (capsule)",
                Button::primary("btn-lg", t, p.tr("Grande", "Large"))
                    .size(ButtonSize::Lg)
                    .icon(Icon::Plus)
                    .on_click(noop),
            ),
        );
    let celebrate = p
        .row(24.0)
        .child(
            p.cell(
                p.tr("Celebrar · partículas", "Celebrate · particles"),
                Button::primary("btn-party", t, p.tr("Completar paso", "Complete step"))
                    .celebrate(true)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                p.tr("Celebrar · tonal", "Celebrate · tonal"),
                Button::tonal("btn-party-tonal", t, p.tr("Celebrar", "Celebrate"))
                    .celebrate(true)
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
            "Botón en seis pesos más la variante roll, en tres tamaños (28 / 32 / 40 px) con capa de estado Material, escala 0.97 mientras se mantiene y press_squash al pulsar con el puntero. Primary es accent / on_accent como en el web. Cada botón es una parada de Tab con anillo de foco solo para teclado.",
            "Button in six weights plus the roll variant, in three sizes (28 / 32 / 40 px) with Material state layers, a 0.97 hold scale and press_squash on pointer presses. Primary is accent / on_accent like the web. Every button is a Tab stop with a keyboard-only focus ring.",
        ),
        vec![
            p.example(p.tr("Variantes", "Variants"), None, variants, Some("button-variants")),
            p.example(
                p.tr("Tamaños", "Sizes"),
                Some(p.tr(
                    "Sm usa radio 12 px (también en GhostButton); Md y Lg son cápsulas.",
                    "Sm uses a 12 px radius (also used by GhostButton); Md and Lg are capsules.",
                )),
                sizes,
                None,
            ),
            p.example(
                p.tr("Celebrar", "Celebrate"),
                Some(p.tr(
                    "Cada activación lanza 9 pares de partículas de 5 px a 52 px, sin anillo (particle-button). Decorativo: el clic actúa primero y el movimiento reducido no pinta partículas.",
                    "Every activation fires 9 pairs of 5 px particles flying 52 px, no ring (particle-button). Decoration only: the click acts first and reduced motion paints no particles.",
                )),
                celebrate,
                Some("button-celebrate"),
            ),
            p.example(
                p.tr("Estados", "States"),
                Some(p.tr(
                    "El anillo aparece solo tras usar el teclado (aquí está forzado). Deshabilitado usa opacidad 0.38.",
                    "The ring only shows after keyboard use (forced here). Disabled uses 0.38 opacity.",
                )),
                states,
                Some("button-states"),
            ),
        ],
    )
}
