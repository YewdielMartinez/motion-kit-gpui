//! Snippets of the `tooltip` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*};
use mk_theme::{Theme};
use mk_ui::{Icon, IconButton, Tooltip};

fn tooltip(theme: &Theme) -> impl IntoElement {
    // [tooltip]
    div()
        .child(IconButton::new("info", theme, Icon::Info).tooltip("Facturable: 12.4M"))
        // Cualquier elemento con id acepta el mismo constructor:
        .child(
            div()
                .id("raw")
                .tooltip(Tooltip::text(theme, "Texto libre"))
                .child("?"),
        )
        // La burbuja sin hover, para documentación:
        .child(Tooltip::bubble(theme, "Facturable: 12.4M\nestimado"))
    // [/]
}
