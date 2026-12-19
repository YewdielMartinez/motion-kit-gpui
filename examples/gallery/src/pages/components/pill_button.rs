//! pill-button page: a pill whose fill gathers into a circle around the icon on hover or focus,
//! plus the `expand` variant, mirroring the web `pill-button` demo.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};

use crate::app::Gallery;
use crate::pages::P;
use mk_ui::PillButton;

#[derive(Default)]
struct Demo {
    message: String,
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let message = g.state::<Demo>().message.clone();

    let this = p.this.clone();
    let ask = move |_: &gpui::ClickEvent, _w: &mut Window, cx: &mut gpui::App| {
        this.update(cx, |g, cx| {
            g.state::<Demo>().message = "Vamos a conversar.".into();
            cx.notify();
        });
    };
    let this = p.this.clone();
    let start = move |_: &gpui::ClickEvent, _w: &mut Window, cx: &mut gpui::App| {
        this.update(cx, |g, cx| {
            g.state::<Demo>().message = "Tu siguiente proyecto empieza aquí.".into();
            cx.notify();
        });
    };

    let stage = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(16.0))
        .child(
            PillButton::new("pbtn-ask", t, p.tr("Haz una pregunta", "Ask a question"))
                .on_click(ask),
        )
        .child(
            PillButton::new(
                "pbtn-start",
                t,
                p.tr("Empezar un proyecto", "Start a project"),
            )
            .expand(true)
            .on_click(start),
        );

    let message_line = div()
        .min_h(px(20.0))
        .text_size(px(13.0))
        .text_color(t.colors.muted)
        .child({
            let text: gpui::SharedString = if message.is_empty() {
                p.tr(
                    "Pasa el puntero, enfoca con Tab o toca: el fondo se reúne alrededor del icono.",
                    "Hover, focus with Tab or tap: the fill gathers around the icon.",
                )
                .into()
            } else {
                message.into()
            };
            text
        });

    let states = p
        .row(28.0)
        .child(p.cell(
            p.tr("Reposo", "Rest"),
            PillButton::new("pbtn-rest", t, "Haz una pregunta").on_click(|_, _, _| {}),
        ))
        .child(p.cell(
            p.tr("Foco de teclado", "Keyboard focus"),
            PillButton::new("pbtn-focus", t, "Haz una pregunta").on_click(|_, _, _| {}),
        ))
        .child(p.cell(
            p.tr("Expand (reposo)", "Expand (rest)"),
            PillButton::new("pbtn-expand", t, "Empezar").expand(true),
        ))
        .child(p.cell(
            p.tr("Deshabilitado", "Disabled"),
            PillButton::new("pbtn-disabled", t, "Deshabilitado").disabled(true),
        ));

    p.section_page(
        p.tr(
            "Botón píldora cuyo fondo se reúne en un círculo alrededor del icono al pasar el puntero o enfocar; al salir, se despliega de nuevo. La etiqueta se desplaza y cambia al color del texto en 0,5 s SWATCH. La variante expand empieza como círculo y se abre a píldora al pasar.",
            "A pill button whose fill gathers into a circle around the icon on hover or focus; on leave it spreads back. The label slides and turns to the text colour over 0.5 s SWATCH. The expand variant starts as the circle and opens into the pill on hover.",
        ),
        vec![
            p.example(
                p.tr("En vivo", "Live"),
                Some(p.tr(
                    "El de la izquierda es la píldora normal; el de la derecha, expand. Enter o Espacio lo activan con el teclado.",
                    "The left one is the normal pill; the right one is expand. Enter or Space activate it from the keyboard.",
                )),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(stage)
                    .child(message_line),
                Some("pill-button"),
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}
