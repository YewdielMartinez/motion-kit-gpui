//! Snippets of the `menu` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::{Align, Icon, Menu, MenuDensity, MenuItem, Pill, Side};

use super::Settings;

fn menu(theme: &Theme, this: Entity<Settings>, open: bool) -> impl IntoElement {
    // [menu]
    let toggle = this.clone();
    Menu::new("file-menu", theme)
        .open(open)
        .side(Side::Bottom)
        .align(Align::Start)
        .density(MenuDensity::Default)
        .on_dismiss(move |_, cx| {
            this.update(cx, |s, cx| {
                s.open = false;
                cx.notify();
            });
        })
        .trigger(
            Pill::new("file-menu-trigger", theme)
                .icon(Icon::Layout)
                .label("Archivo")
                .active(open)
                .on_click(move |_, _, cx| {
                    toggle.update(cx, |s, cx| {
                        s.open = !s.open;
                        cx.notify();
                    });
                }),
        )
        .items([
            MenuItem::label("Documento"),
            MenuItem::action("new", "Nuevo archivo")
                .icon(Icon::Plus)
                .shortcut("Ctrl+N"),
            MenuItem::action("copy", "Copiar")
                .icon(Icon::Copy)
                .shortcut("Ctrl+C")
                .checked(true),
            MenuItem::separator(),
            MenuItem::action("delete", "Eliminar")
                .icon(Icon::Trash)
                .danger(true),
        ])
    // [/]
}
