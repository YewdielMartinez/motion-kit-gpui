//! Snippets of the `toolbar` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::{Icon, Toolbar, ToolbarItem, ToolbarOrientation};

use super::Settings;

fn toolbar(theme: &Theme, this: Entity<Settings>, selected: usize) -> impl IntoElement {
    // [toolbar]
    Toolbar::new(
        "tools",
        theme,
        vec![
            ToolbarItem::new("select", "Seleccionar").icon(Icon::Edit),
            ToolbarItem::new("find", "Buscar").icon(Icon::Search),
            ToolbarItem::new("layers", "Capas").icon(Icon::Layers),
        ],
        selected,
    )
    .orientation(ToolbarOrientation::Horizontal)
    .on_change(move |ix, _, cx| {
        this.update(cx, |s, cx| {
            s.selected = ix;
            cx.notify();
        });
    })
    // [/]
}
