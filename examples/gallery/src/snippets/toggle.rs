//! Snippets of the `toggle` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::Toggle;

use super::Settings;

fn toggle(theme: &Theme, this: Entity<Settings>, on: bool) -> impl IntoElement {
    // [toggle]
    Toggle::new("dark", theme)
        .on(on)
        .disabled(false)
        .on_change(move |on, _, cx| {
            this.update(cx, |s, cx| {
                s.dark = on;
                cx.notify();
            })
        })
    // [/]
}

fn toggle_disabled(theme: &Theme) -> impl IntoElement {
    Toggle::new("locked", theme).on(true).disabled(true)
}
