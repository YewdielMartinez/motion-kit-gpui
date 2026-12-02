//! Snippets of the `loading_button` page (compile-checked; see `snippets/mod.rs`).

use std::time::Instant;

use gpui::{Context, Entity, IntoElement, Render, Window, div};
use mk_theme::Theme;
use mk_ui::{ButtonVariant, LoadingButton, LoadingState};

struct LoadingSnippetState {
    state: LoadingState,
    changed_at: Option<Instant>,
}

impl Render for LoadingSnippetState {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn loading_button(
    theme: &Theme,
    this: Entity<LoadingSnippetState>,
    state: LoadingState,
    changed_at: Option<Instant>,
) -> impl IntoElement {
    // [loading-button]
    LoadingButton::new("save-btn", theme, "Guardar cambios")
        .variant(ButtonVariant::Primary)
        .state(state)
        .state_changed_at(changed_at)
        .loading_label("Guardando…")
        .success_label("Guardado")
        .error_label("Reintentar")
        .on_click(move |_, _, cx| {
            this.update(cx, |s, cx| {
                s.state = LoadingState::Loading;
                s.changed_at = Some(mk_ui::motion::now());
                cx.notify();
            });
        })
    // [/]
}
