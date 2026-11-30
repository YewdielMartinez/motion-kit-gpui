//! list page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{Icon, ListRow, RowStatus, VirtualList};

use super::{ROWS, click, noop};
use crate::app::Gallery;
use crate::pages::P;

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let l = p.l;
    let sel = g.demo.row_sel;
    let card_w = 420.0_f32.min(p.width - 48.0);
    let rows = div()
        .w(px(card_w))
        .p(px(6.0))
        .rounded(px(14.0))
        .bg(t.colors.bg)
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            ListRow::new("lr-0", t)
                .title(l.t(ROWS[0].0, ROWS[0].1))
                .subtitle(ROWS[0].2)
                .meta(ROWS[0].3)
                .status(RowStatus::Done)
                .selected(true)
                .on_click(noop),
        )
        .child(
            ListRow::new("lr-1", t)
                .title(l.t(ROWS[1].0, ROWS[1].1))
                .subtitle(ROWS[1].2)
                .meta(ROWS[1].3)
                .status(RowStatus::Waiting)
                .on_click(noop),
        )
        .child(
            ListRow::new("lr-2", t)
                .icon(Icon::Folder)
                .title("crates/mk_ui")
                .meta("24")
                .on_click(noop),
        )
        .child(
            ListRow::new("lr-3", t)
                .icon(Icon::Settings)
                .title(l.t("Solo título", "Title only"))
                .on_click(noop),
        );
    let this = p.this.clone();
    let theme = *t;
    let list = VirtualList::new("lr-virtual", 10_000, ListRow::HEIGHT, move |range, _, _| {
        range
            .map(|ix| {
                let (es, en, sub, meta, st) = ROWS[ix % ROWS.len()];
                let st = if st == RowStatus::Working {
                    RowStatus::Waiting
                } else {
                    st
                };
                ListRow::new(("lr-row", ix), &theme)
                    .title(format!("{} · {}", l.t(es, en), ix + 1))
                    .subtitle(sub)
                    .meta(meta)
                    .status(st)
                    .selected(ix == sel)
                    .on_click(click(&this, move |d| d.row_sel = ix))
                    .into_any_element()
            })
            .collect()
    })
    .track_scroll(g.demo.list_scroll.clone())
    .h(px(ListRow::HEIGHT * 6.0));
    let virt = div()
        .w(px(card_w))
        .p(px(6.0))
        .rounded(px(14.0))
        .bg(t.colors.bg)
        .child(list);
    p.section_page(
        p.tr(
            "ListRow es la fila de 44 px de listas, menús y paneles (título, subtítulo, metadato, estado). VirtualList pinta solo las filas visibles de listas de cualquier tamaño.",
            "ListRow is the 44 px row of lists, menus and panels (title, subtitle, meta, status). VirtualList only paints the visible rows of lists of any size.",
        ),
        vec![
            p.example("ListRow", None, rows, Some("list-row")),
            p.example(
                p.tr("VirtualList · 10 000 filas", "VirtualList · 10,000 rows"),
                Some(p.tr("Desplázate y elige una fila: solo existen las que se ven.", "Scroll and pick a row: only the visible ones exist.")),
                virt,
                Some("virtual-list"),
            ),
        ],
    )
}
