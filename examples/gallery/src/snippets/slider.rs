//! Snippets of the `slider` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::{RangeSlider, Slider};

use super::Settings;

fn slider(theme: &Theme, this: Entity<Settings>, volume: f32) -> impl IntoElement {
    // [slider]
    Slider::new("volume", theme)
        .range(0.0, 100.0)
        .value(volume)
        .default_value(60.0) // marca + doble clic para volver
        .step(1.0)
        .width(220.0)
        .bubble_always(true)
        .format(|v| format!("{v:.0} %").into())
        .on_change(move |v, _, cx| {
            this.update(cx, |s, cx| {
                s.volume = v;
                cx.notify();
            })
        })
    // [/]
}

fn range_slider(theme: &Theme, low: f32, high: f32) -> impl IntoElement {
    // [range-slider]
    RangeSlider::new("price-range", theme)
        .range(0.0, 100.0)
        .values(low, high)
        .min_gap(10.0)
        .step(5.0)
        .width(240.0)
        .bubble_always(true)
        .format(|v| format!("{v:.0} €").into())
        .on_change(|_start, _end, _, _| { /* store (start, end) */ })
    // [/]
}
