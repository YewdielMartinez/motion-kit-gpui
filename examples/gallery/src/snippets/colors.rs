//! Snippets of the `colors` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*};
use mk_theme::{Mode, Theme};
use mk_ui::{Card};

fn colors(mode: Mode) -> impl IntoElement {
    // [colors]
    let theme = Theme::for_mode(mode).with_accent(0x7FCB8F);
    let c = theme.colors;
    div()
        .bg(c.bg)
        .child(Card::new(&theme).text_color(c.text).child("surface_1"))
        .child(div().text_color(c.muted).child("muted"))
    // [/]
}
