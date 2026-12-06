//! scroll_area page.

use gpui::{AnyElement, Context, FontWeight, Window, div, point, prelude::*, px};
use mk_ui::scroll_area::{ScrollArea, ScrollAxis, ScrollHandle};
use mk_ui::{Button, ButtonSize, Card, CardTone, GhostButton, ListRow, Toggle, VirtualList};

use crate::app::Gallery;
use crate::pages::P;

pub struct ScrollAreaPageState {
    fade_edges: bool,
    to_top: bool,
    always_show: bool,
    v_handle: ScrollHandle,
}

impl Default for ScrollAreaPageState {
    fn default() -> Self {
        Self {
            fade_edges: true,
            to_top: true,
            always_show: true,
            v_handle: ScrollHandle::new(),
        }
    }
}

/// A `flex_1` ScrollArea next to a tall sibling, with buttons inside it and keyboard scrolling.
fn column_demo(p: &P) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let t2 = *t;
    div()
        .w(px(420.0_f32.min(p.width - 48.0)))
        .h(px(300.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .rounded(px(14.0))
        .bg(c.surface_1)
        .p(px(10.0))
        .child(
            div()
                .flex_none()
                .h(px(96.0))
                .rounded(px(10.0))
                .bg(c.surface_2)
                .p(px(12.0))
                .child(p.caption(p.tr(
                    "Hermano de 96 px (flex_none): el ScrollArea toma el resto de la columna",
                    "96 px sibling (flex_none): the ScrollArea takes the rest of the column",
                ))),
        )
        .child(
            ScrollArea::new("sa-demo-column", t)
                .keyboard(true)
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .p(px(4.0))
                .children((1..=24).map(move |i| {
                    div()
                        .flex_none()
                        .h(px(36.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px(px(10.0))
                        .rounded(px(10.0))
                        .bg(t2.colors.surface_0)
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(t2.colors.text)
                                .child(format!("Fila {i}")),
                        )
                        .child(
                            GhostButton::new(format!("sa-col-btn-{i}"), &t2, "Acción")
                                .on_click(|_, _, _| {}),
                        )
                })),
        )
        .into_any_element()
}

/// A VirtualList with the same scrollbar as ScrollArea.
fn virtual_demo(p: &P) -> AnyElement {
    let t = p.t;
    VirtualList::new(
        "sa-demo-vlist",
        2000,
        ListRow::HEIGHT,
        move |range, _, _| {
            range
                .map(|ix| {
                    ListRow::new(("sa-vl-row", ix), &t)
                        .title(format!("Elemento {ix}"))
                        .subtitle("VirtualList")
                        .on_click(|_, _, _| {})
                        .into_any_element()
                })
                .collect()
        },
    )
    .theme(&t)
    .w(px(420.0_f32.min(p.width - 48.0)))
    .h(px(260.0))
    .into_any_element()
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let (fade_edges, to_top, always_show, v_handle) = {
        let st = g.state::<ScrollAreaPageState>();
        (
            st.fade_edges,
            st.to_top,
            st.always_show,
            st.v_handle.clone(),
        )
    };

    let this_fade = p.this.clone();
    let fade_tg = Toggle::new("sa-fade-tg", t)
        .on(fade_edges)
        .on_change(move |on, _, cx| {
            this_fade.update(cx, |g, cx| {
                g.state::<ScrollAreaPageState>().fade_edges = on;
                cx.notify();
            });
        });

    let this_top = p.this.clone();
    let top_tg = Toggle::new("sa-top-tg", t)
        .on(to_top)
        .on_change(move |on, _, cx| {
            this_top.update(cx, |g, cx| {
                g.state::<ScrollAreaPageState>().to_top = on;
                cx.notify();
            });
        });

    let this_always = p.this.clone();
    let always_tg = Toggle::new("sa-always-tg", t)
        .on(always_show)
        .on_change(move |on, _, cx| {
            this_always.update(cx, |g, cx| {
                g.state::<ScrollAreaPageState>().always_show = on;
                cx.notify();
            });
        });

    let jump_handle = v_handle.clone();
    let jump_btn = Button::tonal("sa-jump-mid", t, p.tr("Bajar al medio", "Jump to middle"))
        .size(ButtonSize::Sm)
        .on_click(move |_, window, _| {
            let max_y = f32::from(jump_handle.max_offset().height);
            let target = if max_y > 0.0 { -(max_y * 0.5) } else { -240.0 };
            jump_handle.set_offset(point(px(0.0), px(target)));
            window.refresh();
        });

    let controls = p
        .row(20.0)
        .items_center()
        .child(p.cell("fade_edges", fade_tg))
        .child(p.cell("to_top", top_tg))
        .child(p.cell("always_show_scrollbar", always_tg))
        .child(jump_btn);

    let box_w = 520.0_f32.min(p.width - 48.0);
    let vertical_box = ScrollArea::new("sa-demo-vertical", t)
        .track_scroll(v_handle)
        .axis(ScrollAxis::Vertical)
        .fade_edges(fade_edges)
        .to_top(to_top)
        .always_show_scrollbar(always_show)
        .w(px(box_w))
        .h(px(280.0))
        .bg(c.bg)
        .rounded(px(14.0))
        .p(px(12.0))
        .flex()
        .flex_col()
        .gap(px(4.0))
        .children((1..=30).map(|i| {
            let status_color = match i % 3 {
                0 => c.success,
                1 => c.accent,
                _ => c.warning,
            };
            div()
                .h(px(36.0))
                .flex_none()
                .px(px(12.0))
                .rounded(px(10.0))
                .bg(c.surface_0)
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().size(px(8.0)).rounded_full().bg(status_color))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(c.text)
                                .whitespace_nowrap()
                                .child(format!(
                                    "{} #{i:02}",
                                    p.tr("Registro de actividad", "Activity log entry")
                                )),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(format!("{} ms", i * 12)),
                )
        }));

    let vertical_stage = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(controls)
        .child(vertical_box);

    let horizontal_box = ScrollArea::new("sa-demo-horizontal", t)
        .axis(ScrollAxis::Horizontal)
        .fade_edges(true)
        .always_show_scrollbar(true)
        .w(px(box_w))
        .h(px(84.0))
        .bg(c.bg)
        .rounded(px(14.0))
        .px(px(12.0))
        .py(px(16.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .children((1..=18).map(|i| {
            div()
                .flex_none()
                .px(px(14.0))
                .py(px(8.0))
                .rounded_full()
                .bg(if i == 1 {
                    t.selected_fill()
                } else {
                    c.surface_1
                })
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if i == 1 { t.on_selected() } else { c.text })
                .whitespace_nowrap()
                .child(format!("{} {i}", p.tr("Elemento", "Item")))
        }));

    let parity_note = Card::new(t)
        .tone(CardTone::Base, t)
        .p(px(16.0))
        .max_w(px(680.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.text)
                .child(p.tr("Nota de paridad web -> GPUI", "Web -> GPUI parity note")),
        )
        .child(
            div()
                .text_size(px(12.5))
                .line_height(px(19.0))
                .text_color(c.muted)
                .child(p.tr(
                    "En web los bordes se atenúan con CSS mask-image; en GPUI se pintan gradientes lineales (c.bg a transparente) solo en las direcciones con contenido restante. El arrastre del pulgar usa captura directa de puntero sin umbral de inicio y el botón to_top vuelve a y = 0 con Tween (ease::SIGNATURE) o al instante bajo reduced_motion.",
                    "On the web edges fade via CSS mask-image; in GPUI linear gradients (c.bg to transparent) are painted only along edges with remaining overflow. Thumb dragging uses direct pointer capture with zero drag threshold, and to_top glides back to y = 0 with a Tween (ease::SIGNATURE) or jumps immediately under reduced_motion.",
                )),
        );

    p.section_page(
        p.tr(
            "Contenedor desplazable con barra superpuesta arrastrable, fundidos de borde condicionales y botón flotante para volver arriba.",
            "Scrollable container with draggable overlay scrollbars, conditional edge fades, and a floating back-to-top button.",
        ),
        vec![
            p.example(
                p.tr("Vertical · 30 filas", "Vertical · 30 rows"),
                Some(p.tr(
                    "Arrastra el pulgar, haz clic en el carril o desplázate más de 120 px para revelar el botón to_top (Enter::Pop, press_squash y foco por teclado).",
                    "Drag the thumb, click the track, or scroll past 120 px to reveal the to_top button (Enter::Pop, press_squash, and keyboard focus).",
                )),
                vertical_stage,
                Some("scroll-area"),
            ),
            p.example(
                p.tr("Horizontal", "Horizontal"),
                Some(p.tr(
                    "ScrollAxis::Horizontal con fundidos laterales y pulgar que se ensancha en hover (6 px -> 10 px).",
                    "ScrollAxis::Horizontal with lateral edge fades and a thumb that widens on hover (6 px -> 10 px).",
                )),
                horizontal_box,
                None,
            ),
            p.example(
                p.tr("En una columna flex con un hermano grande", "In a flex column with a big sibling"),
                Some(p.tr(
                    "flex_1 + min_h_0 reparte el alto; la rueda funciona encima de los botones (Button, GhostButton y ListRow ya no se la tragan) y con .keyboard(true) haz clic en un hueco y usa AvPág/RePág/Inicio/Fin/flechas.",
                    "flex_1 + min_h_0 shares the height; the wheel works over buttons (Button, GhostButton and ListRow no longer swallow it) and with .keyboard(true) click an empty spot and use PageUp/PageDown/Home/End/arrows.",
                )),
                column_demo(p),
                None,
            ),
            p.example(
                p.tr("VirtualList con barra", "VirtualList with a scrollbar"),
                Some(p.tr(
                    "2000 filas virtualizadas con la misma barra superpuesta (arrastre, clic en el carril, hover). .scrollbar(false) la quita; Scrollbar::new(...) la da a cualquier caja con un ScrollHandle.",
                    "2000 virtualized rows with the same overlay bar (drag, track click, hover). .scrollbar(false) removes it; Scrollbar::new(...) gives it to any box with a ScrollHandle.",
                )),
                virtual_demo(p),
                None,
            ),
            parity_note.into_any_element(),
        ],
    )
}
