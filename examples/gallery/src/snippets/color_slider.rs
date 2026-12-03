//! Snippets of the `color_slider` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, Rgba, prelude::*};
use mk_theme::Theme;
use mk_ui::{ColorChannel, ColorSlider};

use super::Settings;

fn color_slider(theme: &Theme, this: Entity<Settings>, color: Rgba) -> impl IntoElement {
    // [color-slider]
    ColorSlider::new("hue", theme)
        .channel(ColorChannel::Hue)
        .color(color)
        .show_value(true)
        .width(240.0)
        .on_change(move |_next, _, cx| {
            this.update(cx, |_s, cx| {
                // store next
                cx.notify();
            });
        })
    // [/]
}
