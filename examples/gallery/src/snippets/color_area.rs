//! Snippets of the `color_area` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::{ColorArea, ColorChannel, ColorSlider, Hsva};

use super::Settings;

fn color_area(theme: &Theme, this: Entity<Settings>, hsva: Hsva) -> impl IntoElement {
    // [color-area]
    let area_this = this.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            ColorArea::new("sv-area", theme)
                .hsva(hsva)
                .width(240.0)
                .height(176.0)
                .on_change_hsva(move |_next, _, cx| {
                    area_this.update(cx, |_s, cx| cx.notify());
                }),
        )
        .child(
            ColorSlider::new("sv-hue", theme)
                .channel(ColorChannel::Hue)
                .hsva(hsva)
                .width(240.0)
                .on_change_hsva(move |_next, _, cx| {
                    this.update(cx, |_s, cx| cx.notify());
                }),
        )
    // [/]
}
