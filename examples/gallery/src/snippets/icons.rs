//! Snippets of the `icons` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*};
use mk_icons::{FileIcon, file_icon};
use mk_theme::{Theme};
use mk_ui::{Icon, icon};

fn icons(theme: &Theme) -> impl IntoElement {
    // [icons]
    // Application::new().with_assets(mk_icons::Assets) registra los SVG.
    div()
        .child(icon(Icon::Search, 16.0, theme.colors.muted))
        .child(file_icon(
            FileIcon::for_name("main.rs"),
            16.0,
            theme.colors.muted,
        ))
    // [/]
}
