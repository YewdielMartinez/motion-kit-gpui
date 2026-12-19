//! Snippets of the `button` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::{Button, ButtonSize, GhostButton, Icon};

fn button_variants(theme: &Theme) -> impl IntoElement {
    // [button-variants]
    div()
        .flex()
        .flex_wrap()
        .gap(px(8.0))
        .child(Button::primary("save", theme, "Guardar").on_click(|_, _, _| {}))
        .child(Button::secondary("apply", theme, "Aplicar"))
        .child(Button::tonal("draft", theme, "Borrador").icon(Icon::Edit))
        .child(Button::outlined("edit", theme, "Editar"))
        .child(Button::text("more", theme, "Ver más"))
        .child(Button::ghost("cancel", theme, "Cancelar"))
        .child(GhostButton::new("clear", theme, "Limpiar").icon(Icon::Close))
        .child(Button::roll("explore", theme, "Explorar").icon(Icon::ArrowUpRight))
        .child(Button::primary("lg", theme, "Grande").size(ButtonSize::Lg))
    // [/]
}

fn button_celebrate(theme: &Theme) -> impl IntoElement {
    // [button-celebrate]
    Button::primary("complete", theme, "Completar paso")
        .celebrate(true)
        .on_click(|_, _, _| {})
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
