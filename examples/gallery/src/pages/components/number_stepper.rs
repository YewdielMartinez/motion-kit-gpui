//! number_stepper page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{ButtonSize, NumberStepper};

use crate::app::Gallery;
use crate::pages::P;

pub struct NumberStepperPageState {
    qty: i64,
    step_qty: i64,
}

impl Default for NumberStepperPageState {
    fn default() -> Self {
        Self {
            qty: 3,
            step_qty: 20,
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
    let (qty, step_qty) = {
        let st = g.state::<NumberStepperPageState>();
        (st.qty, st.step_qty)
    };

    let this_qty = p.this.clone();
    let live_qty = NumberStepper::new("ns-live", t, qty)
        .range(0, 99)
        .step(1)
        .on_change(move |next, _, cx| {
            this_qty.update(cx, |g, cx| {
                g.state::<NumberStepperPageState>().qty = next;
                cx.notify();
            });
        });

    let this_step = p.this.clone();
    let live_step = NumberStepper::new("ns-step", t, step_qty)
        .range(0, 100)
        .step(5)
        .on_change(move |next, _, cx| {
            this_step.update(cx, |g, cx| {
                g.state::<NumberStepperPageState>().step_qty = next;
                cx.notify();
            });
        });

    let interactive = p
        .row(24.0)
        .items_center()
        .child(p.cell(
            p.tr("Cantidad (0..=99, paso 1)", "Quantity (0..=99, step 1)"),
            live_qty,
        ))
        .child(p.cell(p.tr("Paso 5 (0..=100)", "Step 5 (0..=100)"), live_step))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(c.muted)
                .whitespace_nowrap()
                .child(p.tr(
                    "Teclado: ↑/→ (+), ↓/← (−), Home (mín), End (máx)",
                    "Keyboard: ↑/→ (+), ↓/← (−), Home (min), End (max)",
                )),
        );

    let sizes = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_end()
        .gap(px(24.0))
        .child(p.cell(
            "Sm · 28 px",
            NumberStepper::new("ns-sm", t, 4).size(ButtonSize::Sm),
        ))
        .child(p.cell(
            "Md · 32 px",
            NumberStepper::new("ns-md", t, 12).size(ButtonSize::Md),
        ))
        .child(p.cell(
            "Lg · 40 px",
            NumberStepper::new("ns-lg", t, 24).size(ButtonSize::Lg),
        ));

    let states = p
        .row(24.0)
        .child(p.cell(
            p.tr("En el mínimo (0)", "At minimum (0)"),
            NumberStepper::new("ns-min", t, 0).range(0, 10),
        ))
        .child(p.cell(
            p.tr("En el máximo (10)", "At maximum (10)"),
            NumberStepper::new("ns-max", t, 10).range(0, 10),
        ))
        .child(p.cell(
            p.tr("Foco de teclado", "Keyboard focus"),
            NumberStepper::new("ns-focus", t, 8).range(0, 99),
        ))
        .child(p.cell(
            p.tr("Deshabilitado", "Disabled"),
            NumberStepper::new("ns-off", t, 5).disabled(true),
        ));

    let parity = p.caption(p.tr(
        "Paridad web: sustituye el <input> y la máscara CSS de rotación por una cápsula surface_2 con borde 1 px outline_soft, botones circulares − / + con press_squash y capas de estado Material, dígitos con RollingText vertical y ancho tabular mínimo para evitar saltos horizontales (0 frames en reposo y cambio instantáneo bajo movimiento reducido).",
        "Web parity: adapts the web <input> and CSS bite rotation into a surface_2 capsule with 1 px outline_soft border, circular − / + buttons with press_squash and Material state layers, vertically rolling RollingText digits with tabular minimum width to prevent horizontal jumps (0 frames at rest and instant updates under reduced motion).",
    ));

    p.section_page(
        p.tr(
            "Selector numérico acotado en cápsula con botones laterales − / +, dígitos con RollingText y navegación completa por teclado.",
            "Bounded capsule numeric stepper with − / + side buttons, RollingText digits, and full keyboard navigation.",
        ),
        vec![
            p.example(
                p.tr("Demo interactiva", "Interactive demo"),
                Some(p.tr(
                    "Observa el rodado vertical de dígitos al cruzar de 9 a 10 sin saltos horizontales.",
                    "Watch digits roll vertically across 9 → 10 without horizontal layout shift.",
                )),
                interactive,
                Some("number-stepper"),
            ),
            p.example(p.tr("Tamaños", "Sizes"), None, sizes, None),
            p.example(
                p.tr("Estados y límites", "States and bounds"),
                Some(p.tr(
                    "Los botones − / + se atenúan individualmente (0.38) al alcanzar min o max; el foco rodea toda la cápsula.",
                    "− / + buttons dim individually (0.38) at min or max; the keyboard ring frames the whole capsule.",
                )),
                states,
                None,
            ),
            p.example(p.tr("Nota de paridad", "Parity note"), None, parity, None),
        ],
    )
}
