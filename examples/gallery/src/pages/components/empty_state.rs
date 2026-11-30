//! empty_state page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{Button, EmptyState, Icon};

use super::noop;
use crate::app::Gallery;
use crate::pages::P;

pub fn render(
    _g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let full = div().rounded(px(14.0)).bg(c.bg).child(
        EmptyState::new(t, p.tr("Sin cambios", "No changes"))
            .icon(Icon::GitBranch)
            .body(p.tr(
                "El árbol de trabajo está limpio.",
                "The working tree is clean.",
            ))
            .action(Button::tonal("es-refresh", t, p.tr("Actualizar", "Refresh")).on_click(noop)),
    );
    let minimal = p
        .row(12.0)
        .child(
            div().w(px(240.0)).rounded(px(14.0)).bg(c.bg).child(
                EmptyState::new(t, p.tr("Sin resultados", "No results"))
                    .icon(Icon::Search)
                    .icon_size(16.0)
                    .padding_y(16.0),
            ),
        )
        .child(
            div()
                .w(px(240.0))
                .rounded(px(14.0))
                .bg(c.bg)
                .child(EmptyState::new(t, p.tr("Solo título", "Title only")).padding_y(16.0)),
        );
    p.section_page(
        p.tr(
            "El bloque centrado y apagado de «aquí no hay nada»: icono, título, cuerpo y una acción opcional. Solo el título es obligatorio.",
            "The centered, muted “nothing here” block: icon, title, body and an optional action. Only the title is required.",
        ),
        vec![
            p.example(p.tr("Completo", "Full"), None, full, Some("empty-state")),
            p.example(p.tr("Mínimo", "Minimal"), None, minimal, None),
        ],
    )
}
