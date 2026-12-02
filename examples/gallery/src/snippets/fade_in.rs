//! Snippets of the `fade_in` page (compile-checked; see `snippets/mod.rs`).

use std::time::{Duration, Instant};

use gpui::{div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::fade_in::FadeIn;
use mk_ui::motion::{Enter, Stagger};
use mk_ui::{Card, CardTone};

fn fade_in(theme: &Theme, started_at: Option<Instant>) -> impl IntoElement {
    // [fade-in]
    FadeIn::new("cards")
        .kind(Enter::Rise)
        .stagger(Stagger::FLOW)
        .delay(Duration::from_millis(40))
        .gap(px(10.0))
        .started_at(started_at)
        .child(
            Card::new(theme)
                .tone(CardTone::Raised, theme)
                .p(px(12.0))
                .child("Primer bloque"),
        )
        .child(
            Card::new(theme)
                .tone(CardTone::Raised, theme)
                .p(px(12.0))
                .child("Segundo bloque"),
        )
        .child(
            Card::new(theme)
                .tone(CardTone::Raised, theme)
                .p(px(12.0))
                .child("Tercer bloque"),
        )
    // [/]
}

fn fade_in_auto_mount() -> impl IntoElement {
    FadeIn::new("auto-list")
        .horizontal(true)
        .gap(px(8.0))
        .child(div().child("A"))
        .child(div().child("B"))
}
