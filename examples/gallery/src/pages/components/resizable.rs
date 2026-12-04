//! resizable page.

use gpui::{AnyElement, Context, FontWeight, Window, div, prelude::*, px};
use mk_ui::resizable::{Resizable, ResizablePane, SplitDirection};
use mk_ui::{Button, ButtonSize, SegmentedControl, Toggle};

use crate::app::Gallery;
use crate::pages::P;

pub struct ResizablePageState {
    ratios_3: Vec<f32>,
    left_collapsed: bool,
    ratios_v: Vec<f32>,
    handle_size_ix: usize,
}

impl Default for ResizablePageState {
    fn default() -> Self {
        Self {
            ratios_3: vec![0.24, 0.50, 0.26],
            left_collapsed: false,
            ratios_v: vec![0.42, 0.58],
            handle_size_ix: 1,
        }
    }
}

const HANDLE_SIZES: [f32; 3] = [6.0, 8.0, 12.0];

fn pane_card(
    p: &P,
    title: &'static str,
    subtitle: &'static str,
    pct: f32,
    bg: mk_theme::Rgba,
) -> impl IntoElement {
    let c = p.t.colors;
    div()
        .size_full()
        .p(px(14.0))
        .bg(bg)
        .flex()
        .flex_col()
        .justify_between()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.text)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(c.muted)
                        .child(subtitle),
                ),
        )
        .child(
            div()
                .mr_auto()
                .px(px(8.0))
                .py(px(2.0))
                .rounded_full()
                .bg(c.surface_2)
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.text)
                .whitespace_nowrap()
                .child(format!("{:.0} %", pct * 100.0)),
        )
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let (ratios_3, left_collapsed, ratios_v, handle_size_ix) = {
        let st = g.state::<ResizablePageState>();
        (
            st.ratios_3.clone(),
            st.left_collapsed,
            st.ratios_v.clone(),
            st.handle_size_ix,
        )
    };
    let handle_px = HANDLE_SIZES[handle_size_ix.min(HANDLE_SIZES.len() - 1)];

    let this_r3 = p.this.clone();
    let this_c3 = p.this.clone();
    let three_panes = div()
        .w_full()
        .rounded(px(16.0))
        .border_1()
        .border_color(c.outline_soft)
        .bg(c.bg)
        .overflow_hidden()
        .child(
            Resizable::new("rs-three", t, ratios_3.clone())
                .direction(SplitDirection::Horizontal)
                .handle_size(px(handle_px))
                .h(px(220.0))
                .pane(
                    ResizablePane::new(pane_card(
                        p,
                        p.tr("Explorador", "Explorer"),
                        p.tr(
                            "Colapsable con Enter, Espacio o doble clic.",
                            "Collapsible with Enter, Space, or double click.",
                        ),
                        ratios_3.first().copied().unwrap_or(0.24),
                        c.surface_0,
                    ))
                    .min_ratio(0.15)
                    .max_ratio(0.45)
                    .collapsible(true)
                    .collapsed(left_collapsed),
                )
                .pane(
                    ResizablePane::new(pane_card(
                        p,
                        p.tr("Editor", "Editor"),
                        p.tr(
                            "Área central flexible entre ambos divisores.",
                            "Flexible center area between both handles.",
                        ),
                        ratios_3.get(1).copied().unwrap_or(0.50),
                        c.surface_1,
                    ))
                    .min_ratio(0.25)
                    .max_ratio(0.75),
                )
                .pane(
                    ResizablePane::new(pane_card(
                        p,
                        p.tr("Inspector", "Inspector"),
                        p.tr(
                            "Respeta min_ratio 0.15 y suma constante.",
                            "Respects min_ratio 0.15 and constant pair sum.",
                        ),
                        ratios_3.get(2).copied().unwrap_or(0.26),
                        c.surface_0,
                    ))
                    .min_ratio(0.15)
                    .max_ratio(0.50),
                )
                .on_resize(move |next, _, cx| {
                    this_r3.update(cx, |g, cx| {
                        g.state::<ResizablePageState>().ratios_3 = next;
                        cx.notify();
                    });
                })
                .on_collapse(move |_, shut, _, cx| {
                    this_c3.update(cx, |g, cx| {
                        g.state::<ResizablePageState>().left_collapsed = shut;
                        cx.notify();
                    });
                }),
        );

    let this_hs = p.this.clone();
    let handle_picker = SegmentedControl::new("rs-handle-size", t, ["6 px", "8 px", "12 px"])
        .compact(true)
        .selected(handle_size_ix)
        .on_change(move |ix, _, cx| {
            this_hs.update(cx, |g, cx| {
                g.state::<ResizablePageState>().handle_size_ix = ix;
                cx.notify();
            });
        });

    let this_col_toggle = p.this.clone();
    let collapse_toggle = Toggle::new("rs-col-toggle", t)
        .on(left_collapsed)
        .on_change(move |on, _, cx| {
            this_col_toggle.update(cx, |g, cx| {
                g.state::<ResizablePageState>().left_collapsed = on;
                cx.notify();
            });
        });

    let this_eq = p.this.clone();
    let eq_btn = Button::tonal("rs-preset-eq", t, "33 / 34 / 33")
        .size(ButtonSize::Sm)
        .on_click(move |_, _, cx| {
            this_eq.update(cx, |g, cx| {
                let st = g.state::<ResizablePageState>();
                st.left_collapsed = false;
                st.ratios_3 = vec![0.33, 0.34, 0.33];
                cx.notify();
            });
        });

    let this_wide = p.this.clone();
    let wide_btn = Button::tonal("rs-preset-wide", t, "18 / 62 / 20")
        .size(ButtonSize::Sm)
        .on_click(move |_, _, cx| {
            this_wide.update(cx, |g, cx| {
                let st = g.state::<ResizablePageState>();
                st.left_collapsed = false;
                st.ratios_3 = vec![0.18, 0.62, 0.20];
                cx.notify();
            });
        });

    let this_reset = p.this.clone();
    let reset_btn = Button::ghost("rs-reset", t, p.tr("Restablecer", "Reset"))
        .size(ButtonSize::Sm)
        .on_click(move |_, _, cx| {
            this_reset.update(cx, |g, cx| {
                let st = g.state::<ResizablePageState>();
                st.left_collapsed = false;
                st.ratios_3 = vec![0.24, 0.50, 0.26];
                cx.notify();
            });
        });

    let controls = p
        .row(20.0)
        .items_center()
        .child(p.cell(p.tr("Grosor del divisor", "Handle size"), handle_picker))
        .child(p.cell(
            p.tr("Explorador cerrado", "Explorer collapsed"),
            collapse_toggle,
        ))
        .child(p.cell(
            p.tr("Proporciones", "Presets"),
            p.row(8.0).child(eq_btn).child(wide_btn).child(reset_btn),
        ));

    let three_stage = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(controls)
        .child(three_panes);

    let this_rv = p.this.clone();
    let vertical_demo = div()
        .w_full()
        .max_w(px(560.0))
        .rounded(px(16.0))
        .border_1()
        .border_color(c.outline_soft)
        .bg(c.bg)
        .overflow_hidden()
        .child(
            Resizable::new("rs-vertical", t, ratios_v.clone())
                .direction(SplitDirection::Vertical)
                .handle_size(px(handle_px))
                .h(px(260.0))
                .pane(
                    ResizablePane::new(pane_card(
                        p,
                        p.tr("Vista previa", "Preview"),
                        p.tr(
                            "Arriba: Arriba/Abajo ajustan la altura con teclado.",
                            "Top pane: Up/Down arrow keys adjust height.",
                        ),
                        ratios_v.first().copied().unwrap_or(0.42),
                        c.surface_0,
                    ))
                    .min_ratio(0.20)
                    .max_ratio(0.80),
                )
                .pane(
                    ResizablePane::new(pane_card(
                        p,
                        p.tr("Registro de salida", "Output log"),
                        p.tr(
                            "Abajo: Home y End saltan a los límites min/max.",
                            "Bottom pane: Home and End jump to min/max bounds.",
                        ),
                        ratios_v.get(1).copied().unwrap_or(0.58),
                        c.surface_1,
                    ))
                    .min_ratio(0.20)
                    .max_ratio(0.80),
                )
                .on_resize(move |next, _, cx| {
                    this_rv.update(cx, |g, cx| {
                        g.state::<ResizablePageState>().ratios_v = next;
                        cx.notify();
                    });
                }),
        );

    let states = p
        .row(20.0)
        .child(
            p.cell(
                p.tr("Reposo", "Rest"),
                div()
                    .w(px(250.0))
                    .h(px(96.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(c.outline_soft)
                    .overflow_hidden()
                    .child(
                        Resizable::new("rs-state-rest", t, vec![0.45, 0.55])
                            .h_full()
                            .pane(ResizablePane::new(
                                div().p(px(10.0)).bg(c.surface_0).child("A"),
                            ))
                            .pane(ResizablePane::new(div().p(px(10.0)).bg(c.bg).child("B"))),
                    ),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                div()
                    .w(px(250.0))
                    .h(px(96.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(c.outline_soft)
                    .overflow_hidden()
                    .child(
                        Resizable::new("rs-state-focus", t, vec![0.45, 0.55])
                            .h_full()
                            .handle_id(0, "rs-handle-focus")
                            .pane(ResizablePane::new(
                                div().p(px(10.0)).bg(c.surface_0).child("A"),
                            ))
                            .pane(ResizablePane::new(div().p(px(10.0)).bg(c.bg).child("B"))),
                    ),
            ),
        );

    p.section_page(
        p.tr(
            "Contenedor multipanel con divisores arrastrables, navegación por teclado (flechas, Home, End, Enter/Espacio) y colapso animado sobre ease::SWATCH (300 ms). Cero frames en reposo y salto inmediato con movimiento reducido.",
            "Multi-pane container with draggable handles, full keyboard splitter navigation (arrows, Home, End, Enter/Space), and animated collapse on ease::SWATCH (300 ms). Zero frames at rest and instant under reduced motion.",
        ),
        vec![
            p.example(
                p.tr("Tres paneles + controles de tamaño", "Three panes + size controls"),
                Some(p.tr(
                    "Arrastra cualquier divisor o enfócalo con Tab. El panel Explorador es colapsable con Enter, Espacio o doble clic.",
                    "Drag any handle or focus it with Tab. The Explorer pane collapses with Enter, Space, or double click.",
                )),
                three_stage,
                Some("resizable"),
            ),
            p.example(
                p.tr("Vertical (dos paneles)", "Vertical (two panes)"),
                Some(p.tr(
                    "SplitDirection::Vertical apila los paneles y habilita Arriba/Abajo sobre el divisor.",
                    "SplitDirection::Vertical stacks panes and enables Up/Down arrows on the handle.",
                )),
                vertical_demo,
                None,
            ),
            p.example(
                p.tr("Estados del divisor", "Handle states"),
                Some(p.tr(
                    "Reposo en outline_soft y foco de teclado con anillo focus_ring() solo tras pulsar tecla.",
                    "Rest state in outline_soft and keyboard-only focus_ring() outline.",
                )),
                states,
                None,
            ),
        ],
    )
}
