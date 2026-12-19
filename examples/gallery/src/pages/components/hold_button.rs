//! hold-button page.

use gpui::{AnyElement, Context, Div, SharedString, Window, div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::{Button, HoldButton, HoldTone};

use crate::app::Gallery;
use crate::pages::P;

const TRASH: [&str; 3] = ["Factura #2041", "Factura #2042", "Factura #2043"];

struct HoldButtonPageState {
    count: u32,
    last: Option<SharedString>,
    trash: Vec<SharedString>,
}

impl Default for HoldButtonPageState {
    fn default() -> Self {
        Self {
            count: 0,
            last: None,
            trash: TRASH.iter().map(|s| SharedString::from(*s)).collect(),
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

fn title(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(18.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .child(text.into())
}

fn meta(theme: &Theme, text: impl Into<SharedString>) -> Div {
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
    let (count, last, trash) = {
        let st = g.state::<HoldButtonPageState>();
        (st.count, st.last.clone(), st.trash.clone())
    };
    let empty = trash.is_empty();

    let out = if count == 0 {
        p.tr("Nada confirmado", "Nothing confirmed").to_string()
    } else {
        let noun = if count == 1 {
            p.tr("confirmación", "confirmation")
        } else {
            p.tr("confirmaciones", "confirmations")
        };
        format!(
            "{count} {noun} · {}: {}",
            p.tr("última", "last"),
            last.unwrap_or_default()
        )
    };

    let account = card(&t)
        .child(title(p.tr("Eliminar la cuenta", "Delete the account")))
        .child(meta(
            &t,
            p.tr(
                "Mantén pulsado el botón (o Espacio) para confirmar. Soltar antes lo cancela.",
                "Hold the button (or Space) to confirm. Releasing early cancels it.",
            ),
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child({
                    let this = p.this.clone();
                    HoldButton::new(
                        "hold-account",
                        &t,
                        p.tr("Eliminar cuenta", "Delete account"),
                    )
                    .duration_ms(1400)
                    .done_label(p.tr("Cuenta eliminada", "Account deleted"))
                    .on_confirm(move |cx| {
                        this.update(cx, |g, cx| {
                            let st = g.state::<HoldButtonPageState>();
                            st.count += 1;
                            st.last = Some(SharedString::from("Cuenta eliminada"));
                            cx.notify();
                        });
                    })
                })
                .child({
                    let this = p.this.clone();
                    HoldButton::new("hold-publish", &t, p.tr("Publicar", "Publish"))
                        .tone(HoldTone::Neutral)
                        .duration_ms(900)
                        .holding_label(p.tr("Publicando…", "Publishing…"))
                        .done_label(p.tr("Publicado", "Published"))
                        .on_confirm(move |cx| {
                            this.update(cx, |g, cx| {
                                let st = g.state::<HoldButtonPageState>();
                                st.count += 1;
                                st.last = Some(SharedString::from("Publicado"));
                                cx.notify();
                            });
                        })
                }),
        )
        .child(
            div()
                .text_size(px(14.0))
                .text_color(t.colors.muted)
                .child(out),
        );

    let trash_card = card(&t)
        .child(title(p.tr("Vaciar la papelera", "Empty the trash")))
        .child(meta(
            &t,
            if empty {
                p.tr("Nada que borrar.", "Nothing to delete.").to_string()
            } else {
                format!(
                    "{} {}",
                    trash.len(),
                    p.tr(
                        "elementos se borrarán para siempre.",
                        "items will be deleted forever.",
                    )
                )
            },
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .children(trash.iter().map(|item| {
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .text_size(px(14.0))
                        .child(div().flex_none().whitespace_nowrap().child(item.clone()))
                        .child(
                            div()
                                .flex_none()
                                .whitespace_nowrap()
                                .text_color(t.colors.muted)
                                .child("12 KB"),
                        )
                })),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child({
                    let this = p.this.clone();
                    HoldButton::new("hold-trash", &t, p.tr("Vaciar papelera", "Empty trash"))
                        .duration_ms(1200)
                        .holding_label(p.tr("Sigue pulsando…", "Keep holding…"))
                        .done_label(p.tr("Papelera vacía", "Trash emptied"))
                        .disabled(empty)
                        .on_confirm(move |cx| {
                            this.update(cx, |g, cx| {
                                g.state::<HoldButtonPageState>().trash.clear();
                                cx.notify();
                            });
                        })
                })
                .child({
                    let this = p.this.clone();
                    Button::text("hold-restore", &t, p.tr("Restaurar", "Restore")).on_click(
                        move |_, _, cx| {
                            this.update(cx, |g, cx| {
                                let st = g.state::<HoldButtonPageState>();
                                st.trash = TRASH.iter().map(|s| SharedString::from(*s)).collect();
                                cx.notify();
                            });
                        },
                    )
                }),
        );

    let lead = p.tr(
        "Mantener pulsado confirma sin un clic accidental: el relleno cruza la píldora en 1200 ms con power1.in mientras el botón se comprime a 0,96; soltar antes devuelve el relleno en 0,5 s con SWATCH. Al completar, el botón rebota, una marca se dibuja y salen 8 pares de partículas.",
        "Hold to confirm without an accidental click: the fill crosses the pill in 1200 ms on power1.in while the button presses to 0.96; releasing early springs the fill back over 0.5 s on SWATCH. On completion the button bounces, a check draws itself and 8 particle pairs burst out.",
    );

    p.section_page(
        lead,
        vec![
            p.example(
                p.tr("Eliminar la cuenta", "Delete the account"),
                Some(p.tr(
                    "Dos tonos: error (por defecto) y neutro. Aquí con duraciones de 1400 y 900 ms.",
                    "Two tones: error (default) and neutral. Here with 1400 and 900 ms holds.",
                )),
                account,
                Some("hold-button"),
            ),
            p.example(
                p.tr("Vaciar la papelera", "Empty the trash"),
                Some(p.tr(
                    "El botón se deshabilita cuando la papelera está vacía; Restaurar la vuelve a llenar.",
                    "The button disables itself when the trash is empty; Restore fills it again.",
                )),
                trash_card,
                None,
            ),
            p.example(
                p.tr("Nota de paridad", "Parity note"),
                None,
                p.caption(p.tr(
                    "Teclado: Espacio o Enter mantienen (sin repetir); soltar cancela; perder el foco cancela. Movimiento reducido: el relleno salta y no hay partículas, pero la confirmación llega a su tiempo. GPUI no tiene transform, así que el 0,96 y el rebote son cambios de caja (el texto no se escala).",
                    "Keyboard: Space or Enter hold (repeats ignored); releasing cancels; losing focus cancels. Reduced motion: the fill jumps and there are no particles, but the confirmation still arrives on time. GPUI has no transform, so the 0.96 press and the bounce are box-size changes (text is not scaled).",
                )),
                None,
            ),
        ],
    )
}
