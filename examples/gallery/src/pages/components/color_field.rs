//! color_field page.

use gpui::{AnyElement, Context, FontWeight, Rgba, Window, div, prelude::*, px};
use mk_theme::rgb;
use mk_ui::color_math::{ColorFormat, contrasting_text_on, format_color};
use mk_ui::{ColorField, SegmentedControl, SwatchSide, Toggle};

use crate::app::Gallery;
use crate::pages::P;

struct ColorFieldDemo {
    color: Rgba,
    format_ix: usize,
    alpha: bool,
}

impl Default for ColorFieldDemo {
    fn default() -> Self {
        Self {
            color: Rgba {
                r: 0.0,
                g: 0.667,
                b: 1.0,
                a: 0.85,
            },
            format_ix: 0,
            alpha: true,
        }
    }
}

impl ColorFieldDemo {
    fn format(&self) -> ColorFormat {
        match self.format_ix {
            1 => ColorFormat::Rgb,
            2 => ColorFormat::Hsl,
            _ => ColorFormat::Hex,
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
    let (color, format_ix, format, alpha) = {
        let st = g.state::<ColorFieldDemo>();
        (st.color, st.format_ix, st.format(), st.alpha)
    };
    let shown_color = if alpha {
        color
    } else {
        Rgba { a: 1.0, ..color }
    };
    let ink = contrasting_text_on(shown_color, c.surface_1);
    let formatted = format_color(shown_color, format, alpha);

    let this_field = p.this.clone();
    let this_fmt = p.this.clone();
    let this_alpha = p.this.clone();

    let live =
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(16.0))
                    .child(
                        ColorField::new("cf-live", t)
                            .color(color)
                            .format(format)
                            .alpha(alpha)
                            .width(240.0)
                            .on_change(move |next, _, cx| {
                                this_field.update(cx, |g, cx| {
                                    g.state::<ColorFieldDemo>().color = next;
                                    cx.notify();
                                });
                            }),
                    )
                    .child(
                        div()
                            .h(px(36.0))
                            .px(px(14.0))
                            .rounded(px(10.0))
                            .bg(shown_color)
                            .border_1()
                            .border_color(c.outline_soft)
                            .flex()
                            .items_center()
                            .font_family(t.typography.mono_family)
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(ink)
                            .whitespace_nowrap()
                            .child(formatted),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(20.0))
                    .child(
                        SegmentedControl::new("cf-fmt", t, ["Hex", "RGB", "HSL"])
                            .compact(true)
                            .selected(format_ix)
                            .on_change(move |ix, _, cx| {
                                this_fmt.update(cx, |g, cx| {
                                    g.state::<ColorFieldDemo>().format_ix = ix;
                                    cx.notify();
                                });
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(Toggle::new("cf-alpha", t).on(alpha).on_change(
                                move |on, _, cx| {
                                    this_alpha.update(cx, |g, cx| {
                                        g.state::<ColorFieldDemo>().alpha = on;
                                        cx.notify();
                                    });
                                },
                            ))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(c.muted)
                                    .whitespace_nowrap()
                                    .child(p.tr("Conservar alfa", "Keep alpha")),
                            ),
                    ),
            );

    let states = p
        .row(24.0)
        .child(
            p.cell(
                p.tr("Muestra a la derecha", "Right swatch"),
                ColorField::new("cf-right", t)
                    .color(rgb(0xFF8800))
                    .swatch_side(SwatchSide::Right)
                    .width(200.0),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                ColorField::new("cf-focus", t)
                    .color(rgb(0x00AAFF))
                    .width(200.0),
            ),
        )
        .child(
            p.cell(
                p.tr("Solo lectura", "Read only"),
                ColorField::new("cf-ro", t)
                    .color(rgb(0xBC8CE8))
                    .read_only(true)
                    .width(200.0),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                ColorField::new("cf-off", t)
                    .color(rgb(0x7FCB8F))
                    .disabled(true)
                    .width(200.0),
            ),
        );

    p.section_page(
        p.tr(
            "Campo de texto para colores con muestra de 24 px. Acepta hex (#rgb, #rgba, #rrggbb, #rrggbbaa), rgb()/rgba() y hsl()/hsla() mientras transiciona la muestra en 250 ms.",
            "Color text input with a 24 px swatch. Accepts hex (#rgb, #rgba, #rrggbb, #rrggbbaa), rgb()/rgba() and hsl()/hsla() while transitioning the swatch in 250 ms.",
        ),
        vec![
            p.example(
                p.tr("En vivo", "Live"),
                Some(p.tr(
                    "Escribe «rgb(255 136 0)» o «hsl(140 60% 50%)» y pulsa Enter: se reformatea y la muestra hace pop. Un texto inválido sacude el campo y revierte; Esc revierte sin sacudir.",
                    "Type \"rgb(255 136 0)\" or \"hsl(140 60% 50%)\" and press Enter: it reformats and pops the swatch. Invalid text shakes and reverts; Esc reverts without shaking.",
                )),
                live,
                Some("color-field"),
            ),
            p.example(
                p.tr("Variantes y estados", "Variants & states"),
                None,
                states,
                None,
            ),
        ],
    )
}
