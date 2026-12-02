//! Snippets of the `save_status` page (compile-checked; see `snippets/mod.rs`).

use std::time::Instant;

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::{SavePhase, SaveStatus, motion};

use super::Settings;

fn save_status(
    theme: &Theme,
    this: Entity<Settings>,
    phase: SavePhase,
    changed_at: Option<Instant>,
) -> impl IntoElement {
    // [save-status]
    SaveStatus::new("doc-save", theme, phase)
        .changed_at(changed_at)
        .on_retry(move |_, _, cx| {
            this.update(cx, |s, cx| {
                s.selected = 2;
                let _ = motion::now();
                cx.notify();
            });
        })
    // [/]
}
