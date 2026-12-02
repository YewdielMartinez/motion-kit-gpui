//! Snippets of the `notification_bell` page (compile-checked; see `snippets/mod.rs`).

use std::time::Instant;

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::notification_bell::NotificationBell;

use super::Settings;

fn notification_bell(
    theme: &Theme,
    this: Entity<Settings>,
    count: usize,
    ring_at: Option<Instant>,
) -> impl IntoElement {
    // [notification-bell]
    NotificationBell::new("alerts", theme)
        .count(count)
        .ring_at(ring_at)
        .message("Nueva alerta")
        .on_click(move |_, _, cx| {
            this.update(cx, |s, cx| {
                s.open = !s.open;
                cx.notify();
            });
        })
    // [/]
}
