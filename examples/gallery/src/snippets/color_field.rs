//! Snippets of the `color_field` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, Rgba, prelude::*};
use mk_theme::Theme;
use mk_ui::{ColorField, ColorFormat, SwatchSide};

use super::Settings;

fn color_field(theme: &Theme, this: Entity<Settings>, color: Rgba) -> impl IntoElement {
    // [color-field]
    ColorField::new("accent-hex", theme)
        .color(color)
        .format(ColorFormat::Hex)
        .alpha(true)
        .swatch_side(SwatchSide::Left)
        .width(220.0)
        .on_change(move |_next, _, cx| {
            this.update(cx, |_s, cx| {
                // store next
                cx.notify();
            });
        })
    // [/]
}
