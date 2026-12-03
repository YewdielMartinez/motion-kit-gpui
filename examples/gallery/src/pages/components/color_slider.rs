//! color_slider page.

use gpui::{AnyElement, Context, FontWeight, Window, div, prelude::*, px};
use mk_theme::rgb;
use mk_ui::color_math::{ColorFormat, Hsva, contrasting_text_on, format_color, hsva_to_rgba};
use mk_ui::{ColorChannel, ColorSlider};

use crate::app::Gallery;
use crate::pages::P;

struct ColorSliderDemo {
    hsva: Hsva,
}

impl Default for ColorSliderDemo {
    fn default() -> Self {
        Self {
            hsva: Hsva::new(200.0, 1.0, 1.0, 0.85),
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
    let hsva = g.state::<ColorSliderDemo>().hsva;
    let rgba = hsva_to_rgba(hsva);
    let hex = format_color(rgba, ColorFormat::Hex, true);
    let ink = contrasting_text_on(rgba, c.surface_1);
    let slider_w = 240.0_f32.min(p.width - 140.0).max(140.0);

    let channel_row = |id: &'static str, label: &'static str, channel: ColorChannel| {
        let this = p.this.clone();
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .w(px(92.0))
                    .text_size(px(12.0))
                    .text_color(c.muted)
                    .whitespace_nowrap()
                    .child(label),
            )
            .child(
                ColorSlider::new(id, t)
                    .channel(channel)
                    .hsva(hsva)
                    .width(slider_w)
                    .show_value(true)
                    .on_change_hsva(move |next, _, cx| {
                        this.update(cx, |g, cx| {
                            g.state::<ColorSliderDemo>().hsva = next;
                            cx.notify();
                        });
                    }),
            )
    };

    let preview = div()
        .h(px(36.0))
        .px(px(14.0))
        .rounded(px(10.0))
        .bg(rgba)
        .border_1()
        .border_color(c.outline_soft)
        .flex()
        .items_center()
        .justify_center()
        .font_family(t.typography.mono_family)
        .text_size(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(ink)
        .whitespace_nowrap()
        .child(hex);

    let live = div()
        .pt(px(36.0))
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(preview),
        )
        .child(channel_row(
            "cs-hue",
            p.tr("Tono", "Hue"),
            ColorChannel::Hue,
        ))
        .child(channel_row(
            "cs-sat",
            p.tr("Saturación", "Saturation"),
            ColorChannel::Saturation,
        ))
        .child(channel_row(
            "cs-val",
            p.tr("Brillo", "Brightness"),
            ColorChannel::Value,
        ))
        .child(channel_row(
            "cs-alpha",
            p.tr("Opacidad", "Alpha"),
            ColorChannel::Alpha,
        ));

    let extra_channels = div()
        .pt(px(28.0))
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(channel_row(
            "cs-light",
            p.tr("Luminosidad", "Lightness"),
            ColorChannel::Lightness,
        ))
        .child(channel_row(
            "cs-red",
            p.tr("Rojo", "Red"),
            ColorChannel::Red,
        ))
        .child(channel_row(
            "cs-green",
            p.tr("Verde", "Green"),
            ColorChannel::Green,
        ))
        .child(channel_row(
            "cs-blue",
            p.tr("Azul", "Blue"),
            ColorChannel::Blue,
        ));

    let states = p
        .row(32.0)
        .pt(px(24.0))
        .child(
            p.cell(
                p.tr("Reposo", "Rest"),
                ColorSlider::new("cs-rest", t)
                    .channel(ColorChannel::Hue)
                    .color(rgb(0xFF8800))
                    .width(160.0)
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                ColorSlider::new("cs-focus", t)
                    .channel(ColorChannel::Hue)
                    .color(rgb(0x00AAFF))
                    .width(160.0)
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                ColorSlider::new("cs-disabled", t)
                    .channel(ColorChannel::Saturation)
                    .color(rgb(0x7FCB8F))
                    .width(160.0)
                    .disabled(true)
                    .on_change(|_, _, _| {}),
            ),
        );

    p.section_page(
        p.tr(
            "Deslizador de un canal de color (HSV, HSL, RGB y Alpha). El pulgar desliza en 350 ms con SWATCH al usar teclado o cambiar el color externamente y sigue al puntero con 0 lag; al agarrar crece y muestra una lupa flotante.",
            "Single-channel color slider (HSV, HSL, RGB and Alpha). The thumb glides in 350 ms with SWATCH on keyboard/external changes and tracks pointer drag with zero lag; grabbing grows the thumb and pops a magnifying loupe.",
        ),
        vec![
            p.example(
                p.tr("Canales HSVA", "HSVA channels"),
                Some(p.tr(
                    "Los cuatro canales comparten el mismo estado Hsva; usa ←/→ (±1 %), Mayús+←/→ (±10 %), Inicio o Fin.",
                    "All four channels share one Hsva state; use ←/→ (±1 %), Shift+←/→ (±10 %), Home or End.",
                )),
                live,
                Some("color-slider"),
            ),
            p.example(
                p.tr("Luminosidad y RGB", "Lightness & RGB"),
                None,
                extra_channels,
                None,
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}
