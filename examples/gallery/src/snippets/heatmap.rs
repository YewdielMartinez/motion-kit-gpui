//! Snippets of the `heatmap` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::heatmap::{Heatmap, HeatmapDay, HeatmapPalette};

use super::Settings;

fn heatmap(theme: &Theme, this: Entity<Settings>, selected: Option<usize>) -> impl IntoElement {
    // [heatmap]
    let days = (0..35)
        .map(|i| HeatmapDay::new(format!("Día {}", i + 1), (i * 3) % 15))
        .collect();
    Heatmap::new("activity", theme, days)
        .palette(HeatmapPalette::Success)
        .weekday_labels(true)
        .selected(selected)
        .on_select(move |_, _, cx| this.update(cx, |_, cx| cx.notify()))
    // [/]
}
