//! checkbox page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{Checkbox, RadioGroup, RadioRow};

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
    let c = t.colors;
    let d = &g.demo;
    let checks = p
        .row(32.0)
        .child(
            p.cell(
                p.tr("Marcada", "Checked"),
                Checkbox::new("ck-a", t)
                    .label(p.tr("Enviar diagnósticos", "Send diagnostics"))
                    .checked(d.checks[0])
                    .on_change(upd(&p.this, |d, v| d.checks[0] = v)),
            ),
        )
        .child(
            p.cell(
                p.tr("Sin marcar", "Unchecked"),
                Checkbox::new("ck-b", t)
                    .label(p.tr("Recordar sesión", "Remember session"))
                    .checked(d.checks[1])
                    .on_change(upd(&p.this, |d, v| d.checks[1] = v)),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado", "Keyboard focus"),
                Checkbox::new("ck-focus", t)
                    .label("Focus")
                    .checked(true)
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitada", "Disabled"),
                Checkbox::new("ck-off", t)
                    .label(p.tr("Bloqueada", "Locked"))
                    .checked(true)
                    .disabled(true),
            ),
        );
    let opts = [
        p.tr("Compacta", "Compact"),
        p.tr("Cómoda", "Comfortable"),
        p.tr("Amplia", "Spacious"),
    ];
    let radios = p
        .row(40.0)
        .child(
            p.cell(
                "horizontal(true)",
                RadioGroup::new("rg-h", t, opts)
                    .selected(Some(d.density))
                    .horizontal(true)
                    .on_change(upd(&p.this, |d, ix| d.density = ix)),
            ),
        )
        .child(
            p.cell(
                p.tr("Vertical", "Vertical"),
                RadioGroup::new("rg-v", t, opts)
                    .selected(Some(d.density))
                    .on_change(upd(&p.this, |d, ix| d.density = ix)),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco (2.ª opción)", "Focus (2nd option)"),
                RadioGroup::new("rg-focus", t, opts)
                    .selected(Some(0))
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                RadioGroup::new("rg-off", t, opts)
                    .selected(Some(2))
                    .disabled(true),
            ),
        );
    let models = [
        (
            p.tr("Rápido", "Fast"),
            p.tr(
                "Modelo pequeño, respuestas cortas",
                "Small model, short answers",
            ),
        ),
        (
            p.tr("Equilibrado", "Balanced"),
            p.tr("El de siempre", "The default"),
        ),
        (
            p.tr("Profundo", "Deep"),
            p.tr(
                "Más razonamiento, más tokens",
                "More reasoning, more tokens",
            ),
        ),
    ];
    let rows = div()
        .max_w(px(420.0))
        .flex()
        .flex_col()
        .gap(px(4.0))
        .children(models.into_iter().enumerate().map(|(ix, (title, sub))| {
            RadioRow::new("rr-model", ix, 3, t)
                .selected(Some(d.radio_row))
                .on_select(upd(&p.this, |d, i| d.radio_row = i))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(title)
                        .child(div().text_size(px(12.0)).text_color(c.muted).child(sub)),
                )
        }));
    p.section_page(
        p.tr(
            "Casilla para opciones independientes; RadioGroup y RadioRow para una elección exclusiva. RadioRow es una sola parada de Tab: flechas para moverse, Espacio para elegir.",
            "Checkbox for independent options; RadioGroup and RadioRow for an exclusive choice. RadioRow is a single Tab stop: arrows to move, Space to pick.",
        ),
        vec![
            p.example("Checkbox", None, checks, Some("checkbox")),
            p.example("RadioGroup", None, radios, Some("radio-group")),
            p.example("RadioRow", Some(p.tr("Filas grandes con cualquier contenido.", "Large rows with any content.")), rows, Some("radio-row")),
        ],
    )
}
