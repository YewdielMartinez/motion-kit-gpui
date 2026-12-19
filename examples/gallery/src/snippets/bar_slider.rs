//! Snippets of the `bar-slider` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::BarSlider;

use super::Settings;

fn bar_slider(theme: &Theme, this: Entity<Settings>, level: f32) -> impl IntoElement {
    // [bar-slider]
    BarSlider::new("volume", theme)
        .label("Volumen principal")
        .range(0.0, 100.0)
        .step(1.0)
        .value(level)
        .bars(44) // 12…72 barras decorativas
        .width(420.0)
        .on_input(move |v, _, cx| {
            this.update(cx, |s, cx| {
                s.volume = v;
                cx.notify();
            })
        })
    // [/]
}
