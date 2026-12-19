//! Snippets of the `like-button` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::LikeButton;

use super::Settings;

fn like_button(theme: &Theme, this: Entity<Settings>, liked: bool, count: usize) -> impl IntoElement {
    // [like-button]
    LikeButton::new("like", theme)
        .liked(liked)
        .count(count)
        .on_change(move |next, next_count, _, cx| {
            this.update(cx, |s, cx| {
                // store `next` / `next_count` in your model
                s.open = next;
                let _ = next_count;
                cx.notify();
            });
        })
    // [/]
}
