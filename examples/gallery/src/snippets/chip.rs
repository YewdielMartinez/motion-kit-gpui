//! Snippets of the `chip` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::{Chip, Icon};

fn chip_examples(theme: &Theme, selected: bool) -> impl IntoElement {
    // [chip]
    div()
        .flex()
        .gap(px(8.0))
        .child(
            Chip::new("format", theme, "Formatear")
                .icon(Icon::Edit)
                .on_click(|_, _, _| {}),
        )
        .child(Chip::filter("errors", theme, "Errores", selected).on_toggle(|_next, _, _| {}))
        .child(Chip::input("tag", theme, "rust").on_remove(|_, _, _| {}))
        .child(Chip::new("compact", theme, "main").compact(true))
    // [/]
}
