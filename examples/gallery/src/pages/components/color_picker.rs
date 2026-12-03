//! color_picker page.

use gpui::{AnyElement, Context, FontWeight, Rgba, Window, div, prelude::*, px};
use mk_theme::rgb;
use mk_ui::color_math::{ColorFormat, contrasting_text_on, format_color};
use mk_ui::{ColorPicker, SegmentedControl, Toggle};

use crate::app::Gallery;
use crate::pages::P;

struct ColorPickerDemo {
    color: Rgba,
    format_ix: usize,
    alpha: bool,
    open: bool,
    inline_color: Rgba,
}

impl Default for ColorPickerDemo {
    fn default() -> Self {
        Self {
            color: Rgba {
                r: 0.0,
                g: 0.667,
                b: 1.0,
                a: 0.88,
            },
            format_ix: 0,
            alpha: true,
            open: false,
            inline_color: rgb(0x22C55E),
        }
    }
}

impl ColorPickerDemo {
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
    let (color, format_ix, format, alpha, open, inline_color) = {
        let st = g.state::<ColorPickerDemo>();
        (
            st.color,
            st.format_ix,
            st.format(),
            st.alpha,
            st.open,
            st.inline_color,
        )
    };
    let shown_color = if alpha {
        color
    } else {
        Rgba { a: 1.0, ..color }
    };
    let formatted = format_color(shown_color, format, alpha);
    let ink = contrasting_text_on(shown_color, c.surface_1);

    let this_pick = p.this.clone();
    let this_open = p.this.clone();
    let this_fmt = p.this.clone();
    let this_alpha = p.this.clone();
    let this_inline = p.this.clone();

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
                        ColorPicker::new("cpk-live", t)
                            .color(color)
                            .format(format)
                            .alpha(alpha)
                            .open(open)
                            .label(p.tr("Acento", "Accent"))
                            .on_open_change(move |next_open, _, cx| {
                                this_open.update(cx, |g, cx| {
                                    g.state::<ColorPickerDemo>().open = next_open;
                                    cx.notify();
                                });
                            })
                            .on_change(move |next, _, cx| {
                                this_pick.update(cx, |g, cx| {
                                    g.state::<ColorPickerDemo>().color = next;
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
                        SegmentedControl::new("cpk-fmt", t, ["Hex", "RGB", "HSL"])
                            .compact(true)
                            .selected(format_ix)
                            .on_change(move |ix, _, cx| {
                                this_fmt.update(cx, |g, cx| {
                                    g.state::<ColorPickerDemo>().format_ix = ix;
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
                            .child(Toggle::new("cpk-alpha", t).on(alpha).on_change(
                                move |on, _, cx| {
                                    this_alpha.update(cx, |g, cx| {
                                        g.state::<ColorPickerDemo>().alpha = on;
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

    let inline_ink = contrasting_text_on(inline_color, c.surface_1);
    let inline_demo = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(24.0))
        .child(
            ColorPicker::new("cpk-inline", t)
                .inline(true)
                .alpha(true)
                .color(inline_color)
                .label(p.tr("Color del evento", "Event color"))
                .on_change(move |next, _, cx| {
                    this_inline.update(cx, |g, cx| {
                        g.state::<ColorPickerDemo>().inline_color = next;
                        cx.notify();
                    });
                }),
        )
        .child(
            div()
                .w(px(184.0))
                .p(px(14.0))
                .rounded(px(12.0))
                .bg(inline_color)
                .border_1()
                .border_color(c.outline_soft)
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .font_family(t.typography.mono_family)
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(inline_ink)
                        .whitespace_nowrap()
                        .child(format_color(inline_color, ColorFormat::Hex, true)),
                )
                .child(
                    div()
                        .font_family(t.typography.mono_family)
                        .text_size(px(11.0))
                        .text_color(inline_ink)
                        .whitespace_nowrap()
                        .child(format_color(inline_color, ColorFormat::Rgb, true)),
                )
                .child(
                    div()
                        .font_family(t.typography.mono_family)
                        .text_size(px(11.0))
                        .text_color(inline_ink)
                        .whitespace_nowrap()
                        .child(format_color(inline_color, ColorFormat::Hsl, true)),
                ),
        );

    let states = p
        .row(24.0)
        .child(p.cell(
            p.tr("Reposo", "Rest"),
            ColorPicker::new("cpk-rest", t).color(rgb(0xFF8800)),
        ))
        .child(p.cell(
            p.tr("Foco de teclado", "Keyboard focus"),
            ColorPicker::new("cpk-focus", t).color(rgb(0x00AAFF)),
        ))
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                ColorPicker::new("cpk-disabled", t)
                    .color(rgb(0x7FCB8F))
                    .disabled(true),
            ),
        );

    p.section_page(
        p.tr(
            "Selector de color completo: botón con muestra de 20 px y código en Geist Mono que abre un Popover con área 2D, tono, opacidad opcional, campo editable y paleta guardada, o bien un panel inline sin disparador.",
            "Complete color picker: a 20 px swatch + Geist Mono code trigger opening a Popover with a 2D area, hue, optional opacity, editable field, and preset swatches, or an inline panel without a trigger.",
        ),
        vec![
            p.example(
                p.tr("Disparador con Popover", "Trigger with Popover"),
                Some(p.tr(
                    "Cambia entre Hex, RGB y HSL o activa la transparencia; Esc o clic fuera cierran el panel devolviendo el foco.",
                    "Switch between Hex, RGB, and HSL or toggle alpha; Esc or an outside click closes the panel and restores focus.",
                )),
                live,
                Some("color-picker"),
            ),
            p.example(
                p.tr("Modo inline", "Inline mode"),
                Some(p.tr(
                    "Panel directo en superficie sin botón disparador ni ventana flotante.",
                    "Direct surface panel with no trigger button or floating popover.",
                )),
                inline_demo,
                None,
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}

/// `--open`: opens the live color picker popover.
pub fn open(g: &mut Gallery, _window: &mut Window, _cx: &mut Context<Gallery>) {
    g.state::<ColorPickerDemo>().open = true;
}
