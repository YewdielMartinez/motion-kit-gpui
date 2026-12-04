//! save_status page.

use std::time::Instant;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{SavePhase, SaveStatus, SegmentedControl, motion};

use super::noop;
use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
pub struct SaveStatusPageState {
    phase_ix: usize,
    changed_at: Option<Instant>,
    retries: u32,
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let (phase_ix, changed_at, retries) = {
        let st = g.state::<SaveStatusPageState>();
        (st.phase_ix, st.changed_at, st.retries)
    };

    let this_seg = p.this.clone();
    let picker = SegmentedControl::new(
        "save-phase-seg",
        t,
        [
            p.tr("Sin cambios", "Idle"),
            p.tr("Editado", "Dirty"),
            p.tr("Guardando", "Saving"),
            p.tr("Guardado", "Saved"),
            "Error",
        ],
    )
    .compact(true)
    .selected(phase_ix)
    .on_change(move |ix, _, cx| {
        this_seg.update(cx, |g, cx| {
            let st = g.state::<SaveStatusPageState>();
            st.phase_ix = ix;
            st.changed_at = Some(motion::now());
            cx.notify();
        });
    });

    let live_phase = match phase_ix {
        0 => SavePhase::Idle,
        1 => SavePhase::Dirty,
        2 => SavePhase::Saving,
        3 => SavePhase::saved_label(p.tr("Guardado · ahora", "Saved · just now")),
        _ => SavePhase::error_label(p.tr("Sin conexión", "Offline")),
    };

    let this_retry = p.this.clone();
    let live = SaveStatus::new("save-live", t, live_phase)
        .changed_at(changed_at)
        .idle_label(p.tr("Sin cambios", "No changes"))
        .dirty_label(p.tr("Cambios sin guardar", "Unsaved changes"))
        .saving_label(p.tr("Guardando…", "Saving…"))
        .retry_label(p.tr("Reintentar", "Retry"))
        .on_retry(move |_, _, cx| {
            this_retry.update(cx, |g, cx| {
                let st = g.state::<SaveStatusPageState>();
                st.retries = st.retries.saturating_add(1);
                st.phase_ix = 2;
                st.changed_at = Some(motion::now());
                cx.notify();
            });
        });

    let interactive = div().flex().flex_col().gap(px(16.0)).child(picker).child(
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(12.0))
            .child(live)
            .when(retries > 0, |d| {
                d.child(p.caption(format!("{}: {retries}", p.tr("Reintentos", "Retries"))))
            }),
    );

    let all_phases = p
        .row(16.0)
        .child(
            p.cell(
                "Idle",
                SaveStatus::new("save-ex-idle", t, SavePhase::Idle)
                    .idle_label(p.tr("Sin cambios", "No changes")),
            ),
        )
        .child(
            p.cell(
                "Dirty",
                SaveStatus::new("save-ex-dirty", t, SavePhase::Dirty)
                    .dirty_label(p.tr("Cambios sin guardar", "Unsaved changes")),
            ),
        )
        .child(
            p.cell(
                "Saving",
                SaveStatus::new("save-ex-saving", t, SavePhase::Saving)
                    .saving_label(p.tr("Guardando…", "Saving…")),
            ),
        )
        .child(p.cell(
            "Saved",
            SaveStatus::new(
                "save-ex-saved",
                t,
                SavePhase::saved_label(p.tr("Guardado · ahora", "Saved · just now")),
            ),
        ))
        .child(
            p.cell(
                "Error",
                SaveStatus::new("save-ex-error", t, SavePhase::Error(None))
                    .error_label(p.tr("Error al guardar", "Save failed"))
                    .retry_label(p.tr("Reintentar", "Retry"))
                    .on_retry(noop),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco en reintentar", "Retry focus"),
                SaveStatus::new("save-ex-focus", t, SavePhase::Error(None))
                    .error_label(p.tr("Error al guardar", "Save failed"))
                    .retry_label(p.tr("Reintentar", "Retry"))
                    .retry_id("save-retry-focus")
                    .on_retry(noop),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                SaveStatus::new("save-ex-disabled", t, SavePhase::Error(None))
                    .error_label(p.tr("Error al guardar", "Save failed"))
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
            "Paridad web (save-status): píldora tonal surface_3 con icono por fase (Icon::CheckCircle apagado en Idle, punto 8 px warning en Dirty, icono que late (opacidad .4↔1, escala 1,1, 1 s) en Saving, AnimatedCheck con pop .6→1 en Saved e Icon::Alert + botón compacto de reintento con focus::wire y press_squash en Error). Entrada suave Enter::Soft de 300 ms dirigida por changed_at y 0 frames en reposo (en Saving también 0 frames bajo movimiento reducido).",
            "Web parity (save-status): surface_3 tonal pill with per-phase icon (muted Icon::CheckCircle for Idle, 8 px warning dot for Dirty, a pulsing icon (opacity .4↔1, scale 1.1, 1 s) for Saving, an AnimatedCheck popping .6→1 for Saved, and Icon::Alert + compact retry pill with focus::wire and press_squash for Error). Soft 300 ms Enter::Soft transition driven by changed_at and 0 idle frames at rest (Saving also requests 0 frames under reduced motion).",
        )));

    p.section_page(
        p.tr(
            "Indicador compacto de autoguardado con cinco fases (Idle, Dirty, Saving, Saved, Error), botón de reintento accesible por teclado y cero frames en reposo.",
            "Compact autosave indicator with five phases (Idle, Dirty, Saving, Saved, Error), keyboard-accessible retry button, and zero idle frames.",
        ),
        vec![
            p.example(
                p.tr("Demo interactiva", "Interactive demo"),
                Some(p.tr(
                    "Cambia de fase para ver la transición suave, AnimatedCheck al guardar o el botón Reintentar en Error.",
                    "Switch phases to see the soft transition, AnimatedCheck on save, or the Retry action in Error.",
                )),
                interactive,
                Some("save-status"),
            ),
            p.example(
                p.tr("Todas las fases y estados", "All phases and states"),
                Some(p.tr(
                    "Muestra fija de cada fase, anillo de foco solo teclado en el botón reintentar y opacidad 0,38 al deshabilitar.",
                    "Static showcase of every phase, keyboard-only focus ring on the retry button, and 0.38 disabled opacity.",
                )),
                all_phases,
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
