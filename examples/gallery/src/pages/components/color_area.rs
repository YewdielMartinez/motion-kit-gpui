//! color_area page.

use gpui::{AnyElement, Context, FontWeight, Window, div, prelude::*, px};
use mk_theme::rgb;
use mk_ui::color_math::{ColorFormat, Hsva, contrasting_text, format_color, hsva_to_rgba};
use mk_ui::{ColorArea, ColorChannel, ColorSlider};

use crate::app::Gallery;
use crate::pages::P;

struct ColorAreaDemo {
    hsva: Hsva,
}

impl Default for ColorAreaDemo {
    fn default() -> Self {
        Self {
            hsva: Hsva::new(28.0, 0.85, 0.95, 1.0),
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
    let hsva = g.state::<ColorAreaDemo>().hsva;
    let rgba = hsva_to_rgba(hsva);
    let hex = format_color(rgba, ColorFormat::Hex, false);
    let hsl_text = format_color(rgba, ColorFormat::Hsl, false);
    let ink = contrasting_text(rgba);
    let area_w = 260.0_f32.min(p.width - 64.0).max(160.0);

    let this_area = p.this.clone();
    let this_hue = p.this.clone();

    let live = div()
        .pt(px(40.0))
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(24.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    ColorArea::new("ca-live", t)
                        .hsva(hsva)
                        .width(area_w)
                        .height(176.0)
                        .on_change_hsva(move |next, _, cx| {
                            this_area.update(cx, |g, cx| {
                                g.state::<ColorAreaDemo>().hsva = next;
                                cx.notify();
                            });
                        }),
                )
                .child(
                    ColorSlider::new("ca-hue", t)
                        .channel(ColorChannel::Hue)
                        .hsva(hsva)
                        .width(area_w)
                        .show_value(true)
                        .on_change_hsva(move |next, _, cx| {
                            this_hue.update(cx, |g, cx| {
                                g.state::<ColorAreaDemo>().hsva = next;
                                cx.notify();
                            });
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .w(px(148.0))
                        .h(px(72.0))
                        .p(px(12.0))
                        .rounded(px(12.0))
                        .bg(rgba)
                        .border_1()
                        .border_color(c.outline_soft)
                        .flex()
                        .flex_col()
                        .justify_between()
                        .child(
                            div()
                                .font_family(t.typography.mono_family)
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ink)
                                .whitespace_nowrap()
                                .child(hex),
                        )
                        .child(
                            div()
                                .font_family(t.typography.mono_family)
                                .text_size(px(11.0))
                                .text_color(ink)
                                .whitespace_nowrap()
                                .child(hsl_text),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(format!(
                            "S {:.0} % · V {:.0} %",
                            hsva.s * 100.0,
                            hsva.v * 100.0
                        )),
                ),
        );

    let states = p
        .row(32.0)
        .pt(px(28.0))
        .child(
            p.cell(
                p.tr("Reposo", "Rest"),
                ColorArea::new("ca-rest", t)
                    .color(rgb(0xFF8800))
                    .width(180.0)
                    .height(128.0)
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                ColorArea::new("ca-focus", t)
                    .color(rgb(0x00AAFF))
                    .width(180.0)
                    .height(128.0)
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                ColorArea::new("ca-disabled", t)
                    .color(rgb(0x7FCB8F))
                    .width(180.0)
                    .height(128.0)
                    .disabled(true)
                    .on_change(|_, _, _| {}),
            ),
        );

    p.section_page(
        p.tr(
            "Superficie 2D de saturación (X) × brillo (Y) en el tono activo. Al pulsar salta con SWATCH en 350 ms; al arrastrar sigue al puntero con 0 lag y la lupa pasa debajo del pulgar cerca del borde superior.",
            "2D saturation (X) × brightness (Y) area at the active hue. Pressing glides with SWATCH in 350 ms; dragging tracks the pointer with zero lag and the loupe flips below the thumb near the top edge.",
        ),
        vec![
            p.example(
                p.tr("Área + tono", "Area + hue"),
                Some(p.tr(
                    "Teclado: ←/→ saturación, ↑/↓ brillo (Mayús × 10), RePág/AvPág brillo ±10 %, Inicio/Fin saturación extrema.",
                    "Keyboard: ←/→ saturation, ↑/↓ brightness (Shift × 10), PageUp/PageDown brightness ±10 %, Home/End saturation bounds.",
                )),
                live,
                Some("color-area"),
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}
