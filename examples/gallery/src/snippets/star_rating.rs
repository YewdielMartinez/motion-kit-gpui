//! Snippets of the `star-rating` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Context, Entity, IntoElement, Render, Window, div};
use mk_theme::Theme;
use mk_ui::StarRating;

struct StarRatingSnippetState {
    score: f32,
}

impl Render for StarRatingSnippetState {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn star_rating(
    theme: &Theme,
    this: Entity<StarRatingSnippetState>,
    score: f32,
) -> impl IntoElement {
    // [star-rating]
    StarRating::new("session-stars", theme, score)
        .allow_clear(true)
        .on_change(move |value, _, cx| {
            this.update(cx, |s, cx| {
                s.score = value;
                cx.notify();
            });
        })
    // [/]
}
