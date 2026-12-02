//! Snippets of the `skeleton` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::skeleton::{Skeleton, SkeletonAnimation};

fn skeleton(theme: &Theme) -> impl IntoElement {
    // [skeleton]
    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(Skeleton::circle(theme, px(40.0)))
                .child(div().flex_1().min_w_0().child(Skeleton::text(theme, 2))),
        )
        .child(
            Skeleton::block(theme, None, px(96.0))
                .radius(px(12.0))
                .animation(SkeletonAnimation::Pulse),
        )
    // [/]
}
