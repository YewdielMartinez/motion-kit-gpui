//! bar-slider page: a level control drawn as a waveform with a cursor, mirroring the web
//! `equalizer-slider` demo (presets and a mute / restore button).

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_theme::Theme;

use crate::app::Gallery;
use crate::pages::P;
use mk_ui::{BarSlider, IconSet, Pill, icon_in};

/// The web demo paints on a darker showcase panel (`--mk-surface-1`,
/// `apps/playground/src/demos/_shared/new-demos.css:1`); the slider's track is `--mk-surface-2`,
/// so the same shade as the gallery card would hide it.
fn showcase(t: &Theme, inner: impl IntoElement) -> impl IntoElement {
    div()
        .w_full()
        .rounded(px(32.0))
        .border_1()
        .border_color(t.colors.outline_soft)
        .bg(t.colors.surface_0)
        .p(px(24.0))
        .child(inner)
}

struct Demo {
    level: f32,
    previous: f32,
}

impl Default for Demo {
    fn default() -> Self {
        Self {
            level: 60.0,
            previous: 60.0,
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
    let d = g.state::<Demo>();
    let level = d.level;

    let this = p.this.clone();
    let on_input = move |v: f32, _w: &mut Window, cx: &mut gpui::App| {
        this.update(cx, |g, cx| {
            let d = g.state::<Demo>();
            if v != 0.0 {
                d.previous = v;
            }
            d.level = v;
            cx.notify();
        });
    };

    let preset = |this: gpui::Entity<Gallery>, value: f32| {
        move |_: &gpui::ClickEvent, _w: &mut Window, cx: &mut gpui::App| {
            this.update(cx, |g, cx| {
                let d = g.state::<Demo>();
                d.previous = value;
                d.level = value;
                cx.notify();
            });
        }
    };
    let this = p.this.clone();
    let mute = move |_: &gpui::ClickEvent, _w: &mut Window, cx: &mut gpui::App| {
        this.update(cx, |g, cx| {
            let d = g.state::<Demo>();
            if d.level > 0.0 {
                d.previous = d.level;
                d.level = 0.0;
            } else {
                d.level = d.previous.max(60.0);
            }
            cx.notify();
        });
    };

    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(14.0))
        .child(
            div()
                .size(px(44.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(t.colors.surface_2)
                .child(icon_in(
                    IconSet::Stroke,
                    mk_ui::Icon::Volume,
                    22.0,
                    t.colors.text,
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(t.colors.muted)
                        .child(p.tr("ENCUENTRA TU NIVEL", "FIND YOUR LEVEL")),
                )
                .child(
                    div()
                        .text_size(px(17.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(p.tr("Todo en equilibrio.", "All in balance.")),
                ),
        );

    let presets = [
        (30.0f32, p.tr("Suave · 30", "Soft · 30")),
        (60.0f32, p.tr("Equilibrado · 60", "Balanced · 60")),
        (85.0f32, p.tr("Intenso · 85", "Intense · 85")),
    ];

    let demo = div()
        .w(px(480.0))
        .max_w_full()
        .flex()
        .flex_col()
        .gap(px(24.0))
        .child(header)
        .child(
            BarSlider::new("eq-main", t)
                .label(p.tr("Volumen principal", "Main volume"))
                .range(0.0, 100.0)
                .step(1.0)
                .value(level)
                .bars(44)
                .on_input(on_input),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(8.0))
                .children(presets.iter().map(|(value, label)| {
                    Pill::new(format!("eq-preset-{value:.0}"), t)
                        .label(*label)
                        .active((level - value).abs() < 0.5)
                        .on_click(preset(p.this.clone(), *value))
                })),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .pr(px(12.0))
                        .text_size(px(12.0))
                        .text_color(t.colors.muted)
                        .child(p.tr(
                            "Vista previa de nivel · sin reproducción",
                            "Level preview · no playback",
                        )),
                )
                .child(
                    Pill::new("eq-mute", t)
                        .label(if level == 0.0 {
                            p.tr("Restaurar nivel", "Restore level")
                        } else {
                            p.tr("Poner a cero", "Mute")
                        })
                        .active(level == 0.0)
                        .on_click(mute),
                ),
        );

    let live = div()
        .w_full()
        .flex()
        .flex_row()
        .justify_center()
        .child(demo);

    let states = p
        .row(28.0)
        .child(
            p.cell(
                p.tr("Con error", "With error"),
                BarSlider::new("eq-error", t)
                    .value(35.0)
                    .width(300.0)
                    .error(p.tr("Nivel fuera de rango", "Level out of range"))
                    .on_input(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                BarSlider::new("eq-focus", t)
                    .value(70.0)
                    .width(300.0)
                    .on_input(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                BarSlider::new("eq-disabled", t)
                    .value(45.0)
                    .width(300.0)
                    .disabled(true)
                    .on_input(|_, _, _| {}),
            ),
        );

    p.section_page(
        p.tr(
            "Control de nivel con barras de onda y un cursor que sigue al valor. Las barras que cambian de estado rebotan (scaleY .72→1, 0,35 s SWATCH); el número rueda con las teclas o la API y el cursor crece al pasar o mantener.",
            "A level control drawn as a waveform with a cursor that follows the value. Bars that flip state bounce (scaleY .72→1, 0.35 s SWATCH); the number rolls on keys or the API and the cursor grows on hover or hold.",
        ),
        vec![
            p.example(
                p.tr("En vivo", "Live"),
                Some(p.tr(
                    "Arrastra o usa las flechas; el arrastre sigue al puntero al instante y el teclado desliza en 0,5 s SWATCH. Los presets y «Poner a cero» ruedan la cifra.",
                    "Drag or use the arrows; dragging follows the pointer at once and the keyboard glides in 0.5 s SWATCH. The presets and “Mute” roll the number.",
                )),
                showcase(t, live),
                Some("bar-slider"),
            ),
            p.example(
                p.tr("Estados", "States"),
                None,
                showcase(t, states),
                None,
            ),
        ],
    )
}
