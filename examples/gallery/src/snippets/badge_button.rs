//! Snippets of the `badge-button` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::BadgeButton;

use super::Settings;

fn badge_button(theme: &Theme, this: Entity<Settings>, pending: usize) -> impl IntoElement {
    // [badge-button]
    BadgeButton::new("pending", theme)
        .label("Añadir pendiente")
        .count(pending)
        .on_change(move |_next, _, cx| {
            this.update(cx, |s, cx| {
                // store `_next` in your model
                s.open = !s.open;
                cx.notify();
            });
        })
    // [/]
}
