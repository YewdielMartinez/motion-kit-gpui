//! Snippets of the `split_view` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*, px};
use mk_theme::Theme;
use mk_ui::resizable::SplitDirection;
use mk_ui::split_view::SplitView;

use super::Settings;

fn split_view(
    theme: &Theme,
    this: Entity<Settings>,
    ratio: f32,
    collapsed: bool,
) -> impl IntoElement {
    let this_col = this.clone();
    // [split-view]
    SplitView::new("editor-split", theme, ratio)
        .direction(SplitDirection::Horizontal)
        .h(px(240.0))
        .min_ratio(0.18)
        .max_ratio(0.65)
        .collapsible(true)
        .collapsed(collapsed)
        .first("Sidebar")
        .second("Editor principal")
        .on_change(move |next, _, cx| {
            this.update(cx, |s, cx| {
                s.volume = next;
                cx.notify();
            });
        })
        .on_collapse(move |shut, _, cx| {
            this_col.update(cx, |s, cx| {
                s.open = shut;
                cx.notify();
            });
        })
    // [/]
}
