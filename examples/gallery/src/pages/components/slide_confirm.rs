//! slide-confirm page.

use std::time::Duration;

use gpui::{AnyElement, Context, Div, SharedString, Window, div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::{SlideConfirm, SlideConfirmState, Toggle};

use crate::app::Gallery;
use crate::pages::P;

const LINES: [(&str, &str, &str); 3] = [
    ("Auriculares inalámbricos", "Wireless headphones", "899,00"),
    ("Funda de silicona", "Silicone case", "150,00"),
    ("Envío exprés", "Express shipping", "200,00"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Ok,
    Error,
}

struct SlidePageState {
    fail_next: bool,
    status: SharedString,
    tone: Option<Tone>,
    order: u32,
}

impl Default for SlidePageState {
    fn default() -> Self {
        Self {
            fail_next: false,
            status: SharedString::from("Pago seguro · 3 artículos"),
            tone: None,
            order: 0,
        }
    }
}

fn card(theme: &Theme) -> Div {
    let c = theme.colors;
    div()
        .w_full()
        .rounded(px(32.0))
        .border_1()
        .border_color(c.outline_soft)
        .bg(c.surface_1)
        .p(px(24.0))
        .flex()
        .flex_col()
        .gap(px(16.0))
}

fn label(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(14.0))
        .text_color(theme.colors.muted)
        .child(text.into())
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    let (fail_next, status, tone) = {
        let st = g.state::<SlidePageState>();
        (st.fail_next, st.status.clone(), st.tone)
    };
    let status_color = match tone {
        Some(Tone::Ok) => c.text,
        Some(Tone::Error) => c.error,
        None => c.muted,
    };

    let checkout = card(&t)
        .child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .justify_between()
                .gap(px(16.0))
                .child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .text_size(px(18.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .child(p.tr("Tu pedido", "Your order")),
                )
                .child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .px(px(10.0))
                        .py(px(3.0))
                        .rounded_full()
                        .bg(c.surface_3)
                        .text_color(c.muted)
                        .text_size(px(12.0))
                        .child(p.tr("3 artículos", "3 items")),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .children(LINES.iter().map(|(es, en, price)| {
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .gap(px(16.0))
                        .py(px(4.0))
                        .text_size(px(14.0))
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .text_color(c.muted)
                                .child(p.tr(es, en)),
                        )
                        .child(
                            div()
                                .flex_none()
                                .whitespace_nowrap()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .child(*price),
                        )
                })),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .justify_between()
                .gap(px(16.0))
                .pt(px(12.0))
                .border_t_1()
                .border_color(c.outline_soft)
                .child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .text_size(px(14.0))
                        .text_color(c.muted)
                        .child(p.tr("Total", "Total")),
                )
                .child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .text_size(px(24.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .child("1.249,00 MXN"),
                ),
        )
        .child({
            let this_pay = p.this.clone();
            let this_state = p.this.clone();
            SlideConfirm::new("slide-pay", &t)
                .label(p.tr("Desliza para pagar", "Slide to pay"))
                .loading_label(p.tr("Procesando…", "Processing…"))
                .success_label(p.tr("Pagado", "Paid"))
                .error_label(p.tr("Pago rechazado", "Payment declined"))
                .reset_after(Duration::from_millis(3200))
                .on_confirm(move |cx| {
                    this_pay.update(cx, |g, cx| {
                        let msg = g
                            .lang
                            .t("Contactando con el banco…", "Contacting the bank…");
                        let st = g.state::<SlidePageState>();
                        st.status = SharedString::from(msg);
                        st.tone = None;
                        cx.notify();
                    });
                    let this = this_pay.clone();
                    Some(cx.spawn(async move |cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(1400))
                            .await;
                        this.update(cx, |g, cx| {
                            let declined = g
                                .lang
                                .t("Tarjeta rechazada · reintenta", "Card declined · try again");
                            let order_word = g.lang.t("Pedido", "Order");
                            let confirmed_word = g.lang.t("confirmado", "confirmed");
                            let st = g.state::<SlidePageState>();
                            if st.fail_next {
                                st.fail_next = false;
                                st.status = SharedString::from(declined);
                                st.tone = Some(Tone::Error);
                                cx.notify();
                                Err(SharedString::from("rechazado"))
                            } else {
                                st.order += 1;
                                st.status = SharedString::from(format!(
                                    "{order_word} #A-{} {confirmed_word}",
                                    2041 + st.order
                                ));
                                st.tone = Some(Tone::Ok);
                                cx.notify();
                                Ok(())
                            }
                        })
                        .unwrap_or(Err(SharedString::from("rechazado")))
                    }))
                })
                .on_state_change(move |state, cx| {
                    if state == SlideConfirmState::Idle {
                        this_state.update(cx, |g, cx| {
                            let msg = g
                                .lang
                                .t("Pago seguro · 3 artículos", "Secure payment · 3 items");
                            let st = g.state::<SlidePageState>();
                            if st.tone != Some(Tone::Error) {
                                st.status = SharedString::from(msg);
                                st.tone = None;
                                cx.notify();
                            }
                        });
                    }
                })
        })
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child({
                    let this = p.this.clone();
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .text_size(px(14.0))
                        .child(Toggle::new("slide-fail", &t).on(fail_next).on_change(
                            move |on, _, cx| {
                                this.update(cx, |g, cx| {
                                    g.state::<SlidePageState>().fail_next = on;
                                    cx.notify();
                                });
                            },
                        ))
                        .child(p.tr("Rechazar el próximo pago", "Decline the next payment"))
                })
                .child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .text_size(px(13.0))
                        .text_color(status_color)
                        .child(status),
                ),
        );

    let disabled = card(&t)
        .child(label(&t, p.tr("Deshabilitado", "Disabled")))
        .child(
            SlideConfirm::new("slide-disabled", &t)
                .label(p.tr("Desliza para pagar", "Slide to pay"))
                .disabled(true),
        );

    let tall = card(&t)
        .child(label(
            &t,
            p.tr("Alto 72 px · umbral 0,5", "72 px tall · 0.5 threshold"),
        ))
        .child(
            SlideConfirm::new("slide-tall", &t)
                .label(p.tr("Desliza para confirmar", "Slide to confirm"))
                .height(72.0)
                .threshold(0.5)
                .reset_after(Duration::from_millis(1800)),
        );

    let quiet = card(&t)
        .child(label(&t, p.tr("Sin partículas", "No particles")))
        .child(
            SlideConfirm::new("slide-quiet", &t)
                .label(p.tr("Desliza para enviar", "Slide to send"))
                .success_label(p.tr("Enviado", "Sent"))
                .burst(false)
                .reset_after(Duration::from_millis(1800)),
        );

    let lead = p.tr(
        "Arrastra el pulgar hasta el final para confirmar (umbral 0,9). Una estela lo acompaña, la etiqueta se desenfoca y al pasar el umbral la estela se calienta. Soltar antes lo devuelve con SWATCH; pasado el umbral se acopla y confirma: el color de éxito barre la pista en 0,6 s con WIPE, la marca se dibuja y salen 9 pares de partículas.",
        "Drag the thumb to the end to confirm (0.9 threshold). A trail follows it, the label blurs away and past the threshold the trail warms up. Releasing early springs it back on SWATCH; past the threshold it snaps and confirms: the success colour wipes the track over 0.6 s on WIPE, the check draws itself and 9 particle pairs burst out.",
    );

    p.section_page(
        lead,
        vec![
            p.example(
                p.tr("Pagar el pedido", "Pay the order"),
                Some(p.tr(
                    "Una promesa falsa de 1,4 s: con el interruptor de rechazo activo, el pago falla una vez, tiñe la pista de peligro, sacude y se reinicia.",
                    "A fake 1.4 s promise: with the decline switch on, the payment fails once, tints the track danger, shakes and resets.",
                )),
                checkout,
                Some("slide-confirm"),
            ),
            p.example(
                p.tr("Variantes", "Variants"),
                Some(p.tr(
                    "Alto configurable (72 px), umbral 0,5, sin partículas y deshabilitado.",
                    "Configurable height (72 px), 0.5 threshold, no particles and disabled.",
                )),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_start()
                            .gap(px(16.0))
                            .child(div().flex_1().min_w(px(260.0)).child(tall))
                            .child(div().flex_1().min_w(px(260.0)).child(quiet)),
                    )
                    .child(disabled),
                None,
            ),
            p.example(
                p.tr("Nota de paridad", "Parity note"),
                None,
                p.caption(p.tr(
                    "Teclado: flechas avanzan cuartos, Re/Av Pág mitades, Fin/Intro/Espacio confirman (el pulgar cruza), Inicio/Escape lo devuelven; soltar el foco a mitad lo devuelve. GPUI no tiene clip-path ni blur: el barrido es un ancho que crece y el fundido de la etiqueta usa opacidad y 28 px de desplazamiento (el brillo infinito y el vaivén de la flecha no se dibujan para no pedir frames en reposo).",
                    "Keyboard: arrows step quarters, PageUp/PageDown halves, End/Enter/Space confirm (the thumb crosses), Home/Escape send it back; blurring mid-way returns it. GPUI has no clip-path or blur: the wipe is a growing width and the label fade uses opacity plus a 28 px offset (the infinite shimmer and arrow nudge are not drawn so the control asks for no frames at rest).",
                )),
                None,
            ),
        ],
    )
}
