//! Snippets of the `tooltip` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*};
use mk_theme::Theme;
use mk_ui::{Align, Button, Icon, IconButton, Side, Tooltip};

fn tooltip(theme: &Theme) -> impl IntoElement {
    // [tooltip]
    div()
        // Wrapper con retardo (400 ms), gracia (300 ms), foco y volteo:
        .child(
            Tooltip::wrap(
                "save-tip",
                theme,
                "Guardar (Ctrl+S)",
                Button::tonal("save", theme, "Guardar"),
            )
            .side(Side::Top)
            .align(Align::Center),
        )
        // Atajo rápido en controles o divs con id:
        .child(IconButton::new("info", theme, Icon::Info).tooltip("Facturable: 12.4M"))
        .child(
            div()
                .id("raw")
                .tooltip(Tooltip::text(theme, "Texto libre"))
                .child("?"),
        )
        // Burbujas estáticas (sin hover) con y sin flecha:
        .child(Tooltip::bubble(theme, "Facturable: 12.4M\nestimado"))
        .child(Tooltip::bubble_on_side(theme, "Copiar", Side::Bottom))
    // [/]
}
