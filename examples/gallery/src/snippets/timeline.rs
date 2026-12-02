//! Snippets of the `timeline` page (compile-checked; see `snippets/mod.rs`).

use std::time::Instant;

use gpui::prelude::*;
use mk_icons::Icon;
use mk_theme::Theme;
use mk_ui::timeline::{Timeline, TimelineItem, TimelineTone};

fn timeline(theme: &Theme, entered_at: Option<Instant>) -> impl IntoElement {
    // [timeline]
    Timeline::new(
        "deploy",
        theme,
        vec![
            TimelineItem::new("Compilado").icon(Icon::Check).tone(TimelineTone::Success),
            TimelineItem::new("Publicado").icon(Icon::Bolt).tone(TimelineTone::Accent),
        ],
    )
    .entered_at(entered_at)
    // [/]
}
