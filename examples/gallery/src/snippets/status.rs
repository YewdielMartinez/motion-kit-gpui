//! Snippets of the `status` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*};
use mk_theme::{Theme};
use mk_ui::{RowStatus, Spinner, StatusGlyph};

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
