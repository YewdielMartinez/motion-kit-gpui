//! Snippets of the `status` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*};
use mk_theme::Theme;
use mk_ui::{RowStatus, Spinner, StatusDot, StatusGlyph, StatusPill, StatusTone};

fn status(theme: &Theme) -> impl IntoElement {
    // [status]
    div()
        .child(StatusGlyph::new(theme, RowStatus::Working)) // anima solo mientras se ve
        .child(StatusGlyph::new(theme, RowStatus::Waiting))
        .child(StatusGlyph::new(theme, RowStatus::Done))
        .child(StatusGlyph::new(theme, RowStatus::Error))
        .child(Spinner::new(theme.colors.accent))
    // [/]
}

fn status_pill(theme: &Theme) -> impl IntoElement {
    // [status-pill]
    div()
        .child(StatusDot::new(theme, StatusTone::Online))
        .child(
            StatusPill::new("api-status", theme, StatusTone::Online, "Operational")
                .detail("us-east · 14 ms")
                .trailing_arrow(true)
                .on_click(|_, _, _| {}),
        )
    // [/]
}
