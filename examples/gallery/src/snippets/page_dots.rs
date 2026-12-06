//! Snippets of the `page-dots` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Context, Entity, IntoElement, Render, Window, div};
use mk_theme::Theme;
use mk_ui::PageDots;

struct PageDotsSnippetState {
    page: usize,
}

impl Render for PageDotsSnippetState {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn page_dots(theme: &Theme, this: Entity<PageDotsSnippetState>, page: usize) -> impl IntoElement {
    // [page-dots]
    PageDots::new("carousel-dots", theme, 4, page).on_change(move |next, _, cx| {
        this.update(cx, |s, cx| {
            s.page = next;
            cx.notify();
        });
    })
    // [/]
}
