//! Elementos: `press_squash`, `shake`, `ring_pulse`, `enter` / `exit` and `collapse`.

use std::time::Instant;

use gpui::{AnyElement, Div, MouseButton, SharedString, div, prelude::*, px, size};
use mk_ui::motion::{
    COLLAPSE_DURATION, Enter, Exit, SHAKE_AMPLITUDE, SHAKE_FIELD_AMPLITUDE, SHAKE_FIELD_DURATION,
    collapse, collapse_done, enter_sized, exit, exit_done, now, press_squash, ring_pulse, shake,
    shake_with,
};
use mk_ui::{Button, Icon, IconButton};

use super::{State, controls, play, quiet, well};
use crate::app::Gallery;
use crate::pages::P;

/// Rows of the list demos.
const ROWS: usize = 4;
const ROW_W: f32 = 260.0;
const ROW_H: f32 = 40.0;
/// Height of a collapsible row: the row plus the gap under it.
const COLLAPSE_H: f32 = 46.0;

pub struct Demo {
    pressed_at: Option<Instant>,
    shaken_at: Option<Instant>,
    field_shaken_at: Option<Instant>,
    pulsed_at: Option<Instant>,
    entered_at: Option<Instant>,
    enter_kind: Enter,
    exit_kind: Exit,
    exit_at: Option<Instant>,
    removed: [Option<Instant>; ROWS],
}

impl Default for Demo {
    fn default() -> Self {
        Self {
            pressed_at: None,
            shaken_at: None,
            field_shaken_at: None,
            pulsed_at: None,
            entered_at: None,
            enter_kind: Enter::Rise,
            exit_kind: Exit::Up,
            exit_at: None,
            removed: [None; ROWS],
        }
    }
}

/// A fake text field (the target of the shakes).
fn field(p: &P, text: &'static str) -> Div {
    let c = p.t.colors;
    div()
        .w(px(220.0))
        .h(px(36.0))
        .px(px(12.0))
        .rounded(px(10.0))
        .bg(c.surface_2)
        .flex()
        .items_center()
        .text_size(px(13.0))
        .text_color(c.muted)
        .child(text)
}

/// A labelled column: the demo and its trigger underneath.
fn column(demo: impl IntoElement, trigger: impl IntoElement) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(12.0))
        .child(demo)
        .child(trigger)
}

fn press_block(g: &mut Gallery, p: &P) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    let pressed_at = g.state::<State>().elements.pressed_at;
    let this = p.this.clone();
    let button = div()
        .id("motion-press-target")
        .size_full()
        .rounded(px(12.0))
        .bg(c.accent_strong)
        .text_color(c.on_accent_strong)
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_size(px(14.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(p.tr("Pulsa aquí", "Press here"))
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            this.update(cx, |g, cx| {
                let s = g.state::<State>();
                s.play();
                s.elements.pressed_at = Some(now());
                cx.notify();
            });
        });
    let stage = well(p)
        .child(
            div()
                .p(px(8.0))
                .child(press_squash(button, size(px(160.0), px(48.0)), pressed_at)),
        )
        .child(p.caption(p.tr(
            "Escala 0,95 × 0,90 en 100 ms y vuelve en 500 ms con CLICK (rebasa un pelo su tamaño). gpui no tiene transformaciones: es un cambio de tamaño dentro de una caja fija.",
            "Scales to 0.95 × 0.90 in 100 ms and springs back in 500 ms with CLICK (it overshoots a hair). gpui has no transforms: it is a size change inside a fixed box.",
        )));
    p.example(
        "press_squash",
        Some(p.tr(
            "El press() de la web. Se dispara con el ratón pulsado (mouse down), no al soltar; pide frames solo mientras dura.",
            "The web press(). It fires on mouse down, not on release; it asks for frames only while it lasts.",
        )),
        stage,
        Some("motion-press"),
    )
}

fn shake_block(g: &mut Gallery, p: &P) -> AnyElement {
    let (a, b) = {
        let e = &g.state::<State>().elements;
        (e.shaken_at, e.field_shaken_at)
    };
    let stage = well(p).child(
        controls(32.0)
            .items_start()
            .child(column(
                shake(field(p, "ana@correo"), a, SHAKE_AMPLITUDE),
                play(
                    p,
                    "shake-error",
                    p.tr("Error · 4 px", "Error · 4 px"),
                    |s| {
                        s.elements.shaken_at = Some(now());
                    },
                ),
            ))
            .child(column(
                shake_with(
                    field(p, "alias de la rama"),
                    b,
                    SHAKE_FIELD_AMPLITUDE,
                    SHAKE_FIELD_DURATION,
                ),
                play(
                    p,
                    "shake-field",
                    p.tr("Campo · 5 px", "Field · 5 px"),
                    |s| {
                        s.elements.field_shaken_at = Some(now());
                    },
                ),
            )),
    );
    p.example(
        "shake",
        Some(p.tr(
            "Sacudida de error: x [0, −4, 4, −4, 0] en 500 ms con SHAKE; los campos de formulario usan ±5 px en 300 ms. No mueve a sus vecinos.",
            "Error shake: x [0, −4, 4, −4, 0] in 500 ms with SHAKE; form fields use ±5 px in 300 ms. It does not move its siblings.",
        )),
        stage,
        Some("motion-shake"),
    )
}

fn ring_block(g: &mut Gallery, p: &P) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    let pulsed_at = g.state::<State>().elements.pulsed_at;
    let row = div()
        .relative()
        .w(px(ROW_W))
        .h(px(ROW_H))
        .rounded(px(10.0))
        .bg(c.surface_2)
        .px(px(14.0))
        .flex()
        .items_center()
        .text_size(px(13.0))
        .child(p.tr("Cambios guardados", "Changes saved"))
        .child(ring_pulse(pulsed_at, t.selected_fill()).rounded(px(10.0)));
    let stage = well(p).child(controls(20.0).child(row).child(play(
        p,
        "ring-play",
        p.tr("Pulsar", "Pulse"),
        |s| s.elements.pulsed_at = Some(now()),
    )));
    p.example(
        "ring_pulse",
        Some(p.tr(
            "Anillo interior que crece a 4 px y vuelve a 0 en 1 s, en el color de selección (accent_soft). Ocupa la caja del elemento y no intercepta el ratón.",
            "An inner ring that swells to 4 px and back to 0 in 1 s, in the selection colour (accent_soft). It fills the element's box and does not intercept the mouse.",
        )),
        stage,
        Some("motion-ring"),
    )
}

/// One row of the list demos (it fills its box).
fn row(p: &P, i: usize, dot: bool) -> Div {
    let c = p.t.colors;
    div()
        .size_full()
        .rounded(px(10.0))
        .bg(c.surface_2)
        .px(px(14.0))
        .flex()
        .items_center()
        .justify_between()
        .text_size(px(13.0))
        .child(format!("{} {}", p.tr("Fila", "Row"), i + 1))
        .when(dot, |d| {
            d.child(
                div()
                    .size(px(8.0))
                    .rounded(px(4.0))
                    .bg([c.accent, c.success, c.warning, c.info][i % 4]),
            )
        })
}

fn enter_exit_block(g: &mut Gallery, p: &P) -> AnyElement {
    let (kind, entered_at, exit_kind, exit_at) = {
        let e = &g.state::<State>().elements;
        (e.enter_kind, e.entered_at, e.exit_kind, e.exit_at)
    };
    let gone = exit_done(exit_at);
    let items = (0..ROWS).filter(|_| !gone).map(|i| {
        exit(
            enter_sized(
                row(p, i, true),
                kind,
                size(px(ROW_W), px(ROW_H)),
                i,
                entered_at,
            ),
            exit_kind,
            exit_at,
        )
    });
    let list = div()
        .w(px(ROW_W))
        .h(px(ROWS as f32 * (ROW_H + 8.0)))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .children(items);
    let enters = [
        ("enter-rise", "Rise", Enter::Rise),
        ("enter-pop", "Pop", Enter::Pop),
        ("enter-soft", "Soft", Enter::Soft),
    ];
    let exits = [
        ("exit-up", "Up", Exit::Up),
        ("exit-left", "Left", Exit::Left),
        ("exit-down", "Down", Exit::Down),
    ];
    let buttons = div()
        .w(px(360.0))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(p.caption(p.tr("Entrada (escalonada)", "Enter (staggered)")))
                .child(controls(8.0).children(enters.map(|(id, label, kind)| {
                    play(p, id, label, move |s| {
                        s.elements.enter_kind = kind;
                        s.elements.exit_at = None;
                        s.elements.entered_at = Some(now());
                    })
                }))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(p.caption(p.tr("Salida", "Exit")))
                .child(controls(8.0).children(exits.map(|(id, label, kind)| {
                    play(p, id, label, move |s| {
                        s.elements.exit_kind = kind;
                        s.elements.entered_at = None;
                        s.elements.exit_at = Some(now());
                    })
                }))),
        )
        .child(
            div().flex().child(quiet(
                p,
                "enter-restore",
                p.tr("Restaurar", "Restore"),
                |s| {
                    s.elements.exit_at = None;
                    s.elements.entered_at = None;
                },
            )),
        )
        .child(p.caption(p.tr(
            "Rise baja 20 px; Pop y Soft escalan (por tamaño, sin desenfoque: gpui no tiene blur). Las salidas Up, Left y Down terminan invisibles y la fila se retira al acabar.",
            "Rise drops 20 px; Pop and Soft scale (as a size change, no blur: gpui has none). Up, Left and Down exits end invisible and the row is dropped when they finish.",
        )));
    let stage = well(p).child(controls(32.0).items_start().child(list).child(buttons));
    p.example(
        "enter · exit",
        Some(p.tr(
            "enter(Rise | Pop | Soft) con un único instante de inicio por contenedor y escalonado de 50 ms por fila; exit(Up | Left | Down) con exit_done para retirar el elemento.",
            "enter(Rise | Pop | Soft) with one start instant per container and a 50 ms stagger per row; exit(Up | Left | Down) with exit_done to drop the item.",
        )),
        stage,
        Some("motion-enter-exit"),
    )
}

fn collapse_block(g: &mut Gallery, p: &P) -> AnyElement {
    let t = p.t;
    let removed = g.state::<State>().elements.removed;
    let rows = (0..ROWS).filter(|&i| !collapse_done(removed[i])).map(|i| {
        let remove = IconButton::new(
            SharedString::from(format!("collapse-rm-{i}")),
            &t,
            Icon::Trash,
        )
        .size(28.0)
        .tooltip(p.tr("Quitar", "Remove"))
        .on_click(super::on_click(&p.this, move |s| {
            s.play();
            s.elements.removed[i] = Some(now());
        }));
        collapse(
            div()
                .h(px(COLLAPSE_H))
                .pb(px(6.0))
                .child(row(p, i, false).pr(px(6.0)).child(remove)),
            px(COLLAPSE_H),
            removed[i],
        )
    });
    let list = div()
        .w(px(ROW_W + 40.0))
        .h(px(ROWS as f32 * COLLAPSE_H))
        .flex_none()
        .flex()
        .flex_col()
        .children(rows);
    let stage = well(p).child(
        controls(24.0).items_start().child(list).child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    Button::ghost(
                        "collapse-restore",
                        &t,
                        p.tr("Restaurar filas", "Restore rows"),
                    )
                    .on_click(super::on_click(&p.this, |s| {
                        s.elements.removed = [None; ROWS];
                    })),
                )
                .child(p.caption(format!(
                    "{} {} ms · power2.in",
                    p.tr(
                        "Plegado de altura y opacidad en",
                        "Height and opacity fold in"
                    ),
                    COLLAPSE_DURATION.as_millis()
                ))),
        ),
    );
    p.example(
        "collapse",
        Some(p.tr(
            "La fila ya no está en los datos desde el primer instante; el plegado solo la decora y la fila se retira al terminar (collapse_done).",
            "The row is out of the data from the first instant; the fold only decorates it and the row is dropped when it ends (collapse_done).",
        )),
        stage,
        Some("motion-collapse"),
    )
}

pub fn blocks(g: &mut Gallery, p: &P) -> Vec<AnyElement> {
    vec![
        press_block(g, p),
        shake_block(g, p),
        ring_block(g, p),
        enter_exit_block(g, p),
        collapse_block(g, p),
    ]
}
