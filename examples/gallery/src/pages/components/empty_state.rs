//! empty_state page.

use std::time::Instant;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::motion::{self, Stagger};
use mk_ui::{Button, ButtonSize, EmptyState, Icon};

use super::noop;
use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
pub struct EmptyStatePageState {
    entered_at: Option<Instant>,
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let entered_at = g.state::<EmptyStatePageState>().entered_at;

    let this_replay = p.this.clone();
    let replay_btn = Button::tonal(
        "es-replay",
        t,
        p.tr("Reproducir entrada escalonada", "Replay staggered entrance"),
    )
    .size(ButtonSize::Sm)
    .on_click(move |_, _, cx| {
        this_replay.update(cx, |g, cx| {
            g.state::<EmptyStatePageState>().entered_at = Some(motion::now());
            cx.notify();
        });
    });

    let full = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(div().flex().flex_row().child(replay_btn))
        .child(
            div().rounded(px(14.0)).bg(c.bg).child(
                EmptyState::new(t, p.tr("Sin cambios", "No changes"))
                    .icon(Icon::GitBranch)
                    .body(p.tr(
                        "El árbol de trabajo está limpio.",
                        "The working tree is clean.",
                    ))
                    .action(
                        Button::tonal("es-refresh", t, p.tr("Actualizar", "Refresh"))
                            .on_click(noop),
                    )
                    .stagger(Stagger::FLOW)
                    .entered_at(entered_at),
            ),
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

    let parity = p.caption(p.tr(
        "Paridad web (empty-state): en web la ilustración entra con pop y los textos/acciones con blurIn escalonado cada 60 ms más un bucle idle opcional. En GPUI, al pasar .entered_at(Some(t)), cada parte presente (icono → título → cuerpo → acción) entra escalonada con Enter::Rise y Stagger::FLOW sin bucle continuo en reposo (0 frames tras asentarse y 0 frames sin entered_at o bajo movimiento reducido).",
        "Web parity (empty-state): web pops the illustration and staggers text/actions with blurIn 60 ms apart plus an optional idle loop. In GPUI, passing .entered_at(Some(t)) staggers each present part (icon → title → body → action) with Enter::Rise and Stagger::FLOW with no idle loop (0 frames once settled, and 0 frames without entered_at or under reduced motion).",
    ));

    p.section_page(
        p.tr(
            "El bloque centrado y apagado de «aquí no hay nada»: icono, título, cuerpo y una acción opcional. Solo el título es obligatorio.",
            "The centered, muted “nothing here” block: icon, title, body and an optional action. Only the title is required.",
        ),
        vec![
            p.example(p.tr("Completo", "Full"), None, full, Some("empty-state")),
            p.example(p.tr("Mínimo", "Minimal"), None, minimal, None),
            p.example(p.tr("Nota de paridad", "Parity note"), None, parity, None),
        ],
    )
}
