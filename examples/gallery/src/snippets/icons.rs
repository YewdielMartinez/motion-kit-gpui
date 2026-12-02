//! Snippets of the `icons` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*};
use mk_icons::{FileIcon, IconSet, file_icon, icon_in, set_icon_set};
use mk_theme::Theme;
use mk_ui::{Icon, icon};

fn icons(theme: &Theme) -> impl IntoElement {
    // [icons]
    // Application::new().with_assets(mk_icons::Assets) registra los SVG.
    set_icon_set(IconSet::Pixel);
    div()
        .child(icon(Icon::Search, 16.0, theme.colors.muted))
        .child(icon_in(
            IconSet::Stroke,
            Icon::Sparkle,
            24.0,
            theme.colors.accent,
        ))
        .child(file_icon(
            FileIcon::for_name("main.rs"),
            16.0,
            theme.colors.muted,
        ))
    // [/]
}
