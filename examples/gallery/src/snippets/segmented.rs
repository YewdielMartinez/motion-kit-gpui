//! Snippets of the `segmented` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::{Icon, Segment, SegmentedControl};

use super::Settings;

fn segmented(theme: &Theme, this: Entity<Settings>, dark: bool) -> impl IntoElement {
    // [segmented]
    SegmentedControl::new("mode", theme, ["Claro", "Oscuro"])
        .selected(usize::from(dark))
        .on_change(move |ix, _, cx| {
            this.update(cx, |s, cx| {
                s.dark = ix == 1;
                cx.notify();
            })
        })
    // [/]
}

fn segmented_icons(theme: &Theme) -> impl IntoElement {
    // [segmented-icons]
    SegmentedControl::new(
        "view",
        theme,
        [
            Segment::new("Lista").icon(Icon::Files),
            Segment::new("Mapa").icon(Icon::Map),
        ],
    )
    .compact(true)
    .track(theme.colors.surface_2)
    .disabled(false)
    // [/]
}
