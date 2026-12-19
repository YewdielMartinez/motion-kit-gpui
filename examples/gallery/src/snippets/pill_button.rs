//! Snippets of the `pill-button` page (compile-checked; see `snippets/mod.rs`).

use gpui::prelude::*;
use mk_theme::Theme;
use mk_ui::PillButton;

fn pill_button(theme: &Theme) -> impl IntoElement {
    // [pill-button]
    PillButton::new("ask", theme, "Haz una pregunta").on_click(|_, _, _| { /* ... */ })
    // [/]
}

fn pill_button_expand(theme: &Theme) -> impl IntoElement {
    // [pill-button-expand]
    PillButton::new("start", theme, "Empezar un proyecto")
        .expand(true) // empieza como círculo y se abre a píldora
        .on_click(|_, _, _| { /* ... */ })
    // [/]
}
