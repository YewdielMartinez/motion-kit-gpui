//! Snippets of the `spacing` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, px, prelude::*};
use mk_theme::{Radius, Spacing, Theme};

fn spacing(theme: &Theme) -> impl IntoElement {
    // [spacing]
    div()
        .p(px(Spacing::S4)) // 16
        .gap(px(Spacing::S2)) // 8
        .rounded(px(Radius::PILL)) // 10
        .bg(theme.colors.surface_3)
    // [/]
}
