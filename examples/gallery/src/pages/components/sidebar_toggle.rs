//! sidebar_toggle page.

use std::time::Instant;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{SidebarToggle, SidebarToggleVariant, motion};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
pub struct SidebarTogglePageState {
    crossfade_open: bool,
    crossfade_at: Option<Instant>,
    burger_open: bool,
    burger_at: Option<Instant>,
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let (crossfade_open, crossfade_at, burger_open, burger_at) = {
        let st = g.state::<SidebarTogglePageState>();
        (
            st.crossfade_open,
            st.crossfade_at,
            st.burger_open,
            st.burger_at,
        )
    };

    let this_cf = p.this.clone();
    let crossfade_demo = SidebarToggle::new("sb-live-crossfade", t, crossfade_open)
        .variant(SidebarToggleVariant::Crossfade)
        .toggled_at(crossfade_at)
        .tooltip(if crossfade_open {
            p.tr("Ocultar barra lateral", "Hide sidebar")
        } else {
            p.tr("Mostrar barra lateral", "Show sidebar")
        })
        .on_toggle(move |next, _, cx| {
            this_cf.update(cx, |g, cx| {
                let st = g.state::<SidebarTogglePageState>();
                st.crossfade_open = next;
                st.crossfade_at = Some(motion::now());
                cx.notify();
            });
        });

    let this_bg = p.this.clone();
    let burger_demo = SidebarToggle::new("sb-live-burger", t, burger_open)
        .variant(SidebarToggleVariant::Burger)
        .toggled_at(burger_at)
        .tooltip(if burger_open {
            p.tr("Cerrar menú", "Close menu")
        } else {
            p.tr("Abrir menú", "Open menu")
        })
        .on_toggle(move |next, _, cx| {
            this_bg.update(cx, |g, cx| {
                let st = g.state::<SidebarTogglePageState>();
                st.burger_open = next;
                st.burger_at = Some(motion::now());
                cx.notify();
            });
        });

    let variants = p
        .row(28.0)
        .items_center()
        .child(
            p.cell(
                if crossfade_open {
                    "Crossfade · Open"
                } else {
                    "Crossfade · Closed"
                },
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(crossfade_demo)
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(c.muted)
                            .whitespace_nowrap()
                            .child(if crossfade_open {
                                p.tr("Abierto", "Open")
                            } else {
                                p.tr("Cerrado", "Closed")
                            }),
                    ),
            ),
        )
        .child(
            p.cell(
                if burger_open {
                    "Burger · Open"
                } else {
                    "Burger · Closed"
                },
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(burger_demo)
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(c.muted)
                            .whitespace_nowrap()
                            .child(if burger_open {
                                p.tr("Abierto", "Open")
                            } else {
                                p.tr("Cerrado", "Closed")
                            }),
                    ),
            ),
        );

    let states = p
        .row(28.0)
        .child(p.cell(
            p.tr("Cerrado", "Closed"),
            SidebarToggle::new("sb-closed", t, false).on_toggle(|_, _, _| {}),
        ))
        .child(p.cell(
            p.tr("Abierto", "Open"),
            SidebarToggle::new("sb-open", t, true).on_toggle(|_, _, _| {}),
        ))
        .child(p.cell(
            p.tr("Foco de teclado", "Keyboard focus"),
            SidebarToggle::new("sb-focus", t, false).on_toggle(|_, _, _| {}),
        ))
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                SidebarToggle::new("sb-disabled", t, false)
                    .disabled(true)
                    .on_toggle(|_, _, _| {}),
            ),
        );

    p.section_page(
        p.tr(
            "Botón circular de 32 px para alternar una barra lateral o menú. Paridad: Crossfade (recomendado en escritorio) cruza SidebarLeft ↔ Close con leve escala en 150 ms; Burger reproduce .mk-burger con tres barras en canvas que se pliegan en X en 1,1 s (ease::SIENA, escalonado de 50 ms).",
            "32 px circular toggle for opening and closing a sidebar or menu. Parity: Crossfade (recommended on desktop) swaps SidebarLeft ↔ Close with a subtle scale over 150 ms; Burger reproduces .mk-burger with three canvas bars folding into an X over 1.1 s (ease::SIENA, 50 ms stagger).",
        ),
        vec![
            p.example(
                p.tr("Variantes en vivo", "Live variants"),
                Some(p.tr(
                    "Haz clic o pulsa Enter/Espacio para alternar Crossfade (150 ms) y Burger (1,1 s + 100 ms).",
                    "Click or press Enter/Space to toggle Crossfade (150 ms) and Burger (1.1 s + 100 ms).",
                )),
                variants,
                Some("sidebar-toggle"),
            ),
            p.example(
                p.tr("Estados", "States"),
                Some(p.tr(
                    "Capa hover al 8 %, press_squash, anillo de foco solo por teclado y deshabilitado a 0,38.",
                    "8 % hover state layer, press_squash, keyboard-only focus ring, and 0.38 disabled opacity.",
                )),
                states,
                None,
            ),
        ],
    )
}
