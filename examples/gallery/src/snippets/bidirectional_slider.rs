//! Snippets of the `bidirectional-slider` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::{BidirectionalIcons, BidirectionalSlider};

use super::Settings;

fn bidirectional_slider(theme: &Theme, this: Entity<Settings>, balance: f32) -> impl IntoElement {
    // [bidirectional-slider]
    BidirectionalSlider::new("balance", theme)
        .range(-100.0, 100.0)
        .origin(0.0) // el relleno nace aquí; doble clic vuelve
        .step(1.0)
        .value(balance)
        .width(320.0)
        .icons(BidirectionalIcons::Signs) // o Volume / None
        .on_change(move |v, _, cx| {
            this.update(cx, |s, cx| {
                s.volume = v;
                cx.notify();
            })
        })
    // [/]
}
