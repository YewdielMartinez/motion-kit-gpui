//! Snippets of the `pagination` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Context, Entity, IntoElement, Render, Window, div};
use mk_theme::Theme;
use mk_ui::pagination::Pagination;

struct PaginationSnippetState {
    page: usize,
}

impl Render for PaginationSnippetState {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn pagination(
    theme: &Theme,
    this: Entity<PaginationSnippetState>,
    page: usize,
) -> impl IntoElement {
    // [pagination]
    Pagination::new("results-pages", theme, page, 20)
        .siblings(1)
        .show_edges(true)
        .on_change(move |next, _, cx| {
            this.update(cx, |s, cx| {
                s.page = next;
                cx.notify();
            });
        })
    // [/]
}
