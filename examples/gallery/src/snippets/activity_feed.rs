//! Snippets of the `activity_feed` page (compile-checked; see `snippets/mod.rs`).

use gpui::prelude::*;
use mk_icons::Icon;
use mk_theme::Theme;
use mk_ui::activity_feed::{ActivityFeed, ActivityItem};
use mk_ui::motion;
use mk_ui::timeline::TimelineTone;

fn activity_feed(theme: &Theme) -> impl IntoElement {
    // [activity-feed]
    let items = vec![
        ActivityItem::new("1", "Sara", "publicó")
            .target("v0.4.0")
            .day_group("Hoy")
            .icon(Icon::Check)
            .tone(TimelineTone::Success)
            .entered_at(Some(motion::now())),
    ];
    ActivityFeed::new("feed", theme, items)
    // [/]
}
