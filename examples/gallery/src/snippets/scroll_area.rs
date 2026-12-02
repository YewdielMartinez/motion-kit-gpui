//! Snippets of the `scroll_area` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::scroll_area::{ScrollArea, ScrollAxis};

fn scroll_area(theme: &Theme) -> impl IntoElement {
    let c = theme.colors;
    // [scroll-area]
    ScrollArea::new("events-scroll", theme)
        .axis(ScrollAxis::Vertical)
        .fade_edges(true)
        .to_top(true)
        .always_show_scrollbar(true)
        .h(px(240.0))
        .w(px(360.0))
        .bg(c.bg)
        .rounded(px(12.0))
        .p(px(10.0))
        .flex()
        .flex_col()
        .gap(px(4.0))
        .children((1..=30).map(|i| {
            div()
                .h(px(32.0))
                .px(px(10.0))
                .rounded(px(8.0))
                .bg(c.surface_0)
                .flex()
                .items_center()
                .child(format!("Evento #{i}"))
        }))
    // [/]
}

fn scroll_area_horizontal(theme: &Theme) -> impl IntoElement {
    let c = theme.colors;
    ScrollArea::new("tags-scroll", theme)
        .axis(ScrollAxis::Horizontal)
        .fade_edges(true)
        .always_show_scrollbar(true)
        .h(px(64.0))
        .w(px(360.0))
        .bg(c.bg)
        .rounded(px(12.0))
        .p(px(10.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .children((1..=16).map(|i| {
            div()
                .flex_none()
                .px(px(12.0))
                .py(px(6.0))
                .rounded_full()
                .bg(c.surface_1)
                .whitespace_nowrap()
                .child(format!("Etiqueta {i}"))
        }))
}
