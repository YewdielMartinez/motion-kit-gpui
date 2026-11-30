//! Snippets of the `button` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, px, prelude::*};
use mk_theme::{Theme};
use mk_ui::{Button, GhostButton, Icon};

fn button_variants(theme: &Theme) -> impl IntoElement {
    // [button-variants]
    div()
        .flex()
        .gap(px(8.0))
        .child(Button::primary("save", theme, "Guardar").on_click(|_, _, _| {}))
        .child(Button::tonal("draft", theme, "Borrador").icon(Icon::Edit))
        .child(Button::ghost("cancel", theme, "Cancelar"))
        .child(GhostButton::new("clear", theme, "Limpiar").icon(Icon::Close))
    // [/]
}

fn button_states(theme: &Theme) -> impl IntoElement {
    // [button-states]
    div()
        .flex()
        .gap(px(8.0))
        .child(Button::tonal("off", theme, "Deshabilitado").disabled(true))
        .child(Button::tonal("tip", theme, "Con tooltip").tooltip("Ctrl+S"))
        .child(Button::tonal("skip", theme, "Fuera del Tab").focusable(false))
    // [/]
}
