//! Snippets of the `async_state` page (compile-checked; see `snippets/mod.rs`).

use std::time::Instant;

use gpui::{Entity, div, prelude::*};
use mk_theme::Theme;
use mk_ui::{AsyncPhase, AsyncState, motion};

use super::Settings;

fn async_state(
    theme: &Theme,
    this: Entity<Settings>,
    phase: AsyncPhase,
    changed_at: Option<Instant>,
) -> impl IntoElement {
    // [async-state]
    AsyncState::new("feed-state", theme, phase)
        .changed_at(changed_at)
        .ready(div().child("Contenido cargado"))
        .error_message("No se pudo cargar el contenido.")
        .on_retry(move |_, _, cx| {
            this.update(cx, |s, cx| {
                s.selected = 0;
                let _ = motion::now();
                cx.notify();
            });
        })
    // [/]
}
