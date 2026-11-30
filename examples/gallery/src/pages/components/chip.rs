//! chip page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{Chip, GhostButton, Icon};

use super::noop;
use crate::app::Gallery;
use crate::pages::P;

const DEFAULT_TAGS: [&str; 4] = ["rust", "gpui", "motion-kit", "windows"];

pub struct ChipDemoState {
    pub filters: [bool; 3],
    pub tags: Vec<&'static str>,
}

impl Default for ChipDemoState {
    fn default() -> Self {
        Self {
            filters: [true, false, false],
            tags: DEFAULT_TAGS.to_vec(),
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
    let filters = state.filters;
    let tags = state.tags.clone();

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

    let input_row = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .children(tags.iter().map(|&tag| {
            Chip::input(format!("chip-in-{tag}"), t, tag).on_remove({
                let this = p.this.clone();
                move |_, _, cx| {
                    this.update(cx, |g, cx| {
                        g.state::<ChipDemoState>().tags.retain(|&x| x != tag);
                        cx.notify();
                    });
                }
            })
        }))
        .when(tags.len() < DEFAULT_TAGS.len(), |d| {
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
            "Cápsula compacta en tres roles: Assist (acción rápida), Filter (selección con accent_soft y check) e Input (etiqueta con botón circular para quitar). Pulsa cualquiera para ver el squash físico.",
            "Compact capsule in three roles: Assist (quick action), Filter (accent_soft selection with check mark), and Input (tag with circular remove button). Click any chip to see its press_squash response.",
        ),
        vec![
            p.example(
                p.tr("Tipos: Assist, Filter e Input", "Kinds: Assist, Filter, and Input"),
                Some(p.tr(
                    "Los filtros cambian de estado y las etiquetas Input se pueden quitar y restaurar.",
                    "Filter chips toggle selection and Input chips can be removed and restored.",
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
