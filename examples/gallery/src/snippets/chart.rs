//! Snippets of the `chart` page (compile-checked; see `snippets/mod.rs`).

use gpui::{prelude::*, px};
use mk_theme::Theme;
use mk_ui::chart::{Chart, ChartKind, ChartSeries};

fn chart(theme: &Theme, selected: Option<usize>) -> impl IntoElement {
    // [chart]
    Chart::new("sales", theme)
        .kind(ChartKind::Composed)
        .labels(["Ene", "Feb", "Mar", "Abr"])
        .series(vec![
            ChartSeries::from_values("Ventas", [20.0, 32.0, 28.0, 36.0]).kind(ChartKind::Bar),
            ChartSeries::from_values("Meta", [24.0, 28.0, 31.0, 35.0]).kind(ChartKind::Line),
        ])
        .height(px(200.0))
        .selected(selected)
        .on_select(|_ix, _, _| {})
    // [/]
}
