//! Snippets of the `stat_card` page (compile-checked; see `snippets/mod.rs`).

use gpui::prelude::*;
use mk_icons::Icon;
use mk_theme::Theme;
use mk_ui::NumberFormat;
use mk_ui::stat_card::{StatCard, TrendDirection};

fn stat_card(theme: &Theme) -> impl IntoElement {
    // [stat-card]
    StatCard::new("revenue", theme, "Ingresos", 14280.0)
        .format(NumberFormat::ES.prefix("$"))
        .icon(Icon::Bolt)
        .trend(TrendDirection::Up, "+14.2 %")
        .spark(vec![18.0, 21.0, 20.0, 27.0, 34.0])
        .caption("Últimos 30 días")
    // [/]
}
