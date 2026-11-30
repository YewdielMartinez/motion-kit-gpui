//! Snippets of the `radii` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, px, prelude::*};
use mk_theme::{Radius, Theme};
use mk_ui::{Card};

fn radii(theme: &Theme) -> impl IntoElement {
    // [radii]
    Card::new(theme)
        .radius(Radius::MD) // 16: tarjeta flotante
        .child(div().rounded(px(Radius::CONTROL)).child("campo")) // 8
    // [/]
}
