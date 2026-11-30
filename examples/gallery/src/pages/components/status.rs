//! status page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{Button, RowStatus, Spinner, StatusGlyph};

use crate::app::Gallery;
use crate::pages::P;

pub fn render(
    _g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let glyphs = p.row(32.0).children(
        [
            (RowStatus::Working, p.tr("Trabajando", "Working")),
            (RowStatus::Waiting, p.tr("Esperando", "Waiting")),
            (RowStatus::Done, p.tr("Hecho", "Done")),
            (RowStatus::Error, "Error"),
        ]
        .into_iter()
        .map(|(s, label)| {
            p.cell(
                label,
                div()
                    .size(px(36.0))
                    .rounded(px(10.0))
                    .bg(t.colors.surface_2)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(StatusGlyph::new(t, s)),
            )
        }),
    );
    let spin = p
        .row(32.0)
        .child(p.cell("accent", Spinner::new(t.colors.accent)))
        .child(p.cell("muted", Spinner::new(t.colors.muted)))
        .child(
            p.cell(
                p.tr("Junto a un botón", "Next to a button"),
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        Button::tonal("st-btn", t, p.tr("Publicando…", "Publishing…"))
                            .disabled(true),
                    )
                    .child(Spinner::new(t.colors.accent)),
            ),
        );
    p.section_page(
        p.tr(
            "La marca de 16 px del ciclo de vida de una fila, y el spinner de barras. Son lo único que se anima en reposo, y solo mientras están en pantalla (con reducir movimiento se quedan quietos).",
            "The 16 px lifecycle mark of a row, and the bar spinner. They are the only things that animate at rest, and only while on screen (reduce motion freezes them).",
        ),
        vec![
            p.example("StatusGlyph", None, glyphs, Some("status")),
            p.example("Spinner", None, spin, None),
        ],
    )
}
