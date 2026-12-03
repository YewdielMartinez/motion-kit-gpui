//! Snippets of the `chart_tooltip` page (compile-checked; see `snippets/mod.rs`).

use gpui::prelude::*;
use mk_theme::Theme;
use mk_ui::chart_tooltip::{ChartTooltip, ChartTooltipEntry};

fn chart_tooltip(theme: &Theme, pinned: bool) -> impl IntoElement {
    // [chart-tooltip]
    let entries = vec![
        ChartTooltipEntry::new("Ingresos", 168.75, theme.colors.accent).previous(Some(150.0)),
        ChartTooltipEntry::new("Gastos", 91.2, theme.colors.error).previous(Some(95.0)),
    ];
    ChartTooltip::new("sales-tip", theme, "Marzo", entries)
        .pinned(pinned)
        .share(true)
        .on_pin(|_next, _, _| {})
    // [/]
}
