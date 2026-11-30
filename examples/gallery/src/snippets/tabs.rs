//! Snippets of the `tabs` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::{Icon, TabItem, Tabs, TabsVariant};

use super::Settings;

fn tabs_basic(theme: &Theme, this: Entity<Settings>, selected: usize) -> impl IntoElement {
    // [tabs]
    Tabs::new(
        "view-tabs",
        theme,
        [
            TabItem::new("General").icon(Icon::Files),
            TabItem::new("Actividad").badge("4"),
            TabItem::new("Ajustes"),
        ],
    )
    .variant(TabsVariant::Underline)
    .selected(selected)
    .on_change(move |ix, _, cx| {
        this.update(cx, |s, cx| {
            s.selected = ix;
            cx.notify();
        })
    })
    // [/]
}
