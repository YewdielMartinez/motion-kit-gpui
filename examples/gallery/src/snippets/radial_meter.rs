//! Snippets of the `radial_meter` page (compile-checked; see `snippets/mod.rs`).

use std::time::Instant;

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::NumberFormat;
use mk_ui::radial_meter::{RadialMeter, RadialRing};

use super::Settings;

fn radial_meter(
    theme: &Theme,
    this: Entity<Settings>,
    selected: Option<usize>,
    started: Option<Instant>,
) -> impl IntoElement {
    // [radial-meter]
    RadialMeter::new("goals", theme)
        .sweep_degrees(270.0)
        .size(160.0)
        .stroke_width(12.0)
        .rings(vec![
            RadialRing::new("create", "Crear", 72.0, 100.0),
            RadialRing::new("learn", "Aprender", 56.0, 100.0),
            RadialRing::new("ship", "Publicar", 84.0, 100.0),
        ])
        .number_format(NumberFormat::ES)
        .selected(selected)
        .entered_at(started)
        .on_select(move |_, _, cx| this.update(cx, |_, cx| cx.notify()))
    // [/]
}
