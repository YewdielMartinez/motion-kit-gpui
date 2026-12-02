//! Snippets of the `sidebar_toggle` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::{SidebarToggle, SidebarToggleVariant};

use super::Settings;

fn sidebar_toggle(theme: &Theme, this: Entity<Settings>, open: bool) -> impl IntoElement {
    // [sidebar-toggle]
    SidebarToggle::new("sidebar-toggle", theme, open)
        .variant(SidebarToggleVariant::Crossfade)
        .on_toggle(move |next, _, cx| {
            this.update(cx, |s, cx| {
                s.open = next;
                cx.notify();
            })
        })
    // [/]
}
