//! Snippets of the `action_button` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, px, prelude::*};
use mk_theme::{Theme};
use mk_ui::{ActionSize, Button};

fn action_button(theme: &Theme) -> impl IntoElement {
    // [action-button]
    div()
        .flex()
        .gap(px(12.0))
        .child(Button::action("new", theme, "Nueva reserva").on_click(|_, _, _| {}))
        .child(
            Button::action("commit", theme, "Commit")
                .no_icon()
                .size(ActionSize::Lg),
        )
        .child(Button::action("off", theme, "Deshabilitado").disabled(true))
    // [/]
}
