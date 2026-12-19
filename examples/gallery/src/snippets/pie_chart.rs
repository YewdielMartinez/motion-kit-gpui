//! Snippets of the `pie-chart` page (compile-checked; see `snippets/mod.rs`).

use gpui::prelude::*;
use mk_theme::Theme;
use mk_ui::chart::{PieChart, PieSlice};

fn pie(theme: &Theme, selected: Option<usize>) -> impl IntoElement {
    // [pie-chart]
    PieChart::new("revenue", theme)
        .label("Ingresos por canal")
        .data(vec![
            PieSlice::new("Tienda", 480.0),
            PieSlice::new("En línea", 320.0),
            PieSlice::new("Mayoreo", 180.0),
        ])
        .donut(0.64)
        .size(260.0)
        .total_label("Ingresos")
        .selected(selected)
        .on_select(|_ix, _, _| {})
    // [/]
}
