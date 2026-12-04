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
        .child(Progress::bar(theme, 65.0).show_value(true))
        .child(
            Progress::bar(theme, 100.0)
                .tone(ProgressTone::Success)
                .show_value(true),
        )
        .child(Progress::ring(theme, 75.0).show_value(true))
        // `bar_ratio` / `ring_ratio` keep a 0..=1 value.
        .child(Progress::bar_ratio(theme, 0.4).show_value(true))
        // Web `min`/`max` and `formatValue`: the domain 0..60, shown as `48 h`.
        .child(
            Progress::ring(theme, 48.0)
                .range(0.0, 60.0)
                .format_value(|value, _| format!("{value:.0} h"))
                .size(px(88.0))
                .show_value(true),
        )
        .child(Progress::indeterminate(theme).kind(ProgressKind::Ring))
    // [/]
}
