//! Snippets of the `list` page (compile-checked; see `snippets/mod.rs`).

use gpui::{px, prelude::*};
use mk_theme::{Theme};
use mk_ui::{ListRow, RowStatus, VirtualList};

fn list_row(theme: &Theme) -> impl IntoElement {
    // [list-row]
    ListRow::new("job-1", theme)
        .title("Refactor del parser")
        .subtitle("kit · feat/parser")
        .meta("49m")
        .status(RowStatus::Working)
        .selected(true)
        .on_click(|_, _, _| {})
    // [/]
}

fn virtual_list(theme: &Theme) -> impl IntoElement {
    // [virtual-list]
    let theme = *theme;
    VirtualList::new("rows", 10_000, ListRow::HEIGHT, move |range, _, _| {
        range
            .map(|ix| {
                ListRow::new(("row", ix), &theme)
                    .title(format!("Fila {ix}"))
                    .into_any_element()
            })
            .collect()
    })
    .h(px(ListRow::HEIGHT * 5.0))
    // [/]
}
