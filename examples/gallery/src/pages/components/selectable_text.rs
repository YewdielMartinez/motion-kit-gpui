//! selectable_text page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::SelectableText;

use crate::app::Gallery;
use crate::pages::P;
use crate::pages::SELECTABLE;

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    g.demo.sync_selection(p.l);
    g.demo.selection.set_color(t.colors.text);
    let group = &g.demo.selection;
    let w = (p.width - 48.0).min(640.0);
    let body = group
        .container("sel-text", t)
        .w(px(w))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .text_size(px(14.0))
        .line_height(px(22.0))
        .children(SELECTABLE.iter().enumerate().map(|(ix, (es, en))| {
            div()
                .w(px(w))
                .child(SelectableText::new(group, ix, p.l.t(es, en)))
        }));
    p.section_page(
        p.tr(
            "Texto con selección real para gpui 0.2.2: arrastrar, doble y triple clic, Mayús+clic, Ctrl+A y Ctrl+C, también entre párrafos.",
            "Text with real selection for gpui 0.2.2: drag, double and triple click, Shift+click, Ctrl+A and Ctrl+C, across paragraphs too.",
        ),
        vec![p.example(
            p.tr("Selecciona", "Select"),
            Some(p.tr("Prueba un triple clic o arrastra de un párrafo al siguiente.", "Try a triple click or drag from one paragraph to the next.")),
            body,
            Some("selectable-text"),
        )],
    )
}
