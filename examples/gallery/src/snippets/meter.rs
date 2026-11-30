//! Snippets of the `meter` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*};
use mk_theme::{Theme};
use mk_ui::{DitherMeter};

fn meter(theme: &Theme) -> impl IntoElement {
    // [meter]
    div()
        .child(DitherMeter::new(theme).value(Some(0.55)))
        .child(DitherMeter::new(theme).value(None)) // sin datos
        .child(
            DitherMeter::new(theme)
                .segments(16)
                .accent(theme.colors.success)
                .value(Some(0.8)),
        )
    // [/]
}
