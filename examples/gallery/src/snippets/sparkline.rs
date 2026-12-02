//! Snippets of the `sparkline` page (compile-checked; see `snippets/mod.rs`).

use std::time::Instant;

use gpui::{prelude::*, px};
use mk_theme::Theme;
use mk_ui::sparkline::Sparkline;

fn sparkline(theme: &Theme, started: Option<Instant>) -> impl IntoElement {
    // [sparkline]
    Sparkline::new(theme, vec![12.0, 18.0, 15.0, 26.0, 34.0])
        .width(px(120.0))
        .height(px(36.0))
        .animate_from(started)
    // [/]
}
