//! chip page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{Chip, ChipMotion, GhostButton, Icon};

use super::noop;
use crate::app::Gallery;
use crate::pages::P;

const DEFAULT_TAGS: [&str; 4] = ["rust", "gpui", "motion-kit", "windows"];
const EXTRA_TAGS: [&str; 2] = ["desktop", "accessible"];

pub struct ChipDemoState {
    pub filters: [bool; 3],
    pub tags: Vec<&'static str>,
    pub motion: ChipMotion,
}

impl Default for ChipDemoState {
    fn default() -> Self {
        Self {
            filters: [true, false, false],
            tags: DEFAULT_TAGS.to_vec(),
            motion: ChipMotion::new(),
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
    let state = g.state::<ChipDemoState>();
    state.motion.begin_frame();
    // Drop the chips whose departure finished on the previous frame; the rest keep reflowing.
    let finished: Vec<&'static str> = state
        .tags
        .iter()
        .copied()
        .filter(|tag| state.motion.leave_done(tag))
        .collect();
    for tag in finished {
        state.tags.retain(|&x| x != tag);
        state.motion.clear_leave(tag);
    }
    let filters = state.filters;
    let tags = state.tags.clone();
    let motion = state.motion.clone();
    let needs_reset = tags.as_slice() != DEFAULT_TAGS.as_slice();

    let assist = p
        .row(8.0)
        .child(
            Chip::new("chip-assist-format", t, p.tr("Formatear", "Format"))
                .icon(Icon::Edit)
                .tooltip(p.tr("Formatear código", "Format code"))
                .on_click(noop),
        )
        .child(
            Chip::new("chip-assist-run", t, p.tr("Ejecutar tests", "Run tests"))
                .icon(Icon::Terminal)
                .on_click(noop),
        );

    let filter_labels = [
        p.tr("Errores", "Errors"),
        p.tr("Activos", "Active"),
        p.tr("Recientes", "Recent"),
    ];
    let filter_row = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .children(filter_labels.into_iter().enumerate().map(|(ix, label)| {
            Chip::filter(format!("chip-filter-{ix}"), t, label, filters[ix]).on_toggle({
                let this = p.this.clone();
                move |next, _, cx| {
                    this.update(cx, |g, cx| {
                        g.state::<ChipDemoState>().filters[ix] = next;
                        cx.notify();
                    });
                }
            })
        }));

    let input_chips = tags.iter().enumerate().map(|(ix, &tag)| {
        let scale = motion.exit_scale(tag).unwrap_or(1.0);
        let chip = Chip::input(format!("chip-in-{tag}"), t, tag)
            .scale(scale)
            .on_remove({
                let this = p.this.clone();
                move |_, _, cx| {
                    this.update(cx, |g, cx| {
                        g.state::<ChipDemoState>().motion.begin_leave(tag);
                        cx.notify();
                    });
                }
            });
        motion.item(tag, ix, chip)
    });
    let input_row = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .children(input_chips)
        .when(tags.len() < DEFAULT_TAGS.len() + EXTRA_TAGS.len(), |d| {
            let this = p.this.clone();
            d.child(
                GhostButton::new("chip-add", t, p.tr("Añadir etiqueta", "Add tag"))
                    .icon(Icon::Plus)
                    .on_click(move |_, _, cx| {
                        this.update(cx, |g, cx| {
                            let state = g.state::<ChipDemoState>();
                            if let Some(next) = EXTRA_TAGS
                                .iter()
                                .copied()
                                .find(|tag| !state.tags.contains(tag))
                            {
                                state.tags.push(next);
                            }
                            cx.notify();
                        });
                    }),
            )
        })
        .when(needs_reset, |d| {
            let this = p.this.clone();
            d.child(
                GhostButton::new("chip-reset", t, p.tr("Restaurar", "Reset"))
                    .icon(Icon::Update)
                    .on_click(move |_, _, cx| {
                        this.update(cx, |g, cx| {
                            g.state::<ChipDemoState>().tags = DEFAULT_TAGS.to_vec();
                            cx.notify();
                        });
                    }),
            )
        });
    let input_row = motion.container(input_row).into_any_element();

    let variants = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(p.caption("Assist"))
                .child(assist),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(p.caption("Filter"))
                .child(filter_row),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(p.caption("Input"))
                .child(input_row),
        );

    let states = p
        .row(24.0)
        .child(p.cell(
            p.tr("Reposo", "Rest"),
            Chip::new("chip-rest", t, "Assist").on_click(noop),
        ))
        .child(p.cell(
            p.tr("Seleccionado", "Selected"),
            Chip::filter("chip-on", t, p.tr("Activo", "Active"), true).on_toggle(|_, _, _| {}),
        ))
        .child(
            p.cell(
                p.tr("Compacto (24 px)", "Compact (24 px)"),
                Chip::new("chip-compact", t, "main")
                    .compact(true)
                    .icon(Icon::GitBranch)
                    .on_click(noop),
            ),
        )
        .child(p.cell(
            p.tr("Foco de teclado", "Keyboard focus"),
            Chip::new("chip-focus", t, "Focus").on_click(noop),
        ))
        .child(p.cell(
            p.tr("Deshabilitado", "Disabled"),
            Chip::new("chip-off", t, p.tr("Bloqueado", "Locked")).disabled(true),
        ));

    p.section_page(
        p.tr(
            "Assist y Filter son las cápsulas de 32 px del web; Input es la etiqueta de 28 px de TagInput y MultiSelect (accent_soft, radio 8). Añade y quita etiquetas para ver la entrada pop, el FLIP de las que quedan y la salida a escala 0.8.",
            "Assist and Filter are the web's 32 px capsules; Input is the 28 px tag of TagInput and MultiSelect (accent_soft, 8 px radius). Add and remove tags to see the pop entrance, the FLIP of the survivors and the 0.8-scale departure.",
        ),
        vec![
            p.example(
                p.tr("Tipos: Assist, Filter e Input", "Kinds: Assist, Filter, and Input"),
                Some(p.tr(
                    "Los filtros cambian de estado; las etiquetas Input entran con pop, se recolocan con FLIP y salen fundiéndose.",
                    "Filter chips toggle selection; Input chips pop in, reflow with FLIP and fold away when removed.",
                )),
                variants,
                Some("chip"),
            ),
            p.example(
                p.tr("Estados y densidad", "States and density"),
                None,
                states,
                None,
            ),
        ],
    )
}
