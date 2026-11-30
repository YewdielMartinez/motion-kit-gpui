//! Snippets of the `focus_card` page (compile-checked; see `snippets/mod.rs`).

use gpui::{px, prelude::*};
use mk_theme::{Theme};
use mk_ui::{CardTone, FocusCard};

fn focus_card(theme: &Theme) -> impl IntoElement {
    // [focus-card]
    FocusCard::new("preset", theme)
        .tone(CardTone::Raised)
        .active(true)
        .on_click(|_, _, _| {})
        .p(px(16.0))
        .child("Tab + Enter / Espacio")
    // [/]
}
