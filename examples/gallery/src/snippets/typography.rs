//! Snippets of the `typography` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, px, prelude::*};
use mk_theme::{Theme};

fn typography(theme: &Theme) -> impl IntoElement {
    // [typography]
    let ty = theme.typography;
    div()
        .font_family(ty.ui_family) // DM Sans
        .text_size(px(ty.ui_size_md)) // 13
        .child("Interfaz")
        .child(
            div()
                .font_family(ty.mono_family) // Geist Mono
                .text_size(px(ty.mono_size))
                .child("cargo run -p mk-gallery"),
        )
    // [/]
}
