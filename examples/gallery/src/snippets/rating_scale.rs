//! Snippets of the `rating-scale` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Context, Entity, IntoElement, Render, Window, div};
use mk_theme::Theme;
use mk_ui::{RatingScale, RatingScaleVariant};

struct RatingScaleSnippetState {
    recommend: Option<i32>,
    feeling: Option<i32>,
}

impl Render for RatingScaleSnippetState {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn rating_scale(
    theme: &Theme,
    this: Entity<RatingScaleSnippetState>,
    value: Option<i32>,
) -> impl IntoElement {
    // [rating-scale]
    RatingScale::new("recommend", theme, value)
        .label("¿Lo recomendarías?")
        .on_change(move |value, _, cx| {
            this.update(cx, |s, cx| {
                s.recommend = value;
                cx.notify();
            });
        })
    // [/]
}

fn rating_scale_sentiment(
    theme: &Theme,
    this: Entity<RatingScaleSnippetState>,
    value: Option<i32>,
) -> impl IntoElement {
    // [rating-scale-sentiment]
    RatingScale::new("feeling", theme, value)
        .variant(RatingScaleVariant::Sentiment)
        .on_change(move |value, _, cx| {
            this.update(cx, |s, cx| {
                s.feeling = value;
                cx.notify();
            });
        })
    // [/]
}
