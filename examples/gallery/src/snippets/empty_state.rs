//! Snippets of the `empty_state` page (compile-checked; see `snippets/mod.rs`).

use gpui::{prelude::*};
use mk_theme::{Theme};
use mk_ui::{Button, EmptyState, Icon};

fn empty_state(theme: &Theme) -> impl IntoElement {
    // [empty-state]
    EmptyState::new(theme, "Sin cambios")
        .icon(Icon::GitBranch)
        .body("El árbol de trabajo está limpio.")
        .action(Button::tonal("refresh", theme, "Actualizar").on_click(|_, _, _| {}))
    // [/]
}
