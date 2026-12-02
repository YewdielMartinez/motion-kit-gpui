//! split_view page.

use gpui::{AnyElement, Context, FontWeight, Window, div, prelude::*, px};
use mk_ui::resizable::SplitDirection;
use mk_ui::split_view::SplitView;
use mk_ui::{Button, ButtonSize, Toggle};

use crate::app::Gallery;
use crate::pages::P;

pub struct SplitViewPageState {
    h_ratio: f32,
    h_collapsed: bool,
    v_ratio: f32,
    v_collapsed: bool,
}

impl Default for SplitViewPageState {
    fn default() -> Self {
        Self {
            h_ratio: 0.30,
            h_collapsed: false,
            v_ratio: 0.62,
            v_collapsed: false,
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
    let (h_ratio, h_collapsed, v_ratio, v_collapsed) = {
        let st = g.state::<SplitViewPageState>();
        (st.h_ratio, st.h_collapsed, st.v_ratio, st.v_collapsed)
    };

    let this_toggle = p.this.clone();
    let toggle_btn = Toggle::new("sv-h-col-tg", t)
        .on(h_collapsed)
        .on_change(move |on, _, cx| {
            this_toggle.update(cx, |g, cx| {
                g.state::<SplitViewPageState>().h_collapsed = on;
                cx.notify();
            });
        });

    let this_reset = p.this.clone();
    let reset_btn = Button::ghost(
        "sv-h-reset",
        t,
        p.tr("Centrar (30 / 70)", "Reset (30 / 70)"),
    )
    .size(ButtonSize::Sm)
    .on_click(move |_, _, cx| {
        this_reset.update(cx, |g, cx| {
            let st = g.state::<SplitViewPageState>();
            st.h_ratio = 0.30;
            st.h_collapsed = false;
            cx.notify();
        });
    });

    let h_controls = p
        .row(16.0)
        .items_center()
        .child(p.cell(p.tr("Sidebar colapsado", "Sidebar collapsed"), toggle_btn))
        .child(
            p.cell(
                p.tr("Proporción", "Ratio"),
                div()
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded_full()
                    .bg(c.surface_2)
                    .text_size(px(12.0))
                    .text_color(c.text)
                    .whitespace_nowrap()
                    .child(if h_collapsed {
                        "0 % · 100 %".to_string()
                    } else {
                        format!(
                            "{:.0} % · {:.0} %",
                            h_ratio * 100.0,
                            (1.0 - h_ratio) * 100.0
                        )
                    }),
            ),
        )
        .child(reset_btn);

    let sidebar = div()
        .size_full()
        .p(px(14.0))
        .bg(c.surface_0)
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(13.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.text)
                .child(p.tr("Barra lateral", "Sidebar")),
        )
        .child(
            div()
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(c.muted)
                .child(p.tr(
                    "Panel colapsable con Enter, Espacio o doble clic en el divisor.",
                    "Collapsible with Enter, Space, or double-click on the handle.",
                )),
        );

    let editor = div()
        .size_full()
        .p(px(16.0))
        .bg(c.surface_1)
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(13.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.text)
                .child(p.tr("Editor principal", "Main editor")),
        )
        .child(
            div()
                .text_size(px(12.5))
                .line_height(px(19.0))
                .text_color(c.muted)
                .child(p.tr(
                    "SplitView envuelve Resizable en una superficie redondeada de 20 px con borde outline_soft y manejo directo de ratio: f32.",
                    "SplitView wraps Resizable in a 20 px rounded surface with outline_soft border and a single f32 ratio API.",
                )),
        );

    let this_hc = p.this.clone();
    let this_hcol = p.this.clone();
    let horizontal_demo = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(h_controls)
        .child(
            SplitView::new("sv-horizontal", t, h_ratio)
                .direction(SplitDirection::Horizontal)
                .h(px(220.0))
                .min_ratio(0.18)
                .max_ratio(0.65)
                .collapsible(true)
                .collapsed(h_collapsed)
                .first(sidebar)
                .second(editor)
                .on_change(move |next, _, cx| {
                    this_hc.update(cx, |g, cx| {
                        g.state::<SplitViewPageState>().h_ratio = next;
                        cx.notify();
                    });
                })
                .on_collapse(move |shut, _, cx| {
                    this_hcol.update(cx, |g, cx| {
                        g.state::<SplitViewPageState>().h_collapsed = shut;
                        cx.notify();
                    });
                }),
        );

    let this_vc = p.this.clone();
    let this_vcol = p.this.clone();
    let vertical_demo = SplitView::new("sv-vertical", t, v_ratio)
        .direction(SplitDirection::Vertical)
        .h(px(250.0))
        .max_w(px(580.0))
        .min_ratio(0.25)
        .max_ratio(0.80)
        .collapsible(true)
        .collapsed(v_collapsed)
        .first(
            div()
                .size_full()
                .p(px(14.0))
                .bg(c.surface_0)
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.text)
                        .child(p.tr("Código fuente", "Source code")),
                )
                .child(div().text_size(px(12.0)).text_color(c.muted).child(p.tr(
                    "Arriba/Abajo ajusta la división vertical.",
                    "Up/Down arrows adjust the vertical split.",
                ))),
        )
        .second(
            div()
                .size_full()
                .p(px(14.0))
                .bg(c.surface_1)
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.text)
                        .child(p.tr("Consola integrada", "Integrated console")),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(format!(
                            "{:.0} % / {:.0} %",
                            v_ratio * 100.0,
                            (1.0 - v_ratio) * 100.0
                        )),
                ),
        )
        .on_change(move |next, _, cx| {
            this_vc.update(cx, |g, cx| {
                g.state::<SplitViewPageState>().v_ratio = next;
                cx.notify();
            });
        })
        .on_collapse(move |shut, _, cx| {
            this_vcol.update(cx, |g, cx| {
                g.state::<SplitViewPageState>().v_collapsed = shut;
                cx.notify();
            });
        });

    let states = p
        .row(20.0)
        .child(
            p.cell(
                p.tr("Reposo", "Rest"),
                SplitView::new("sv-state-rest", t, 0.38)
                    .w(px(240.0))
                    .h(px(110.0))
                    .min_h(px(110.0))
                    .first(div().p(px(10.0)).bg(c.surface_0).child("Nav"))
                    .second(div().p(px(10.0)).child("Doc")),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                SplitView::new("sv-state-focus", t, 0.38)
                    .w(px(240.0))
                    .h(px(110.0))
                    .min_h(px(110.0))
                    .handle_id("sv-handle-focus")
                    .first(div().p(px(10.0)).bg(c.surface_0).child("Nav"))
                    .second(div().p(px(10.0)).child("Doc")),
            ),
        )
        .child(
            p.cell(
                p.tr("Colapsado", "Collapsed"),
                SplitView::new("sv-state-collapsed", t, 0.38)
                    .w(px(240.0))
                    .h(px(110.0))
                    .min_h(px(110.0))
                    .collapsible(true)
                    .collapsed(true)
                    .first(div().p(px(10.0)).bg(c.surface_0).child("Nav"))
                    .second(div().p(px(10.0)).child("Doc")),
            ),
        );

    p.section_page(
        p.tr(
            "Divisor de dos áreas sobre Resizable con marco surface_1 de 20 px, límites min/max, modo horizontal o vertical y panel primario colapsable.",
            "Two-pane split wrapper over Resizable with a 20 px surface_1 frame, min/max ratio bounds, horizontal or vertical axis, and a collapsible primary pane.",
        ),
        vec![
            p.example(
                p.tr("Sidebar + editor colapsable", "Collapsible sidebar + editor"),
                Some(p.tr(
                    "Arrastra el divisor o usa Tab + flechas / Home / End. Enter, Espacio o doble clic colapsan el sidebar.",
                    "Drag the handle or use Tab + arrows / Home / End. Enter, Space, or double click collapse the sidebar.",
                )),
                horizontal_demo,
                Some("split-view"),
            ),
            p.example(
                p.tr("División vertical", "Vertical split"),
                Some(p.tr(
                    "Ideal para separar editor arriba y terminal o salida abajo.",
                    "Designed for stacking an editor above a terminal or output panel.",
                )),
                vertical_demo,
                None,
            ),
            p.example(
                p.tr("Estados", "States"),
                Some(p.tr(
                    "Reposo, foco de teclado en el divisor y sidebar colapsado.",
                    "Rest, keyboard focus ring on the handle, and collapsed sidebar.",
                )),
                states,
                None,
            ),
        ],
    )
}
