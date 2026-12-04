//! loading_button page.

use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{ButtonSize, ButtonVariant, LoadingButton, LoadingState, SegmentedControl};

use super::noop;
use crate::app::Gallery;
use crate::pages::P;

pub struct LoadingButtonPageState {
    state: LoadingState,
    changed_at: Option<Instant>,
    outcome_ix: usize,
    seq: u64,
}

impl Default for LoadingButtonPageState {
    fn default() -> Self {
        Self {
            state: LoadingState::Idle,
            changed_at: None,
            outcome_ix: 0,
            seq: 0,
        }
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let (state, changed_at, outcome_ix) = {
        let st = g.state::<LoadingButtonPageState>();
        (st.state, st.changed_at, st.outcome_ix)
    };

    let this_live = p.this.clone();
    let live_btn = LoadingButton::new("lb-live", t, p.tr("Guardar cambios", "Save changes"))
        .state(state)
        .state_changed_at(changed_at)
        .loading_label(p.tr("Guardando…", "Saving…"))
        .success_label(p.tr("Guardado", "Saved"))
        .error_label(p.tr("Error al guardar", "Save failed"))
        .on_click(move |_, _, cx| {
            this_live.update(cx, |g, cx| {
                let st = g.state::<LoadingButtonPageState>();
                if st.state == LoadingState::Loading {
                    return;
                }
                st.seq = st.seq.wrapping_add(1);
                let seq = st.seq;
                let will_succeed = st.outcome_ix == 0;
                st.state = LoadingState::Loading;
                st.changed_at = Some(mk_ui::motion::now());
                cx.notify();

                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(1100))
                        .await;
                    let ok = this.update(cx, |g, cx| {
                        let st = g.state::<LoadingButtonPageState>();
                        if st.seq != seq {
                            return false;
                        }
                        st.state = if will_succeed {
                            LoadingState::Success
                        } else {
                            LoadingState::Error
                        };
                        st.changed_at = Some(mk_ui::motion::now());
                        cx.notify();
                        true
                    });
                    if ok.unwrap_or(false) {
                        cx.background_executor()
                            .timer(Duration::from_millis(1800))
                            .await;
                        let _ = this.update(cx, |g, cx| {
                            let st = g.state::<LoadingButtonPageState>();
                            if st.seq == seq {
                                st.state = LoadingState::Idle;
                                st.changed_at = Some(mk_ui::motion::now());
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            });
        });

    let this_outcome = p.this.clone();
    let outcome_picker = SegmentedControl::new(
        "lb-outcome",
        t,
        [p.tr("Éxito", "Success"), p.tr("Error", "Error")],
    )
    .compact(true)
    .selected(outcome_ix)
    .on_change(move |ix, _, cx| {
        this_outcome.update(cx, |g, cx| {
            g.state::<LoadingButtonPageState>().outcome_ix = ix;
            cx.notify();
        });
    });

    let interactive = p
        .row(24.0)
        .items_center()
        .child(p.cell(p.tr("Clic para ejecutar", "Click to run"), live_btn))
        .child(p.cell(
            p.tr("Resultado simulado", "Simulated outcome"),
            outcome_picker,
        ));

    let states = p
        .row(24.0)
        .child(
            p.cell(
                "Idle",
                LoadingButton::new("lb-idle", t, p.tr("Guardar", "Save"))
                    .state(LoadingState::Idle)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                "Loading",
                LoadingButton::new("lb-loading", t, p.tr("Guardar", "Save"))
                    .state(LoadingState::Loading)
                    .loading_label(p.tr("Guardando…", "Saving…")),
            ),
        )
        .child(
            p.cell(
                "Success",
                LoadingButton::new("lb-success", t, p.tr("Guardar", "Save"))
                    .state(LoadingState::Success)
                    .success_label(p.tr("Listo", "Done")),
            ),
        )
        .child(
            p.cell(
                "Error",
                LoadingButton::new("lb-error", t, p.tr("Guardar", "Save"))
                    .state(LoadingState::Error)
                    .error_label(p.tr("Error", "Error"))
                    .on_click(noop),
            ),
        )
        .child(p.cell(
            p.tr("Foco de teclado", "Keyboard focus"),
            LoadingButton::new("lb-focus", t, p.tr("Guardar", "Save")).on_click(noop),
        ))
        .child(p.cell(
            p.tr("Deshabilitado", "Disabled"),
            LoadingButton::new("lb-off", t, p.tr("Guardar", "Save")).disabled(true),
        ));

    let variants = p
        .row(24.0)
        .child(
            p.cell(
                "Primary",
                LoadingButton::new("lb-var-pri", t, "Primary")
                    .variant(ButtonVariant::Primary)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                "Secondary",
                LoadingButton::new("lb-var-sec", t, "Secondary")
                    .variant(ButtonVariant::Secondary)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                "Tonal",
                LoadingButton::new("lb-var-ton", t, "Tonal")
                    .variant(ButtonVariant::Tonal)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                "Outlined",
                LoadingButton::new("lb-var-out", t, "Outlined")
                    .variant(ButtonVariant::Outlined)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                "Text",
                LoadingButton::new("lb-var-txt", t, "Text")
                    .variant(ButtonVariant::Text)
                    .on_click(noop),
            ),
        );

    let sizes = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_end()
        .gap(px(24.0))
        .child(
            p.cell(
                "Sm · 28 px",
                LoadingButton::new("lb-sm", t, "Compact")
                    .size(ButtonSize::Sm)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                "Md · 32 px",
                LoadingButton::new("lb-md", t, "Standard")
                    .size(ButtonSize::Md)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                "Lg · 40 px",
                LoadingButton::new("lb-lg", t, "Large")
                    .size(ButtonSize::Lg)
                    .on_click(noop),
            ),
        );

    let parity = p.caption(p.tr(
        "Paridad web: compacto por defecto (solo icono al trabajar). En Loading gira un anillo (0.8 s) y bloquea clics/Enter/Espacio sin atenuar; el icono entra con escala .6 → 1 (300 ms POP); en Success pasa a #1F9D5B con la marca trazada (350 ms WIPE tras 50 ms); en Error pasa a error con la cruz trazada y una sacudida de ±4 px en 500 ms; el ancho se desliza en 400 ms (SWATCH), los colores en 250 ms y on_reset vuelve a Idle a los 1800 ms (0 frames en reposo y bajo movimiento reducido).",
        "Web parity: compact by default (icon only while working). Loading spins a ring (0.8 s) and blocks click/Enter/Space without dimming; the icon pops in from .6 (300 ms POP); Success turns #1F9D5B with a self-drawing check (350 ms WIPE after 50 ms); Error turns error with a drawn cross and a ±4 px, 500 ms shake; the width glides in 400 ms (SWATCH), colours fade in 250 ms and on_reset returns to Idle after 1800 ms (0 frames at rest and under reduced motion).",
    ));

    p.section_page(
        p.tr(
            "Botón para acciones asíncronas con cuatro estados (Idle, Loading, Success, Error), transición suave de ancho, AnimatedCheck y sacudida de error.",
            "Async action button with four states (Idle, Loading, Success, Error), smooth width easing, AnimatedCheck, and error shake.",
        ),
        vec![
            p.example(
                p.tr("Demo interactiva", "Interactive demo"),
                Some(p.tr(
                    "Haz clic para simular Idle → Loading → Success/Error y reversión automática a los 1.8 s.",
                    "Click to simulate Idle → Loading → Success/Error with automatic reset after 1.8 s.",
                )),
                interactive,
                Some("loading-button"),
            ),
            p.example(
                p.tr("Estados", "States"),
                Some(p.tr(
                    "Los cuatro estados fijos, más foco de teclado forzado y deshabilitado (0.38).",
                    "All four static states, plus forced keyboard focus ring and disabled (0.38).",
                )),
                states,
                None,
            ),
            p.example(p.tr("Variantes", "Variants"), None, variants, None),
            p.example(p.tr("Tamaños", "Sizes"), None, sizes, None),
            p.example(p.tr("Nota de paridad", "Parity note"), None, parity, None),
        ],
    )
}
