//! drop_zone page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{DropZone, Icon};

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
    let w = 300.0_f32.min(p.width - 48.0);
    let target = |id: &'static str, label: &'static str, forced: bool, h: f32, compact: bool| {
        div()
            .relative()
            .w(px(w))
            .h(px(h))
            .rounded(px(12.0))
            .bg(c.bg)
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .child(mk_ui::icon(Icon::FolderOpen, 16.0, c.muted))
            .child(p.caption(label))
            .child(
                DropZone::new(id, t, p.tr("Soltar para adjuntar", "Drop to attach"))
                    .forced(forced)
                    .compact(compact)
                    .on_drop(|_, _, _| {}),
            )
    };
    let stage = p
        .row(24.0)
        .child(p.cell(
            p.tr(
                "Reposo · arrastra archivos del Explorador",
                "Rest · drag files from Explorer",
            ),
            target(
                "dz-rest",
                p.tr("Arrastra aquí", "Drag here"),
                false,
                120.0,
                false,
            ),
        ))
        .child(p.cell(
            p.tr("Con archivos encima (forced)", "Files over it (forced)"),
            target(
                "dz-on",
                p.tr("Arrastra aquí", "Drag here"),
                true,
                120.0,
                false,
            ),
        ))
        .child(p.cell(
            "compact(true)",
            target("dz-compact", "notes.md", true, 44.0, true),
        ));
    p.section_page(
        p.tr(
            "Destino para archivos arrastrados desde el Explorador. Es una capa absoluta que no captura el puntero: solo se pinta mientras hay archivos encima.",
            "Target for files dragged from Explorer. It is an absolute overlay that never captures the pointer: it only paints while files are over it.",
        ),
        vec![p.example(p.tr("Estados", "States"), None, stage, Some("drop-zone"))],
    )
}
