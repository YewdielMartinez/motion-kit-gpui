//! notification_bell page.

use std::time::Instant;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::notification_bell::NotificationBell;
use mk_ui::{Button, ButtonSize, Toggle, motion};

use super::noop;
use crate::app::Gallery;
use crate::pages::P;

pub struct NotificationBellPageState {
    count: usize,
    ring_at: Option<Instant>,
    show_bubble: bool,
    last_message_ix: usize,
}

impl Default for NotificationBellPageState {
    fn default() -> Self {
        Self {
            count: 3,
            ring_at: None,
            show_bubble: true,
            last_message_ix: 0,
        }
    }
}

const MESSAGES: [(&str, &str); 3] = [
    ("Nueva cita a las 10:00", "New meeting at 10:00"),
    ("Compilación completada", "Build succeeded"),
    ("2 revisiones pendientes", "2 pending reviews"),
];

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let (count, ring_at, show_bubble, msg_ix) = {
        let st = g.state::<NotificationBellPageState>();
        (st.count, st.ring_at, st.show_bubble, st.last_message_ix)
    };
    let (msg_es, msg_en) = MESSAGES[msg_ix % MESSAGES.len()];

    let this_bell = p.this.clone();
    let mut live_bell = NotificationBell::new("bell-live", t)
        .count(count)
        .ring_at(ring_at)
        .tooltip(p.tr("Notificaciones", "Notifications"))
        .on_click(move |_, _, cx| {
            this_bell.update(cx, |g, cx| {
                let st = g.state::<NotificationBellPageState>();
                st.ring_at = Some(motion::now());
                cx.notify();
            });
        });
    if show_bubble && count > 0 {
        live_bell = live_bell.message(p.tr(msg_es, msg_en));
    }

    let this_ring = p.this.clone();
    let ring_btn = Button::tonal("bell-ring-btn", t, p.tr("Hacer sonar", "Ring"))
        .size(ButtonSize::Sm)
        .on_click(move |_, _, cx| {
            this_ring.update(cx, |g, cx| {
                let st = g.state::<NotificationBellPageState>();
                st.count = st.count.saturating_add(1);
                st.last_message_ix = (st.last_message_ix + 1) % MESSAGES.len();
                st.ring_at = Some(motion::now());
                cx.notify();
            });
        });

    let this_reset = p.this.clone();
    let reset_btn = Button::ghost("bell-reset-btn", t, p.tr("Reiniciar", "Reset"))
        .size(ButtonSize::Sm)
        .on_click(move |_, _, cx| {
            this_reset.update(cx, |g, cx| {
                let st = g.state::<NotificationBellPageState>();
                st.count = 0;
                st.ring_at = None;
                cx.notify();
            });
        });

    let this_bubble = p.this.clone();
    let bubble_toggle =
        Toggle::new("bell-bubble-tg", t)
            .on(show_bubble)
            .on_change(move |on, _, cx| {
                this_bubble.update(cx, |g, cx| {
                    g.state::<NotificationBellPageState>().show_bubble = on;
                    cx.notify();
                });
            });

    let interactive = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            p.row(16.0)
                .items_center()
                .child(ring_btn)
                .child(reset_btn)
                .child(p.cell(p.tr("Burbuja", "Bubble"), bubble_toggle)),
        )
        .child(live_bell);

    let states = p
        .row(24.0)
        .items_center()
        .child(p.cell(
            p.tr("Sin avisos", "Empty"),
            NotificationBell::new("bell-empty", t).on_click(noop),
        ))
        .child(
            p.cell(
                p.tr("Con contador", "With count"),
                NotificationBell::new("bell-count", t)
                    .count(3)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                "99+",
                NotificationBell::new("bell-overflow", t)
                    .count(120)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                p.tr("Con burbuja", "With bubble"),
                NotificationBell::new("bell-bubble", t)
                    .count(2)
                    .message(p.tr("3 builds listos", "3 builds ready"))
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                NotificationBell::new("bell-focus", t)
                    .count(1)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                NotificationBell::new("bell-disabled", t)
                    .count(4)
                    .disabled(true)
                    .on_click(noop),
            ),
        );

    let parity = p.caption(p.tr(
        "Paridad web: θ = 14°·e^(−4t)·sin(6πt) durante 900 ms sobre Icon::Bell con Transformation::rotate, dos ondas concéntricas escalonadas en canvas (escala 0,6 → 1,9 y opacidad 0,55 → 0), insignia pop y burbuja inverse_glass con Enter::Soft (0 frames en reposo y bajo movimiento reducido).",
        "Web parity: θ = 14°·e^(−4t)·sin(6πt) over 900 ms on Icon::Bell via Transformation::rotate, two staggered concentric canvas waves (0.6 → 1.9 scale, 0.55 → 0 opacity), badge pop, and inverse-glass bubble with Enter::Soft (0 frames at rest and under reduced motion).",
    ));

    p.section_page(
        p.tr(
            "Botón circular de notificaciones (36 × 36 px) con oscilación amortiguada de Icon::Bell, ondas concéntricas en canvas, insignia numérica y burbuja opcional.",
            "Circular notification button (36 × 36 px) with damped Icon::Bell swing, concentric canvas ripples, unread count badge, and optional message bubble.",
        ),
        vec![
            p.example(
                p.tr("Demo interactiva", "Interactive demo"),
                Some(p.tr(
                    "Pulsa Hacer sonar para sumar un aviso, oscilar la campana y lanzar las ondas concéntricas.",
                    "Press Ring to increment the count, swing the bell, and emit concentric ripples.",
                )),
                interactive,
                Some("notification-bell"),
            ),
            p.example(
                p.tr("Estados", "States"),
                Some(p.tr(
                    "Superficie surface_3 con capa hover al 8 %, press_squash, anillo de foco solo teclado y opacidad 0,38 al deshabilitar.",
                    "surface_3 fill with 8 % hover state layer, press_squash, keyboard-only focus ring, and 0.38 disabled opacity.",
                )),
                states,
                None,
            ),
            p.example(
                p.tr("Nota de paridad", "Parity note"),
                None,
                parity,
                None,
            ),
        ],
    )
}
