//! steps page.

use std::time::Instant;

use gpui::{AnyElement, Context, FontWeight, Window, div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::steps::{StepDirection, StepIndicator, StepItem, StepLayout, StepState, Steps};
use mk_ui::{SegmentedControl, Toggle, motion};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
pub struct StepsPageState {
    current: usize,
    direction: StepDirection,
    changed_at: Option<Instant>,
    layout_ix: usize,
    busy: bool,
    finished_count: u32,
    dots_current: usize,
    dots_at: Option<Instant>,
}

const LAYOUTS: [StepLayout; 4] = [
    StepLayout::Horizontal,
    StepLayout::Vertical,
    StepLayout::Compact,
    StepLayout::Dots,
];

fn wizard_items(p: &P) -> Vec<StepItem> {
    vec![
        StepItem::new(p.tr("Cuenta", "Account"))
            .description(p.tr("Credenciales de acceso", "Sign-in credentials")),
        StepItem::new(p.tr("Espacio", "Workspace"))
            .description(p.tr("Nombre y región", "Name and region")),
        StepItem::new(p.tr("Confirmar", "Confirm"))
            .description(p.tr("Revisión final", "Final review")),
    ]
}

fn step_body(
    t: &Theme,
    heading: &'static str,
    detail: &'static str,
    meta: &'static str,
    completed_label: &'static str,
    current: usize,
    finished_count: u32,
) -> AnyElement {
    let c = t.colors;

    div()
        .w_full()
        .p(px(16.0))
        .rounded(px(12.0))
        .bg(c.surface_2)
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c.text)
                        .child(heading),
                )
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(6.0))
                        .bg(c.surface_3)
                        .text_size(px(11.0))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(if finished_count > 0 && current == 2 {
                            format!("{completed_label} · #{finished_count}")
                        } else {
                            meta.to_string()
                        }),
                ),
        )
        .child(
            div()
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(c.muted)
                .child(detail),
        )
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
    let (current, direction, changed_at, layout_ix, busy, finished_count, dots_current, dots_at) = {
        let st = g.state::<StepsPageState>();
        (
            st.current,
            st.direction,
            st.changed_at,
            st.layout_ix,
            st.busy,
            st.finished_count,
            st.dots_current,
            st.dots_at,
        )
    };
    let active_layout = LAYOUTS[layout_ix.min(LAYOUTS.len() - 1)];
    let items = wizard_items(p);

    let this_layout = p.this.clone();
    let layout_picker = SegmentedControl::new(
        "steps-layout-seg",
        t,
        ["Horizontal", "Vertical", "Compact", "Dots"],
    )
    .compact(true)
    .selected(layout_ix)
    .on_change(move |ix, _, cx| {
        this_layout.update(cx, |g, cx| {
            g.state::<StepsPageState>().layout_ix = ix;
            cx.notify();
        });
    });

    let this_busy = p.this.clone();
    let busy_toggle = Toggle::new("steps-busy-tg", t)
        .on(busy)
        .on_change(move |on, _, cx| {
            this_busy.update(cx, |g, cx| {
                g.state::<StepsPageState>().busy = on;
                cx.notify();
            });
        });

    let bodies: Vec<(&'static str, &'static str, &'static str)> = vec![
        (
            p.tr("Configura tu cuenta", "Configure your account"),
            p.tr(
                "Define el correo principal y el método de autenticación antes de crear el espacio.",
                "Choose the primary email and authentication method before creating the workspace.",
            ),
            p.tr("Paso 1 · Perfil base", "Step 1 · Base profile"),
        ),
        (
            p.tr("Ajustes del espacio de trabajo", "Workspace settings"),
            p.tr(
                "Selecciona la región cercana y la cuota de almacenamiento inicial.",
                "Pick the nearest region and initial storage quota.",
            ),
            p.tr("Paso 2 · us-east · 20 GB", "Step 2 · us-east · 20 GB"),
        ),
        (
            p.tr("Todo listo para finalizar", "Ready to finish"),
            p.tr(
                "Revisa el resumen y pulsa Finalizar para confirmar el asistente.",
                "Review the summary and press Finish to complete the wizard.",
            ),
            p.tr("Paso 3 · Verificado", "Step 3 · Verified"),
        ),
    ];
    let body_theme = *t;
    let completed_label = p.tr("Completado", "Completed");
    let body_for = move |ix: usize| {
        let (heading, detail, meta) = bodies[ix.min(bodies.len() - 1)];
        vec![step_body(
            &body_theme,
            heading,
            detail,
            meta,
            completed_label,
            ix,
            finished_count,
        )]
    };

    let this_sel = p.this.clone();
    let this_prev = p.this.clone();
    let this_next = p.this.clone();
    let wizard = div()
        .w_full()
        .max_w(px(620.0))
        .p(px(16.0))
        .rounded(px(14.0))
        .bg(c.bg)
        .child(
            Steps::new("steps-live", t, items.clone(), current)
                .layout(active_layout)
                .direction(direction)
                .changed_at(changed_at)
                .busy(busy)
                .clickable_steps(true)
                .prev_label(p.tr("Anterior", "Previous"))
                .next_label(p.tr("Siguiente", "Next"))
                .finish_label(p.tr("Finalizar", "Finish"))
                .content_for(body_for)
                .on_select(move |ix, _, cx| {
                    this_sel.update(cx, |g, cx| {
                        let st = g.state::<StepsPageState>();
                        st.direction = if ix >= st.current {
                            StepDirection::Forward
                        } else {
                            StepDirection::Backward
                        };
                        st.current = ix;
                        st.changed_at = Some(motion::now());
                        cx.notify();
                    });
                })
                .on_prev(move |_, cx| {
                    this_prev.update(cx, |g, cx| {
                        let st = g.state::<StepsPageState>();
                        if st.current > 0 {
                            st.current -= 1;
                            st.direction = StepDirection::Backward;
                            st.changed_at = Some(motion::now());
                            cx.notify();
                        }
                    });
                })
                .on_next(move |_, cx| {
                    this_next.update(cx, |g, cx| {
                        let st = g.state::<StepsPageState>();
                        if st.current < 2 {
                            st.current += 1;
                            st.direction = StepDirection::Forward;
                            st.changed_at = Some(motion::now());
                        } else {
                            st.finished_count = st.finished_count.saturating_add(1);
                        }
                        cx.notify();
                    });
                }),
        );

    let interactive = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            p.row(20.0)
                .items_center()
                .child(p.cell(p.tr("Diseño", "Layout"), layout_picker))
                .child(p.cell(p.tr("Modo ocupado", "Busy mode"), busy_toggle)),
        )
        .child(wizard);

    let this_dots = p.this.clone();
    let layouts_grid = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(
            div()
                .w_full()
                .p(px(16.0))
                .rounded(px(12.0))
                .bg(c.bg)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(p.caption("Horizontal"))
                .child(
                    StepIndicator::new("steps-ex-horiz", t, items.clone(), 1)
                        .layout(StepLayout::Horizontal),
                ),
        )
        .child(
            div()
                .w_full()
                .p(px(16.0))
                .rounded(px(12.0))
                .bg(c.bg)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    p.caption(p.tr("Vertical (con estado Error)", "Vertical (with Error state)")),
                )
                .child(
                    StepIndicator::new(
                        "steps-ex-vert",
                        t,
                        vec![
                            StepItem::new(p.tr("Cuenta", "Account"))
                                .description(p.tr("Correo verificado", "Email verified"))
                                .state(Some(StepState::Completed)),
                            StepItem::new(p.tr("Facturación", "Billing"))
                                .description(p.tr("Tarjeta expirada", "Expired card"))
                                .state(Some(StepState::Error)),
                            StepItem::new(p.tr("Confirmar", "Confirm"))
                                .description(p.tr("Pendiente de revisión", "Pending review"))
                                .state(Some(StepState::Pending)),
                        ],
                        1,
                    )
                    .layout(StepLayout::Vertical),
                ),
        )
        .child(
            p.row(20.0)
                .child(
                    div()
                        .w(px(280.0))
                        .p(px(16.0))
                        .rounded(px(12.0))
                        .bg(c.bg)
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(p.caption("Compact"))
                        .child(
                            StepIndicator::new("steps-ex-compact", t, items.clone(), 1)
                                .layout(StepLayout::Compact),
                        ),
                )
                .child(
                    div()
                        .p(px(16.0))
                        .rounded(px(12.0))
                        .bg(c.bg)
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(p.caption(p.tr("Dots (clicable)", "Dots (clickable)")))
                        .child(
                            StepIndicator::new("steps-ex-dots", t, items.clone(), dots_current)
                                .layout(StepLayout::Dots)
                                .changed_at(dots_at)
                                .clickable(true)
                                .on_select(move |ix, _, cx| {
                                    this_dots.update(cx, |g, cx| {
                                        let st = g.state::<StepsPageState>();
                                        st.dots_current = ix;
                                        st.dots_at = Some(motion::now());
                                        cx.notify();
                                    });
                                }),
                        ),
                ),
        );

    let states = p
        .row(20.0)
        .child(
            div()
                .w(px(340.0))
                .p(px(16.0))
                .rounded(px(12.0))
                .bg(c.bg)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(p.caption(p.tr(
                    "Foco de teclado (botón siguiente)",
                    "Keyboard focus (next button)",
                )))
                .child(
                    Steps::new("steps-ex-focus", t, items.clone(), 1)
                        .layout(StepLayout::Compact)
                        .next_id("steps-next-focus")
                        .prev_label(p.tr("Anterior", "Previous"))
                        .next_label(p.tr("Siguiente", "Next"))
                        .on_prev(|_, _| {})
                        .on_next(|_, _| {}),
                ),
        )
        .child(
            div()
                .w(px(340.0))
                .p(px(16.0))
                .rounded(px(12.0))
                .bg(c.bg)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(p.caption(p.tr("Ocupado (busy = true)", "Busy (busy = true)")))
                .child(
                    Steps::new("steps-ex-busy", t, items, 1)
                        .layout(StepLayout::Compact)
                        .busy(true)
                        .prev_label(p.tr("Anterior", "Previous"))
                        .next_label(p.tr("Siguiente", "Next")),
                ),
        );

    let parity = div()
        .p(px(14.0))
        .rounded(px(12.0))
        .bg(c.bg)
        .child(p.caption(p.tr(
            "Paridad web (stepper / steps): cuatro layouts (Horizontal, Vertical, Compact y Dots con cápsula activa de 28 px frente a 8 px), marcadores de 36 px con número de 13 px, check textual y superficies del stepper web, y el contenido del paso actual sale hacia abajo (flowOut: 500 ms, curva FLOW, 50 ms entre elementos) antes de que el nuevo caiga desde −20 px (flowIn: 500 ms). El stepper web no dibuja conectores. En modo busy bloquea avance/retroceso y muestra Spinner en el botón primario. Cero frames en reposo y salto instantáneo bajo movimiento reducido.",
            "Web parity (stepper / steps): four layouts (Horizontal, Vertical, Compact, and Dots with 28 px active capsule vs 8 px idle dots), 36 px markers with 13 px numbers, the web stepper's textual check and surfaces, and the current step's content sinking down (flowOut: 500 ms FLOW, 50 ms between items) before the next one drops in from −20 px (flowIn: 500 ms). The web stepper does not render connectors. Busy mode locks navigation and renders Spinner inside the primary action button. Zero frames at rest and instant state under reduced motion.",
        )));

    p.section_page(
        p.tr(
            "Indicadores de progreso por pasos (StepIndicator) y asistentes completos (Steps) con cuatro diseños y transición de contenido.",
            "Multi-step progress indicators (StepIndicator) and full wizards (Steps) with four layouts and animated content transitions.",
        ),
        vec![
            p.example(
                p.tr("Asistente interactivo", "Interactive wizard"),
                Some(p.tr(
                    "Navega entre los 3 pasos con Anterior/Siguiente o haciendo clic en los pasos; alterna el diseño o el modo busy.",
                    "Navigate across the 3 steps with Previous/Next or by clicking steps; switch layout or busy mode.",
                )),
                interactive,
                Some("steps"),
            ),
            p.example(
                p.tr("Los cuatro layouts", "All four layouts"),
                Some(p.tr(
                    "Horizontal, Vertical (con Error), Compact y Dots interactivo.",
                    "Horizontal, Vertical (with Error), Compact, and interactive Dots.",
                )),
                layouts_grid,
                Some("step-indicator"),
            ),
            p.example(
                p.tr("Estados", "States"),
                Some(p.tr(
                    "Anillo de foco forzado en el botón principal y estado busy con Spinner.",
                    "Forced keyboard focus ring on the primary button and busy state with Spinner.",
                )),
                states,
                None,
            ),
            p.example(p.tr("Nota de paridad", "Parity note"), None, parity, None),
        ],
    )
}
