//! Snippets of the `command-palette` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::Icon;
use mk_ui::TextField;
use mk_ui::command_palette::{CommandGroup, CommandItem, CommandPalette};

use super::Settings;

fn command_palette(
    theme: &Theme,
    this: Entity<Settings>,
    open: bool,
    search: Entity<TextField>,
) -> impl IntoElement {
    // [command-palette]
    CommandPalette::new("cmd-palette", theme)
        .open(open)
        .input(search)
        .on_dismiss(move |_, cx| {
            this.update(cx, |s, cx| {
                s.open = false;
                cx.notify();
            });
        })
        .groups([
            CommandGroup::new(
                "Navegación",
                [
                    CommandItem::new("files", "Abrir archivo")
                        .icon(Icon::Files)
                        .shortcut("Ctrl+P")
                        .keywords("open file"),
                    CommandItem::new("branch", "Cambiar rama Git")
                        .description("Checkout o creación rápida")
                        .icon(Icon::GitBranch)
                        .shortcut("Ctrl+B"),
                ],
            ),
            CommandGroup::new(
                "Terminal",
                [CommandItem::new("new-term", "Nueva terminal")
                    .icon(Icon::Terminal)
                    .shortcut("Ctrl+`")],
            ),
        ])
    // [/]
}
