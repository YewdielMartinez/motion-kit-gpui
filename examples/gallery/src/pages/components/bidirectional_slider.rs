//! bidirectional-slider page: a value either side of an origin (volume 0…100 with speaker icons,
//! balance −100…100 with −/+ icons), mirroring the web `bidirectional-slider` demo.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_theme::Theme;

use crate::app::Gallery;
use crate::pages::P;
use mk_ui::{BidirectionalIcons, BidirectionalSlider, Button};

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
    volume: f32,
    balance: f32,
}

impl Default for Demo {
    fn default() -> Self {
        Self {
            volume: 62.0,
            balance: 0.0,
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
    let (volume, balance) = (d.volume, d.balance);

    let this = p.this.clone();
    let vol_change = move |v: f32, _w: &mut Window, cx: &mut gpui::App| {
        this.update(cx, |g, cx| {
            g.state::<Demo>().volume = v;
            cx.notify();
        });
    };
    let this = p.this.clone();
    let bal_change = move |v: f32, _w: &mut Window, cx: &mut gpui::App| {
        this.update(cx, |g, cx| {
            g.state::<Demo>().balance = v;
            cx.notify();
        });
    };
    let this = p.this.clone();
    let reset = move |_: &gpui::ClickEvent, _w: &mut Window, cx: &mut gpui::App| {
        this.update(cx, |g, cx| {
            let d = g.state::<Demo>();
            d.volume = 62.0;
            d.balance = 0.0;
            cx.notify();
        });
    };

    let eyebrow = |text: &'static str| {
        div()
            .text_size(px(11.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(t.colors.muted)
            .child(text)
    };

    let live = div()
        .w(px(340.0))
        .max_w_full()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(eyebrow(p.tr("Volumen", "Volume")))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(format!("{volume:.0}%")),
                        ),
                )
                .child(
                    BidirectionalSlider::new("bs-volume", t)
                        .range(0.0, 100.0)
                        .origin(0.0)
                        .step(1.0)
                        .value(volume)
                        .width(340.0)
                        .icons(BidirectionalIcons::Volume)
                        .format(|v| format!("{v:.0}%").into())
                        .on_change(vol_change),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(eyebrow(
                    p.tr("Balance · izquierda / derecha", "Balance · left / right"),
                ))
                .child(
                    BidirectionalSlider::new("bs-balance", t)
                        .range(-100.0, 100.0)
                        .origin(0.0)
                        .step(1.0)
                        .value(balance)
                        .width(340.0)
                        .icons(BidirectionalIcons::Signs)
                        .on_change(bal_change),
                ),
        )
        .child(
            div().child(Button::tonal("bs-reset", t, p.tr("Restablecer", "Reset")).on_click(reset)),
        );

    let states = p
        .row(28.0)
        .child(
            p.cell(
                p.tr("Reposo (iconos −/+)", "Rest (−/+ icons)"),
                BidirectionalSlider::new("bs-rest", t)
                    .range(-100.0, 100.0)
                    .origin(0.0)
                    .step(5.0)
                    .value(35.0)
                    .width(260.0)
                    .icons(BidirectionalIcons::Signs)
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Sin iconos", "No icons"),
                BidirectionalSlider::new("bs-noicons", t)
                    .range(0.0, 100.0)
                    .origin(50.0)
                    .value(30.0)
                    .width(260.0)
                    .icons(BidirectionalIcons::None)
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                BidirectionalSlider::new("bs-focus", t)
                    .range(-100.0, 100.0)
                    .origin(0.0)
                    .value(-40.0)
                    .width(260.0)
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                BidirectionalSlider::new("bs-disabled", t)
                    .value(25.0)
                    .width(260.0)
                    .disabled(true)
                    .on_change(|_, _, _| {}),
            ),
        );

    p.section_page(
        p.tr(
            "Valor a un lado y otro de un origen. El relleno crece desde la muesca del origen hacia el pulgar; al cruzarla la muesca rebota (0,5 s elastic.out(1,.4)) y al llegar a un extremo salta su icono. Los botones −/+ dan un paso, el doble clic vuelve al origen y la burbuja muestra el valor con signo mientras se mantiene o enfoca.",
            "A value either side of an origin. The fill grows from the origin notch towards the thumb; crossing it makes the notch spring back (0.5 s elastic.out(1,.4)) and reaching an end bumps that icon. The −/+ buttons step it, a double click returns to the origin, and the bubble shows the signed value while held or focused.",
        ),
        vec![
            p.example(
                p.tr("En vivo", "Live"),
                Some(p.tr(
                    "Volumen con iconos de altavoz (0…100, origen 0) y balance con −/+ (−100…100, origen 0). Flechas, AvPág/RePág, Inicio y Fin desde el teclado.",
                    "Volume with speaker icons (0…100, origin 0) and balance with −/+ (−100…100, origin 0). Arrows, PageUp/PageDown, Home and End from the keyboard.",
                )),
                showcase(t, live),
                Some("bidirectional-slider"),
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
