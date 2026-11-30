//! Snippets of the `toggle` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::{Theme};
use mk_ui::{Toggle};

use super::Settings;

fn toggle(theme: &Theme, this: Entity<Settings>, on: bool) -> impl IntoElement {
    // [toggle]
    Toggle::new("dark", theme)
        .on(on)
        .on_change(move |on, _, cx| {
            this.update(cx, |s, cx| {
                s.dark = on;
                cx.notify();
            })
        })
    // [/]
}
