//! Snippets of the `empty_state` page (compile-checked; see `snippets/mod.rs`).

use std::time::Instant;

use gpui::prelude::*;
use mk_theme::Theme;
use mk_ui::motion::Stagger;
use mk_ui::{Button, EmptyState, Icon};

fn empty_state(theme: &Theme) -> impl IntoElement {
    // [empty-state]
    EmptyState::new(theme, "Sin cambios")
        .icon(Icon::GitBranch)
        .body("El árbol de trabajo está limpio.")
        .action(Button::tonal("refresh", theme, "Actualizar").on_click(|_, _, _| {}))
    // [/]
}

fn empty_state_staggered(theme: &Theme, entered_at: Option<Instant>) -> impl IntoElement {
    EmptyState::new(theme, "Sin cambios")
        .icon(Icon::GitBranch)
        .body("El árbol de trabajo está limpio.")
        .action(Button::tonal("refresh-stagger", theme, "Actualizar").on_click(|_, _, _| {}))
        .stagger(Stagger::FLOW)
        .entered_at(entered_at)
}
