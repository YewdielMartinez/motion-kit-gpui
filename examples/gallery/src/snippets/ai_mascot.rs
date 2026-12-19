//! Snippets of the `ai-mascot` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*};
use mk_theme::Theme;
use mk_ui::{AiMascot, AiMascotPalette, AiMascotState};

fn ai_mascot(theme: &Theme) -> impl IntoElement {
    // [ai-mascot]
    div().child(
        AiMascot::new("assistant", theme)
            .state(AiMascotState::Listening)
            .palette(Some(AiMascotPalette::Aurora))
            .size(96.0)
            .level(0.6)
            .interactive(true),
    )
    // [/]
}
