//! badge-button page: the web demo (`apps/playground/src/demos/badge-button/Vanilla.astro`).

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{BadgeButton, Button, ButtonSize};

use super::noop;
use crate::app::Gallery;
use crate::pages::P;

pub struct BadgeButtonPageState {
    count: usize,
}

impl Default for BadgeButtonPageState {
    /// The demo starts with 2 items (`Vanilla.astro`, `count: 2`).
    fn default() -> Self {
        Self { count: 2 }
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let count = g.state::<BadgeButtonPageState>().count;

    let set = |p: &P, f: fn(usize) -> usize| {
        let this = p.this.clone();
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
            this.update(cx, |g, cx| {
                let st = g.state::<BadgeButtonPageState>();
                st.count = f(st.count);
                cx.notify();
            });
        }
    };

    let this = p.this.clone();
    let action = BadgeButton::new("badge-button-demo", t)
        .label(p.tr("Añadir pendiente", "Add pending"))
        .count(count)
        .on_change(move |next, _, cx| {
            this.update(cx, |g, cx| {
                g.state::<BadgeButtonPageState>().count = next;
                cx.notify();
            });
        });

    let status = if count == 0 {
        p.tr("La lista está vacía.", "The list is empty.")
            .to_string()
    } else {
        format!(
            "{count} {}",
            p.tr(
                "pendientes en tu lista local.",
                "pending items in your local list."
            )
        )
    };

    let demo = div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(12.0))
        .child(p.caption(p.tr("Tu lista de esta sesión", "Your list this session")))
        .child(
            div()
                .text_size(px(22.0))
                .text_color(t.colors.text)
                .child(p.tr("Que no se te escape.", "Don't let it slip.")),
        )
        .child(action)
        .child(p.caption(status))
        .child(
            p.row(10.0)
                .child(
                    Button::tonal("bb-ten", t, p.tr("Añadir 10", "Add 10"))
                        .size(ButtonSize::Sm)
                        .on_click(set(p, |c| c + 10)),
                )
                .child(
                    Button::ghost("bb-clear", t, p.tr("Vaciar lista", "Clear list"))
                        .size(ButtonSize::Sm)
                        .on_click(set(p, |_| 0)),
                ),
        );

    let states = p
        .row(24.0)
        .items_center()
        .child(
            p.cell(
                p.tr("Vacío (oculto)", "Empty (hidden)"),
                BadgeButton::new("bb-empty", t)
                    .label(p.tr("Guardar", "Save"))
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                p.tr("Con contador", "With count"),
                BadgeButton::new("bb-count", t)
                    .label(p.tr("Guardar", "Save"))
                    .count(3)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                "99+",
                BadgeButton::new("bb-max", t)
                    .label(p.tr("Guardar", "Save"))
                    .count(120)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                p.tr("Ocultar a cero: no", "hide_zero off"),
                BadgeButton::new("bb-zero", t)
                    .label(p.tr("Guardar", "Save"))
                    .hide_zero(false)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                BadgeButton::new("bb-focus", t)
                    .label(p.tr("Guardar", "Save"))
                    .count(1)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                BadgeButton::new("bb-disabled", t)
                    .label(p.tr("Guardar", "Save"))
                    .count(4)
                    .disabled(true)
                    .on_click(noop),
            ),
        );

    let parity = p.caption(p.tr(
        "Paridad web: botón de 48 px mínimo, radio 16 → 24 px en hover (320 ms swatch), relleno surface_3 → surface_4 (160 ms), anillo a 4 px. El badge aparece desde escala 0,35 / y 7 en 0,5 s pop, cambia desde 0,8 en 0,5 s swatch, las cifras ruedan en 0,34 s y sobre 99 lee «99+». GPUI no escala texto: la caja del badge escala y las cifras se funden. El contador es del anfitrión (como el React controlado) y paso 0 solo dispara on_click.",
        "Web parity: 48 px minimum button, radius 16 → 24 px on hover (320 ms swatch), fill surface_3 → surface_4 (160 ms), ring at 4 px. The badge appears from scale 0.35 / y 7 in 0.5 s pop, changes from 0.8 in 0.5 s swatch, digits roll in 0.34 s and above 99 it reads “99+”. GPUI cannot scale text: the badge box scales and the digits fade. The count is host-owned (like controlled React) and step 0 only fires on_click.",
    ));

    p.section_page(
        p.tr(
            "Botón con contador en línea: el badge aparece con pop, las cifras ruedan y el botón se pulsa como en el web.",
            "Button with an inline count: the badge pops in, the digits roll and the button presses like the web one.",
        ),
        vec![
            p.example(
                p.tr("Demo", "Demo"),
                Some(p.tr(
                    "Pulsa «Añadir pendiente» (ratón, Enter o Espacio); «Añadir 10» y «Vaciar lista» cambian el contador desde fuera.",
                    "Press “Add pending” (pointer, Enter or Space); “Add 10” and “Clear list” change the count from outside.",
                )),
                demo,
                Some("badge-button"),
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
            p.example(p.tr("Nota de paridad", "Parity note"), None, parity, None),
        ],
    )
}
