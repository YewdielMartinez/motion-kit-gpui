//! Snippets of the `notification-stack` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Context, div, prelude::*};
use mk_theme::Theme;
use mk_ui::{NotificationItem, NotificationStack, NotificationTone};

use super::Settings;

fn notification_stack(theme: Theme, cx: &mut Context<Settings>) -> impl IntoElement {
    // [notification-stack]
    let stack = cx.new(|_| {
        NotificationStack::new(theme).items([
            NotificationItem::new("saved", "Cambios guardados")
                .description("Todo está sincronizado.")
                .tone(NotificationTone::Success)
                .persistent(),
            NotificationItem::new("review", "Versión lista")
                .duration(std::time::Duration::from_secs(6))
                .action("Revisar", |_| {}),
        ])
    });
    div().max_w(gpui::px(400.0)).child(stack)
    // [/]
}
