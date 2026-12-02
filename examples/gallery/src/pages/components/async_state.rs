//! async_state page.

use std::time::Instant;

use gpui::{AnyElement, Context, FontWeight, Window, div, prelude::*, px};
use mk_ui::{AsyncPhase, AsyncState, EmptyState, Icon, SegmentedControl, motion};

use super::noop;
use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
pub struct AsyncStatePageState {
    phase_ix: usize,
    changed_at: Option<Instant>,
    retries: u32,
}

const PHASES: [AsyncPhase; 4] = [
    AsyncPhase::Loading,
    AsyncPhase::Ready,
    AsyncPhase::Empty,
    AsyncPhase::Error,
];

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let (phase_ix, changed_at, retries) = {
        let st = g.state::<AsyncStatePageState>();
        (st.phase_ix, st.changed_at, st.retries)
    };
    let phase = PHASES[phase_ix.min(PHASES.len() - 1)];

    let this_seg = p.this.clone();
    let selector =
        SegmentedControl::new("async-phase-seg", t, ["Loading", "Ready", "Empty", "Error"])
            .compact(true)
            .selected(phase_ix)
            .on_change(move |ix, _, cx| {
                this_seg.update(cx, |g, cx| {
                    let st = g.state::<AsyncStatePageState>();
                    st.phase_ix = ix;
                    st.changed_at = Some(motion::now());
                    cx.notify();
                });
            });

    let ready_panel = div()
        .w_full()
        .p(px(14.0))
        .rounded(px(12.0))
        .bg(c.surface_2)
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.text)
                .child(p.tr("Despliegues recientes", "Recent deployments")),
        )
        .child(
            div()
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(c.muted)
                .child(p.tr(
                    "3 compilaciones completadas correctamente en los últimos 15 minutos.",
                    "3 builds completed cleanly over the last 15 minutes.",
                )),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .child(
                    div()
                        .px(px(10.0))
                        .py(px(4.0))
                        .rounded(px(8.0))
                        .bg(c.surface_3)
                        .text_size(px(12.0))
                        .text_color(c.text)
                        .whitespace_nowrap()
                        .child("main · v0.21.0"),
                )
                .child(
                    div()
                        .px(px(10.0))
                        .py(px(4.0))
                        .rounded(px(8.0))
                        .bg(c.surface_3)
                        .text_size(px(12.0))
                        .text_color(c.success)
                        .whitespace_nowrap()
                        .child("99.98 % ok"),
                ),
        );

    let this_retry = p.this.clone();
    let live_async = div()
        .w_full()
        .max_w(px(540.0))
        .p(px(14.0))
        .rounded(px(14.0))
        .bg(c.bg)
        .child(
            AsyncState::new("async-live", t, phase)
                .changed_at(changed_at)
                .ready(ready_panel)
                .empty(
                    EmptyState::new(t, p.tr("Sin datos", "No data"))
                        .icon(Icon::Search)
                        .body(p.tr(
                            "No hay elementos para los filtros seleccionados.",
                            "There are no items matching the active filters.",
                        )),
                )
                .error_message(p.tr(
                    "No se pudo conectar con el servidor de estado.",
                    "Could not reach the status server.",
                ))
                .retry_label(p.tr("Reintentar", "Retry"))
                .on_retry(move |_, _, cx| {
                    this_retry.update(cx, |g, cx| {
                        let st = g.state::<AsyncStatePageState>();
                        st.retries = st.retries.saturating_add(1);
                        st.phase_ix = 0;
                        st.changed_at = Some(motion::now());
                        cx.notify();
                    });
                }),
        );

    let interactive = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(12.0))
                .child(selector)
                .when(retries > 0, |d| {
                    d.child(p.caption(format!("{}: {retries}", p.tr("Reintentos", "Retries"))))
                }),
        )
        .child(live_async);

    let error_focus = p
        .row(16.0)
        .child(
            div()
                .w(px(280.0))
                .p(px(12.0))
                .rounded(px(14.0))
                .bg(c.bg)
                .child(
                    AsyncState::new("async-ex-focus", t, AsyncPhase::Error)
                        .error_message(p.tr(
                            "Tiempo de espera agotado (foco de teclado).",
                            "Request timed out (keyboard focus).",
                        ))
                        .retry_label(p.tr("Reintentar", "Retry"))
                        .retry_id("async-retry-focus")
                        .on_retry(noop),
                ),
        )
        .child(
            div()
                .w(px(280.0))
                .p(px(12.0))
                .rounded(px(14.0))
                .bg(c.bg)
                .child(
                    AsyncState::new("async-ex-disabled", t, AsyncPhase::Error)
                        .error_message(p.tr("Reintento deshabilitado.", "Retry disabled."))
                        .retry_label(p.tr("Reintentar", "Retry"))
                        .disabled(true)
                        .on_retry(noop),
                ),
        );

    let parity = div()
        .p(px(14.0))
        .rounded(px(12.0))
        .bg(c.bg)
        .child(p.caption(p.tr(
            "Paridad web (async-state): cuatro fases (Loading con bloques skeleton surface_2, Ready, Empty con EmptyState por defecto y Error con Icon::Alert + botón Reintentar). Mide la altura del contenido en prepaint con window.use_keyed_state, interpola altura y opacidad (0,25 → 1,0) en 300 ms con ease::SIGNATURE y libera la altura para reflow natural al terminar (0 frames en reposo y bajo movimiento reducido).",
            "Web parity (async-state): four phases (Loading with surface_2 skeleton blocks, Ready, Empty defaulting to EmptyState, and Error with Icon::Alert + Retry button). Measures content height in prepaint via window.use_keyed_state, interpolates height and opacity (0.25 → 1.0) over 300 ms on ease::SIGNATURE, and releases height for natural reflow once settled (0 frames at rest and under reduced motion).",
        )));

    p.section_page(
        p.tr(
            "Contenedor de estados asíncronos (Loading, Ready, Empty, Error) con transición suave de altura y opacidad y cero frames en reposo.",
            "Asynchronous state wrapper (Loading, Ready, Empty, Error) with smooth height and opacity transitions and zero idle frames.",
        ),
        vec![
            p.example(
                p.tr("Selector interactivo", "Interactive switcher"),
                Some(p.tr(
                    "Cambia entre Loading, Ready, Empty y Error para observar la interpolación de altura y opacidad en 300 ms.",
                    "Switch between Loading, Ready, Empty, and Error to inspect the 300 ms height and opacity interpolation.",
                )),
                interactive,
                Some("async-state"),
            ),
            p.example(
                p.tr("Foco y deshabilitado en Error", "Focus and disabled Error states"),
                Some(p.tr(
                    "Botón Reintentar con anillo de foco solo teclado (\"async-retry-focus\") y estado deshabilitado a opacidad 0,38.",
                    "Retry button with keyboard-only focus ring (\"async-retry-focus\") and 0.38 disabled opacity.",
                )),
                error_focus,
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
