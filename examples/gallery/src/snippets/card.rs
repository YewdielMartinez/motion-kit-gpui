//! Snippets of the `card` page (compile-checked; see `snippets/mod.rs`).

use gpui::{px, prelude::*};
use mk_theme::{Theme};
use mk_ui::{Card, CardTone, SectionLabel};

fn card(theme: &Theme) -> impl IntoElement {
    // [card]
    Card::new(theme)
        .tone(CardTone::High, theme)
        .p(px(16.0))
        .child(SectionLabel::new(theme, "Apariencia"))
        .child("Contenido sobre surface_2")
    // [/]
}
