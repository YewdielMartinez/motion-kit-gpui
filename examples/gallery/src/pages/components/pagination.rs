//! pagination page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::pagination::Pagination;
use mk_ui::{Checkbox, SegmentedControl};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Clone, Copy)]
struct PaginationPageState {
    page: usize,
    siblings: usize,
    show_edges: bool,
    compact: bool,
    sib0_page: usize,
    sib2_page: usize,
    edges_page: usize,
    compact_page: usize,
}

impl Default for PaginationPageState {
    fn default() -> Self {
        Self {
            page: 4,
            siblings: 1,
            show_edges: false,
            compact: false,
            sib0_page: 8,
            sib2_page: 10,
            edges_page: 10,
            compact_page: 5,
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
    let st = *g.state::<PaginationPageState>();

    let this_live = p.this.clone();
    let live = Pagination::new("pg-live", t, st.page, 20)
        .siblings(st.siblings)
        .show_edges(st.show_edges)
        .compact(st.compact)
        .on_change(move |next, _, cx| {
            this_live.update(cx, |g, cx| {
                g.state::<PaginationPageState>().page = next;
                cx.notify();
            });
        });

    let this_edges = p.this.clone();
    let edges_toggle = Checkbox::new("pg-opt-edges", t)
        .label(p.tr("Extremos", "Show edges"))
        .checked(st.show_edges)
        .on_change(move |on, _, cx| {
            this_edges.update(cx, |g, cx| {
                g.state::<PaginationPageState>().show_edges = on;
                cx.notify();
            });
        });

    let this_compact = p.this.clone();
    let compact_toggle = Checkbox::new("pg-opt-compact", t)
        .label(p.tr("Compacto", "Compact"))
        .checked(st.compact)
        .on_change(move |on, _, cx| {
            this_compact.update(cx, |g, cx| {
                g.state::<PaginationPageState>().compact = on;
                cx.notify();
            });
        });

    let this_sib = p.this.clone();
    let sib_picker = SegmentedControl::new("pg-opt-siblings", t, ["0", "1", "2"])
        .compact(true)
        .selected(st.siblings.min(2))
        .on_change(move |ix, _, cx| {
            this_sib.update(cx, |g, cx| {
                g.state::<PaginationPageState>().siblings = ix;
                cx.notify();
            });
        });

    let interactive = div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(16.0))
        .child(
            p.row(16.0)
                .items_center()
                .child(edges_toggle)
                .child(compact_toggle)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(c.muted)
                                .whitespace_nowrap()
                                .child("siblings:"),
                        )
                        .child(sib_picker),
                ),
        )
        .child(live)
        .child(
            p.row(16.0)
                .items_center()
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(format!("{} {} / 20", p.tr("Página", "Page"), st.page)),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(p.tr(
                            "Teclado: ← / → · Home · End · Enter / Space",
                            "Keyboard: ← / → · Home · End · Enter / Space",
                        )),
                ),
        );

    let this_s0 = p.this.clone();
    let sib0 = Pagination::new("pg-sib0", t, st.sib0_page, 20)
        .siblings(0)
        .on_change(move |next, _, cx| {
            this_s0.update(cx, |g, cx| {
                g.state::<PaginationPageState>().sib0_page = next;
                cx.notify();
            });
        });

    let this_s2 = p.this.clone();
    let sib2 = Pagination::new("pg-sib2", t, st.sib2_page, 20)
        .siblings(2)
        .on_change(move |next, _, cx| {
            this_s2.update(cx, |g, cx| {
                g.state::<PaginationPageState>().sib2_page = next;
                cx.notify();
            });
        });

    let this_ed = p.this.clone();
    let with_edges = Pagination::new("pg-edges", t, st.edges_page, 20)
        .show_edges(true)
        .on_change(move |next, _, cx| {
            this_ed.update(cx, |g, cx| {
                g.state::<PaginationPageState>().edges_page = next;
                cx.notify();
            });
        });

    let this_cp = p.this.clone();
    let compact_demo = Pagination::new("pg-compact", t, st.compact_page, 20)
        .compact(true)
        .show_edges(true)
        .on_change(move |next, _, cx| {
            this_cp.update(cx, |g, cx| {
                g.state::<PaginationPageState>().compact_page = next;
                cx.notify();
            });
        });

    let variants = div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(18.0))
        .child(p.cell("siblings(0)", sib0))
        .child(p.cell("siblings(2)", sib2))
        .child(p.cell("show_edges(true)", with_edges))
        .child(p.cell("compact(true) + show_edges(true)", compact_demo));

    let states = p
        .row(24.0)
        .child(p.cell(
            p.tr("Inicio (página 1)", "Start (page 1)"),
            Pagination::new("pg-start", t, 1, 12),
        ))
        .child(p.cell(
            p.tr("Final (página 12)", "End (page 12)"),
            Pagination::new("pg-end", t, 12, 12),
        ))
        .child(p.cell(
            p.tr("Foco de teclado", "Keyboard focus"),
            Pagination::new("pg-focus", t, 3, 12),
        ))
        .child(p.cell(
            p.tr("Deshabilitado", "Disabled"),
            Pagination::new("pg-off", t, 3, 12).disabled(true),
        ));

    let parity = p.caption(p.tr(
        "Paridad web: el kit web desliza una píldora de acento bajo la página activa y anima los números que entran desde blur. Botones redondos de 40 px como en el web, píldora selected_fill que se desliza en 400 ms (SWATCH), números que entran con pop 0.6 → 1 (300 ms, POP), capas de estado Material y press_squash en cada botón, modos show_edges (iconos ToTop rotados) y compact (\"3 / 12\"), 0 frames en reposo y actualización instantánea bajo movimiento reducido.",
        "Web parity: the web kit glides an accent pill under the active page and pops new numbers in from a blur. 40 px round buttons as on the web, a selected_fill pill gliding in 400 ms (SWATCH), new numbers popping 0.6 → 1 (300 ms, POP), Material state layers and press_squash per button, show_edges (rotated ToTop icons) and compact (\"3 / 12\") modes, 0 frames at rest, and instant updates under reduced motion.",
    ));

    p.section_page(
        p.tr(
            "Paginación acotada con elipsis inteligente (sin ocultar un único dígito intermedio), modos compacto y extremos, y navegación completa por teclado.",
            "Bounded pagination with smart ellipsis (never collapsing a single intermediate digit), compact and edge modes, and full keyboard navigation.",
        ),
        vec![
            p.example(
                p.tr("Demo interactiva · 20 páginas", "Interactive demo · 20 pages"),
                Some(p.tr(
                    "Alterna extremos, modo compacto o siblings y navega con clic o teclado.",
                    "Toggle edges, compact mode, or siblings and navigate by pointer or keyboard.",
                )),
                interactive,
                Some("pagination"),
            ),
            p.example(p.tr("Modos y densidad", "Modes and density"), None, variants, None),
            p.example(
                p.tr("Estados y límites", "States and bounds"),
                Some(p.tr(
                    "Los botones de retroceso y avance se atenúan individualmente (0.38) en los extremos 1 y total.",
                    "Previous and next buttons dim individually (0.38) at bounds 1 and total.",
                )),
                states,
                None,
            ),
            p.example(p.tr("Nota de paridad", "Parity note"), None, parity, None),
        ],
    )
}
