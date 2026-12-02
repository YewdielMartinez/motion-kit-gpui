//! Snippets of the `progress` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::progress::{Progress, ProgressKind, ProgressTone};

fn progress(theme: &Theme) -> impl IntoElement {
    // [progress]
    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(Progress::bar(theme, 0.65).show_value(true))
        .child(
            Progress::bar(theme, 1.0)
                .tone(ProgressTone::Success)
                .show_value(true),
        )
        .child(Progress::ring(theme, 0.75).size(px(40.0)).show_value(true))
        .child(Progress::indeterminate(theme).kind(ProgressKind::Ring))
    // [/]
}
