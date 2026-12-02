//! Snippets of the `resizable` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*, px};
use mk_theme::Theme;
use mk_ui::resizable::{Resizable, ResizablePane, SplitDirection};

use super::Settings;

fn resizable(theme: &Theme, this: Entity<Settings>, ratios: Vec<f32>) -> impl IntoElement {
    let this_col = this.clone();
    // [resizable]
    Resizable::new("workspace", theme, ratios)
        .direction(SplitDirection::Horizontal)
        .h(px(220.0))
        .pane(
            ResizablePane::new("Explorador")
                .min_ratio(0.15)
                .max_ratio(0.45)
                .collapsible(true),
        )
        .pane(ResizablePane::new("Editor").min_ratio(0.30))
        .pane(ResizablePane::new("Inspector").min_ratio(0.15))
        .on_resize(move |next, _, cx| {
            this.update(cx, |s, cx| {
                s.volume = next[0];
                cx.notify();
            });
        })
        .on_collapse(move |_, shut, _, cx| {
            this_col.update(cx, |s, cx| {
                s.open = !shut;
                cx.notify();
            });
        })
    // [/]
}
