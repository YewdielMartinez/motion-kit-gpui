//! Snippets of the `icon_button` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, px, prelude::*};
use mk_theme::{Theme};
use mk_ui::{Icon, IconButton, Rotation};

fn icon_button(theme: &Theme) -> impl IntoElement {
    // [icon-button]
    div()
        .flex()
        .gap(px(4.0))
        .child(IconButton::new("term", theme, Icon::Terminal).active(true))
        .child(IconButton::new("files", theme, Icon::Files).tooltip("Archivos"))
        .child(
            IconButton::new("add", theme, Icon::Plus)
                .size(28.0)
                .emphasize_on_hover(true),
        )
        .child(IconButton::new("up", theme, Icon::ChevronDown).rotate(Rotation::Deg180))
    // [/]
}
