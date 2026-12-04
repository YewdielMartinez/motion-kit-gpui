//! progress page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::progress::{Progress, ProgressKind, ProgressTone};
use mk_ui::{Button, ButtonSize, DitherMeter};

use crate::app::Gallery;
use crate::pages::P;

pub struct ProgressPageState {
    value: f32,
}

impl Default for ProgressPageState {
    fn default() -> Self {
        Self { value: 0.45 }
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
    let value = g.state::<ProgressPageState>().value;

    let this_dec = p.this.clone();
    let this_inc = p.this.clone();
    let this_reset = p.this.clone();

    let interactive = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            p.row(10.0)
                .items_center()
                .child(
                    Button::tonal("prog-dec", t, "-15%")
                        .size(ButtonSize::Sm)
                        .disabled(value <= 0.001)
                        .on_click(move |_, _, cx| {
                            this_dec.update(cx, |g, cx| {
                                let st = g.state::<ProgressPageState>();
                                st.value = (st.value - 0.15).clamp(0.0, 1.0);
                                cx.notify();
                            });
                        }),
                )
                .child(
                    Button::tonal("prog-inc", t, "+15%")
                        .size(ButtonSize::Sm)
                        .disabled(value >= 0.999)
                        .on_click(move |_, _, cx| {
                            this_inc.update(cx, |g, cx| {
                                let st = g.state::<ProgressPageState>();
                                st.value = (st.value + 0.15).clamp(0.0, 1.0);
                                cx.notify();
                            });
                        }),
                )
                .child(
                    Button::ghost("prog-reset", t, p.tr("Reiniciar", "Reset"))
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            this_reset.update(cx, |g, cx| {
                                g.state::<ProgressPageState>().value = 0.45;
                                cx.notify();
                            });
                        }),
                ),
        )
        .child(
            p.row(20.0)
                .items_center()
                .child(
                    div()
                        .w(px(320.0))
                        .max_w_full()
                        .child(Progress::bar(t, value).show_value(true)),
                )
                .child(
                    Progress::ring(t, value)
                        .size(px(44.0))
                        .stroke_width(px(4.0))
                        .show_value(true),
                ),
        );

    let tones = div()
        .w_full()
        .max_w(px(420.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .children(
            [
                ("Accent", ProgressTone::Accent, 0.55_f32),
                ("Success", ProgressTone::Success, 1.0),
                ("Warning", ProgressTone::Warning, 0.72),
                ("Error", ProgressTone::Error, 0.28),
            ]
            .into_iter()
            .map(|(label, tone, ratio)| {
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(14.0))
                    .child(
                        div()
                            .w(px(72.0))
                            .flex_none()
                            .whitespace_nowrap()
                            .child(p.caption(label)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Progress::bar(t, ratio).tone(tone).show_value(true)),
                    )
            }),
        );

    let rings = p
        .row(24.0)
        .child(
            p.cell(
                "0%",
                Progress::ring(t, 0.0)
                    .size(px(44.0))
                    .stroke_width(px(4.0))
                    .show_value(true),
            ),
        )
        .child(
            p.cell(
                "35%",
                Progress::ring(t, 0.35)
                    .size(px(44.0))
                    .stroke_width(px(4.0))
                    .show_value(true),
            ),
        )
        .child(
            p.cell(
                "75%",
                Progress::ring(t, 0.75)
                    .size(px(44.0))
                    .stroke_width(px(4.0))
                    .show_value(true),
            ),
        )
        .child(
            p.cell(
                "100%",
                Progress::ring(t, 1.0)
                    .size(px(44.0))
                    .stroke_width(px(4.0))
                    .tone(ProgressTone::Success)
                    .show_value(true),
            ),
        );

    let indeterminate = p
        .row(24.0)
        .items_center()
        .child(
            p.cell(
                p.tr(
                    "Barra (1,4 s) / anillo (1,1 s)",
                    "Bar (1.4 s) / ring (1.1 s)",
                ),
                div()
                    .w(px(220.0))
                    .max_w_full()
                    .child(Progress::indeterminate(t)),
            ),
        )
        .child(p.cell(
            p.tr("Anillo (72 px)", "Ring (72 px)"),
            Progress::indeterminate(t).kind(ProgressKind::Ring),
        ))
        .child(
            p.cell(
                p.tr("Anillo (44 px · Warning)", "Ring (44 px · Warning)"),
                Progress::indeterminate(t)
                    .kind(ProgressKind::Ring)
                    .size(px(44.0))
                    .stroke_width(px(4.0))
                    .tone(ProgressTone::Warning),
            ),
        );

    let parity = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            p.row(24.0)
                .items_center()
                .child(p.cell(
                    "Progress (vectorial)",
                    div()
                        .w(px(180.0))
                        .child(Progress::bar(t, 0.55).show_value(true)),
                ))
                .child(p.cell(
                    "DitherMeter (pixel art)",
                    DitherMeter::new(t).value(Some(0.55)),
                )),
        )
        .child(
            div()
                .p(px(12.0))
                .rounded(px(10.0))
                .bg(c.surface_2)
                .text_size(px(12.5))
                .line_height(px(19.0))
                .text_color(c.muted)
                .child(p.tr(
                    "Paridad frente a DitherMeter: Progress dibuja trazos vectoriales continuos (barra o anillo con PathBuilder y porcentaje opcional) para descargas, compilaciones y procesos indeterminados; DitherMeter reserva el estilo pixel art segmentado con dither para cuotas y uso de contexto sin número.",
                    "Parity vs DitherMeter: Progress renders continuous vector tracks (linear bar or PathBuilder ring with optional percentage) for downloads, builds, and indeterminate jobs; DitherMeter keeps the segmented pixel-art dither style for quotas and context usage without numbers.",
                )),
        );

    p.section_page(
        p.tr(
            "Indicadores vectoriales continuos de progreso determinado (0..=1) e indeterminado en barra o anillo. Cero frames en reposo cuando el valor es determinado o con movimiento reducido.",
            "Continuous vector progress indicators for determinate (0..=1) and indeterminate bar or ring states. Zero frames at rest when determinate or under reduced motion.",
        ),
        vec![
            p.example(
                p.tr("Barra y anillo interactivos", "Interactive bar & ring"),
                Some(p.tr(
                    "Ajusta el progreso en pasos de 15 %. El anillo centra el porcentaje cuando show_value(true) está activo.",
                    "Step progress by 15 %. The ring centers the percentage when show_value(true) is enabled.",
                )),
                interactive,
                Some("progress"),
            ),
            p.example(
                p.tr("Tonos semánticos", "Semantic tones"),
                Some(p.tr(
                    "Mapeo directo a accent, success, warning y error del tema.",
                    "Mapped directly to the theme's accent, success, warning, and error colors.",
                )),
                tones,
                None,
            ),
            p.example(
                p.tr("Anillos determinados", "Determinate rings"),
                Some(p.tr(
                    "Pista en surface_3 y arco suave desde las 12 en punto.",
                    "Track in surface_3 with a smooth capped arc starting at 12 o'clock.",
                )),
                rings,
                None,
            ),
            p.example(
                p.tr("Indeterminados", "Indeterminate"),
                Some(p.tr(
                    "La barra barre un 38 % en 1,4 s y el anillo gira un cuarto de arco en 1,1 s lineal mientras están pintados; bajo movimiento reducido queda fijo sin pedir frames.",
                    "The bar sweeps a 38 % segment in 1.4 s and the ring spins a quarter arc in 1.1 s linear while painted; under reduced motion it shows a still indicator with zero frame requests.",
                )),
                indeterminate,
                None,
            ),
            p.example(
                p.tr("Paridad · Progress vs DitherMeter", "Parity · Progress vs DitherMeter"),
                None,
                parity,
                None,
            ),
        ],
    )
}
