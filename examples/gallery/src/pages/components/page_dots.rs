//! page-dots page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{PageDots, Pill};

use crate::app::Gallery;
use crate::pages::P;

const SCENES: [(&str, &str); 4] = [
    ("Sierra", "Sierra"),
    ("Lago", "Lake"),
    ("Pinar", "Pine grove"),
    ("Dunas", "Dunes"),
];

#[derive(Default)]
struct PageDotsPageState {
    page: usize,
    many: usize,
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    let (page, many) = {
        let st = g.state::<PageDotsPageState>();
        (st.page, st.many)
    };
    let count = SCENES.len();
    let current = page.min(count - 1);
    let caption = p.tr(SCENES[current].0, SCENES[current].1);

    let slide = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(16.0))
        .child(
            div()
                .w(px(440.0))
                .max_w_full()
                .h(px(220.0))
                .rounded(px(20.0))
                .bg(c.surface_2)
                .p(px(24.0))
                .flex()
                .flex_col()
                .justify_between()
                .child(
                    div()
                        .text_size(px(58.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(gpui::Rgba { a: 0.16, ..c.text })
                        .child(format!("0{}", current + 1)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(caption),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(c.muted)
                                .whitespace_nowrap()
                                .child(format!("0{} / 0{count}", current + 1)),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child({
                    let this = p.this.clone();
                    Pill::new("pd-prev", &t)
                        .label("←")
                        .on_click(move |_, _, cx| {
                            this.update(cx, |g, cx| {
                                let st = g.state::<PageDotsPageState>();
                                st.page = (st.page + count - 1) % count;
                                cx.notify();
                            });
                        })
                })
                .child({
                    let this = p.this.clone();
                    PageDots::new("page-dots-live", &t, count, current).on_change(
                        move |next, _, cx| {
                            this.update(cx, |g, cx| {
                                g.state::<PageDotsPageState>().page = next;
                                cx.notify();
                            });
                        },
                    )
                })
                .child({
                    let this = p.this.clone();
                    Pill::new("pd-next", &t)
                        .label("→")
                        .on_click(move |_, _, cx| {
                            this.update(cx, |g, cx| {
                                let st = g.state::<PageDotsPageState>();
                                st.page = (st.page + 1) % count;
                                cx.notify();
                            });
                        })
                }),
        );

    let many_dots = {
        let this = p.this.clone();
        PageDots::new("page-dots-many", &t, 10, many.min(9)).on_change(move |next, _, cx| {
            this.update(cx, |g, cx| {
                g.state::<PageDotsPageState>().many = next;
                cx.notify();
            });
        })
    };

    let disabled = PageDots::new("page-dots-disabled", &t, 4, 1).disabled(true);

    let lead = p.tr(
        "Indicador de páginas con una píldora que se estira al cambiar: el borde delantero crece 0,18 s con WIPE y aplasta el alto a 0,68, y la cola alcanza el destino en 0,48 s con SWATCH desde 0,13 s. Los puntos son botones de 44 px; el activo se oculta y solo queda la píldora.",
        "Page indicator with a pill that stretches on change: the leading edge grows for 0.18 s on WIPE and squashes to 0.68 height, then the tail reaches the target over 0.48 s on SWATCH from 0.13 s. Dots are 44 px buttons; the active one hides and only the pill remains.",
    );

    p.section_page(
        lead,
        vec![
            p.example(
                p.tr("Carrusel", "Carousel"),
                Some(p.tr(
                    "Haz clic en un punto o usa ←/→, Home y End cuando el indicador tiene el foco. El punto actual es el único tab stop (roving tabindex).",
                    "Click a dot or use ←/→, Home and End while the indicator is focused. The current dot is the only tab stop (roving tabindex).",
                )),
                slide,
                Some("page-dots"),
            ),
            p.example(
                p.tr("Muchas páginas", "Many pages"),
                Some(p.tr(
                    "Hasta 20 puntos, como el web. El riel no crece fuera de la tarjeta.",
                    "Up to 20 dots, like the web. The rail never grows outside its card.",
                )),
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(10.0))
                    .py(px(8.0))
                    .child(many_dots)
                    .child(p.caption(p.tr(
                        "10 páginas · elige con clic o teclado",
                        "10 pages · pick with the pointer or keyboard",
                    ))),
                None,
            ),
            p.example(
                p.tr("Deshabilitado", "Disabled"),
                Some(p.tr(
                    "A 0,4 de opacidad, sin foco ni clic. La píldora también se atenúa.",
                    "At 0.4 opacity, with no focus or click. The pill dims too.",
                )),
                div().py(px(8.0)).child(disabled),
                None,
            ),
        ],
    )
}
