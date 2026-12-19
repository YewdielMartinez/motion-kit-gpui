//! Snippets of the `radar-chart` page (compile-checked; see `snippets/mod.rs`).

use gpui::prelude::*;
use mk_theme::Theme;
use mk_ui::chart::{RadarChart, RadarGrid, RadarSeries};

fn radar(theme: &Theme, selected: Option<usize>) -> impl IntoElement {
    // [radar-chart]
    RadarChart::new("profile", theme)
        .label("Perfil de proyectos")
        .axes(["Diseño", "Rapidez", "Calidad", "Soporte", "Alcance", "Claridad"])
        .series(vec![
            RadarSeries::from_values("Proyecto Norte", [88.0, 64.0, 92.0, 72.0, 68.0, 80.0]),
            RadarSeries::from_values("Proyecto Sur", [62.0, 90.0, 70.0, 88.0, 56.0, 64.0]),
        ])
        .max(100.0)
        .grid(RadarGrid::Polygon)
        .size(320.0)
        .selected(selected)
        .on_select(|_axis, _, _| {})
    // [/]
}
