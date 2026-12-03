//! Snippets of the `color_picker` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, Rgba, prelude::*};
use mk_theme::Theme;
use mk_ui::{ColorFormat, ColorPicker};

use super::Settings;

fn color_picker(theme: &Theme, this: Entity<Settings>, color: Rgba) -> impl IntoElement {
    // [color-picker]
    ColorPicker::new("accent-picker", theme)
        .color(color)
        .format(ColorFormat::Hex)
        .alpha(true)
        .label("Acento")
        .on_change(move |_next, _, cx| {
            this.update(cx, |_s, cx| {
                // store next
                cx.notify();
            });
        })
    // [/]
}
