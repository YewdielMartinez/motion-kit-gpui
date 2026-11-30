//! toggle page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{SettingRow, Toggle};

use super::upd;
use crate::app::Gallery;
use crate::pages::P;

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let d = &g.demo;
    let states = p
        .row(32.0)
        .child(p.cell(
            p.tr("Apagado", "Off"),
            Toggle::new("tg-off", t).on(false).on_change(|_, _, _| {}),
        ))
        .child(p.cell(
            p.tr("Encendido", "On"),
            Toggle::new("tg-on", t).on(true).on_change(|_, _, _| {}),
        ))
        .child(p.cell(
            p.tr("Foco de teclado", "Keyboard focus"),
            Toggle::new("tg-focus", t).on(true).on_change(|_, _, _| {}),
        ));
    let labels = [
        (
            p.tr("Migas en la barra de título", "Breadcrumb in the titlebar"),
            p.tr(
                "Muestra la ruta del proyecto activo.",
                "Shows the path of the active project.",
            ),
        ),
        (
            p.tr("Reducir movimiento", "Reduce motion"),
            p.tr(
                "Quita las animaciones de hover y pulsación.",
                "Removes hover and press animations.",
            ),
        ),
        (
            p.tr("Sonido al terminar", "Sound when done"),
            p.tr(
                "Un aviso corto cuando un agente acaba.",
                "A short chime when an agent finishes.",
            ),
        ),
    ];
    let rows = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .max_w(px(560.0))
        .children(labels.into_iter().enumerate().map(|(ix, (label, desc))| {
            SettingRow::new(
                t,
                label,
                Toggle::new(format!("tg-row-{ix}"), t)
                    .on(d.toggles[ix])
                    .on_change(upd(&p.this, move |d, on| d.toggles[ix] = on)),
            )
            .description(desc)
        }));
    p.section_page(
        p.tr(
            "Interruptor de encendido / apagado que aplica el cambio al instante. Espacio o Enter lo conmutan con el teclado.",
            "On / off switch that applies the change at once. Space or Enter toggle it from the keyboard.",
        ),
        vec![
            p.example(p.tr("Estados", "States"), None, states, Some("toggle")),
            p.example(p.tr("En filas de ajustes", "In setting rows"), None, rows, None),
        ],
    )
}
