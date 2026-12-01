//! Snippets of the `context_menu` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*};
use mk_theme::Theme;
use mk_ui::{ContextMenu, Icon, MenuItem};

fn context_menu(theme: &Theme) -> impl IntoElement {
    // [context-menu]
    ContextMenu::new("file-ctx", theme)
        .fill(true)
        .focusable(true) // tab stop: Shift+F10 / Menu key work on the area itself
        .items([
            MenuItem::action("open", "Abrir").shortcut("Enter"),
            MenuItem::action("rename", "Renombrar").disabled(true),
            MenuItem::separator(),
            MenuItem::action("delete", "Eliminar")
                .icon(Icon::Trash)
                .danger(true),
        ])
        .target(div().size_full().child("Clic derecho aquí"))
    // [/]
}
