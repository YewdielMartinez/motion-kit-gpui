//! Snippets of the `hover-card` page (compile-checked; see `snippets/mod.rs`).

use gpui::{IntoElement, div, prelude::*};
use mk_theme::Theme;
use mk_ui::{Button, HoverCard, Side};

fn hover_card(theme: &Theme) -> impl IntoElement {
    // [hover-card]
    // Abre a los 120 ms, cierra a los 140 ms; el foco de teclado abre sin animación.
    HoverCard::new(
        "studio",
        theme,
        Button::tonal("studio-trigger", theme, "Ver estudio").on_click(|_, _, _| {}),
    )
    .side(Side::Top)
    .child(div().child("Estudio Nova · 12 personas"))
    // [/]
}
