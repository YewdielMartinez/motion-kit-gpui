//! Snippets of the `copy_button` page (compile-checked; see `snippets/mod.rs`).

use std::time::Instant;

use gpui::{Context, Entity, IntoElement, Render, Window, div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::animated_check::AnimatedCheck;
use mk_ui::copy_button::{CopyButton, CopyFeedback};

struct CopySnippetState {
    feedback: CopyFeedback,
}

impl Render for CopySnippetState {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn copy_button(
    theme: &Theme,
    this: Entity<CopySnippetState>,
    copied_at: Option<Instant>,
) -> impl IntoElement {
    // [copy-button]
    let handle = this.clone();
    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(
            CopyButton::new("copy-cmd", theme, "cargo test -p mk_ui")
                .copied_at(copied_at)
                .on_copy(move |_, cx| {
                    handle.update(cx, |s, cx| {
                        s.feedback.schedule_revert(cx);
                    });
                }),
        )
        .child(
            CopyButton::new("copy-labeled", theme, "cargo test -p mk_ui")
                .label("Copiar")
                .copied_label("Copiado")
                .copied_at(copied_at)
                .on_copy(move |_, cx| {
                    this.update(cx, |s, cx| {
                        s.feedback.schedule_revert(cx);
                    });
                }),
        )
    // [/]
}

fn animated_check(theme: &Theme, started: Option<Instant>) -> impl IntoElement {
    AnimatedCheck::new(theme.colors.success.into())
        .size(px(16.0))
        .stroke_width(px(2.0))
        .animate_from(started)
}
