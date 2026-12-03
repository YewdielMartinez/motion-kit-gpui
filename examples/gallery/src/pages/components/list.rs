//! list page.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, ScrollStrategy, UniformListScrollHandle, Window, div, prelude::*, px,
};
use mk_ui::motion;
use mk_ui::{Button, ButtonSize, Icon, ListRow, RowStatus, VirtualList};

use super::{ROWS, click, noop};
use crate::app::Gallery;
use crate::pages::P;

struct ListPageState {
    extra_rows: usize,
    enter_from: usize,
    enter_started: Option<Instant>,
    page_scroll: UniformListScrollHandle,
    page_count: usize,
    page_loading: bool,
    page_has_more: bool,
    page_enter_from: usize,
    page_enter_started: Option<Instant>,
    page_gen: u64,
}

impl Default for ListPageState {
    fn default() -> Self {
        Self {
            extra_rows: 0,
            enter_from: 0,
            enter_started: None,
            page_scroll: UniformListScrollHandle::new(),
            page_count: 24,
            page_loading: false,
            page_has_more: true,
            page_enter_from: 0,
            page_enter_started: None,
            page_gen: 0,
        }
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let l = p.l;
    let sel = g.demo.row_sel;
    let (
        extra_rows,
        enter_from,
        enter_started,
        page_scroll,
        page_count,
        page_loading,
        page_has_more,
        page_enter_from,
        page_enter_started,
    ) = {
        let st = g.state::<ListPageState>();
        (
            st.extra_rows,
            st.enter_from,
            st.enter_started,
            st.page_scroll.clone(),
            st.page_count,
            st.page_loading,
            st.page_has_more,
            st.page_enter_from,
            st.page_enter_started,
        )
    };
    let total = 10_000 + extra_rows;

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
    let list = VirtualList::new("lr-virtual", total, ListRow::HEIGHT, move |range, _, _| {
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
    .theme(t)
    .track_scroll(g.demo.list_scroll.clone())
    .show_position_pill(true)
    .enter_from(enter_from, enter_started)
    .h(px(ListRow::HEIGHT * 6.0));

    let this_add = p.this.clone();
    let add_btn = Button::tonal("lr-add-rows", t, p.tr("Añadir 5 filas", "Add 5 rows"))
        .size(ButtonSize::Sm)
        .on_click(move |_, _, cx| {
            this_add.update(cx, |g, cx| {
                let st = g.state::<ListPageState>();
                let prev_len = 10_000 + st.extra_rows;
                st.extra_rows += 5;
                st.enter_from = prev_len;
                st.enter_started = Some(motion::now());
                g.demo
                    .list_scroll
                    .scroll_to_item(prev_len + 4, ScrollStrategy::Bottom);
                cx.notify();
            });
        });

    let virt = div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(12.0))
        .child(
            p.row(12.0).items_center().child(add_btn).child(
                div()
                    .text_size(px(12.0))
                    .text_color(c.muted)
                    .whitespace_nowrap()
                    .child(format!("{total} {}", p.tr("filas", "rows"))),
            ),
        )
        .child(
            div()
                .w(px(card_w))
                .p(px(6.0))
                .rounded(px(14.0))
                .bg(t.colors.bg)
                .child(list),
        );

    let this_end = p.this.clone();
    let this_reset_page = p.this.clone();
    let theme_page = *t;
    let paged_list = VirtualList::new(
        "lr-paged",
        page_count,
        ListRow::HEIGHT,
        move |range, _, _| {
            range
                .map(|ix| {
                    let (es, en, sub, meta, _) = ROWS[ix % ROWS.len()];
                    ListRow::new(("lr-paged-row", ix), &theme_page)
                        .title(format!("{} · {}", l.t(es, en), ix + 1))
                        .subtitle(sub)
                        .meta(meta)
                        .status(RowStatus::Done)
                        .into_any_element()
                })
                .collect()
        },
    )
    .theme(t)
    .track_scroll(page_scroll)
    .show_position_pill(true)
    .loading_more(page_loading)
    .has_more(page_has_more)
    .end_label(p.tr("No hay más elementos", "No more items"))
    .enter_from(page_enter_from, page_enter_started)
    .on_end_reached(move |_, cx| {
        this_end.update(cx, |g, cx| {
            let st = g.state::<ListPageState>();
            if st.page_loading || !st.page_has_more {
                return;
            }
            st.page_loading = true;
            let req_gen = st.page_gen;
            cx.notify();
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(450))
                    .await;
                let _ = this.update(cx, |g, cx| {
                    let st = g.state::<ListPageState>();
                    if st.page_gen != req_gen {
                        return;
                    }
                    st.page_loading = false;
                    let prev = st.page_count;
                    st.page_count = (st.page_count + 12).min(48);
                    st.page_enter_from = prev;
                    st.page_enter_started = Some(motion::now());
                    if st.page_count >= 48 {
                        st.page_has_more = false;
                    }
                    cx.notify();
                });
            })
            .detach();
        });
    })
    .h(px(ListRow::HEIGHT * 5.0));

    let reset_page_btn = Button::outlined("lr-page-reset", t, p.tr("Reiniciar", "Reset"))
        .size(ButtonSize::Sm)
        .on_click(move |_, _, cx| {
            this_reset_page.update(cx, |g, cx| {
                let st = g.state::<ListPageState>();
                st.page_gen = st.page_gen.wrapping_add(1);
                st.page_count = 24;
                st.page_loading = false;
                st.page_has_more = true;
                st.page_enter_from = 0;
                st.page_enter_started = None;
                st.page_scroll.scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            });
        });

    let paged = div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(12.0))
        .child(
            p.row(12.0).items_center().child(reset_page_btn).child(
                div()
                    .text_size(px(12.0))
                    .text_color(c.muted)
                    .whitespace_nowrap()
                    .child(format!("{page_count} / 48 {}", p.tr("filas", "rows"))),
            ),
        )
        .child(
            div()
                .w(px(card_w))
                .p(px(6.0))
                .rounded(px(14.0))
                .bg(t.colors.bg)
                .child(paged_list),
        );

    p.section_page(
        p.tr(
            "ListRow es la fila de 44 px de listas, menús y paneles (título, subtítulo, metadato, estado). VirtualList pinta solo las filas visibles de listas de cualquier tamaño.",
            "ListRow is the 44 px row of lists, menus and panels (title, subtitle, meta, status). VirtualList only paints the visible rows of lists of any size.",
        ),
        vec![
            p.example("ListRow", None, rows, Some("list-row")),
            p.example(
                p.tr("VirtualList · 10 000 filas", "VirtualList · 10,000 rows"),
                Some(p.tr(
                    "Desplázate y elige una fila: solo existen las que se ven. Al hacer scroll aparece la píldora flotante de posición arriba a la derecha.",
                    "Scroll and pick a row: only the visible ones exist. Scrolling shows the floating position pill at top-right.",
                )),
                virt,
                Some("virtual-list"),
            ),
            p.example(
                p.tr("Paginación infinita", "Infinite pagination"),
                Some(p.tr(
                    "Desplázate hasta el final para disparar on_end_reached, mostrar \"Cargando…\" con Spinner y terminar con \"No hay más elementos\".",
                    "Scroll to the bottom to trigger on_end_reached, show \"Cargando…\" with Spinner, and finish with the end label.",
                )),
                paged,
                None,
            ),
        ],
    )
}
