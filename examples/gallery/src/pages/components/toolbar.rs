//! toolbar page.

use std::time::Instant;

use gpui::{AnyElement, App, Context, Entity, Window, div, prelude::*, px};
use mk_ui::{Icon, Toolbar, ToolbarItem, ToolbarOrientation, motion};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Clone, Copy, Default)]
struct ToolbarPageState {
    horiz: usize,
    horiz_at: Option<Instant>,
    icons: usize,
    icons_at: Option<Instant>,
    vert: usize,
    vert_at: Option<Instant>,
}

fn set_tool(
    this: &Entity<Gallery>,
    f: impl Fn(&mut ToolbarPageState, usize, Instant) + 'static,
) -> impl Fn(usize, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |ix, _, cx| {
        this.update(cx, |g, cx| {
            f(g.state::<ToolbarPageState>(), ix, motion::now());
            cx.notify();
        });
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let st = *g.state::<ToolbarPageState>();

    let horiz = Toolbar::new(
        "tb-horiz",
        t,
        vec![
            ToolbarItem::new("edit", p.tr("Editar", "Edit")).icon(Icon::Edit),
            ToolbarItem::new("find", p.tr("Buscar", "Find")).icon(Icon::Search),
            ToolbarItem::new("layers", p.tr("Capas", "Layers")).icon(Icon::Layers),
            ToolbarItem::new("tune", p.tr("Ajustes", "Tune")).icon(Icon::Tune),
        ],
        st.horiz,
    )
    .changed_at(st.horiz_at)
    .on_change(set_tool(&p.this, |s, ix, at| {
        s.horiz = ix;
        s.horiz_at = Some(at);
    }));

    let icons_only = Toolbar::new(
        "tb-icons",
        t,
        vec![
            ToolbarItem::new("files", p.tr("Archivos", "Files")).icon(Icon::Files),
            ToolbarItem::new("git", p.tr("Ramas", "Branches")).icon(Icon::GitBranch),
            ToolbarItem::new("term", p.tr("Terminal", "Terminal")).icon(Icon::Terminal),
            ToolbarItem::new("settings", p.tr("Ajustes", "Settings")).icon(Icon::Settings),
        ],
        st.icons,
    )
    .compact(true)
    .changed_at(st.icons_at)
    .on_change(set_tool(&p.this, |s, ix, at| {
        s.icons = ix;
        s.icons_at = Some(at);
    }));

    let labeled = Toolbar::new(
        "tb-vert",
        t,
        vec![
            ToolbarItem::new("files", p.tr("Archivos", "Files")).icon(Icon::Files),
            ToolbarItem::new("search", p.tr("Buscar", "Search")).icon(Icon::Search),
            ToolbarItem::new("history", p.tr("Historial", "History")).icon(Icon::History),
        ],
        st.vert,
    )
    .show_labels(true)
    .orientation(ToolbarOrientation::Vertical)
    .changed_at(st.vert_at)
    .on_change(set_tool(&p.this, |s, ix, at| {
        s.vert = ix;
        s.vert_at = Some(at);
    }));

    let vertical_rail = Toolbar::new(
        "tb-rail-vert",
        t,
        vec![
            ToolbarItem::new("edit", p.tr("Editar", "Edit")).icon(Icon::Edit),
            ToolbarItem::new("find", p.tr("Buscar", "Find")).icon(Icon::Search),
            ToolbarItem::new("layers", p.tr("Capas", "Layers")).icon(Icon::Layers),
            ToolbarItem::new("tune", p.tr("Ajustes", "Tune")).icon(Icon::Tune),
        ],
        st.horiz,
    )
    .orientation(ToolbarOrientation::Vertical)
    .changed_at(st.horiz_at)
    .on_change(set_tool(&p.this, |s, ix, at| {
        s.horiz = ix;
        s.horiz_at = Some(at);
    }));

    let states = p
        .row(24.0)
        .child(
            p.cell(
                p.tr("Reposo", "Rest"),
                Toolbar::new(
                    "tb-rest",
                    t,
                    vec![
                        ToolbarItem::new("a", "A"),
                        ToolbarItem::new("b", "B"),
                        ToolbarItem::new("c", "C"),
                    ],
                    0,
                )
                .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado (ítem 2)", "Keyboard focus (item 2)"),
                Toolbar::new(
                    "tb-focus",
                    t,
                    vec![
                        ToolbarItem::new("a", "A"),
                        ToolbarItem::new("b", "B"),
                        ToolbarItem::new("c", "C"),
                    ],
                    1,
                )
                .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                "compact(true)",
                Toolbar::new(
                    "tb-compact",
                    t,
                    vec![
                        ToolbarItem::new("a", "A"),
                        ToolbarItem::new("b", "B"),
                        ToolbarItem::new("c", "C").disabled(true),
                    ],
                    0,
                )
                .compact(true)
                .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Deshabilitado", "Disabled"),
                Toolbar::new(
                    "tb-disabled",
                    t,
                    vec![
                        ToolbarItem::new("a", "A"),
                        ToolbarItem::new("b", "B"),
                        ToolbarItem::new("c", "C"),
                    ],
                    0,
                )
                .disabled(true)
                .on_change(|_, _, _| {}),
            ),
        );

    p.section_page(
        p.tr(
            "Barra de herramientas de cápsula invertida (color-mix text 86% / bg) con gota slime elástica en 3 fases (680 ms: avance delantero en 200 ms, compresión transversal a 0.84, arrastre SWATCH desde 160 ms y rebote elástico), squish al pulsar la herramienta activa, zoom 1.1x en iconos y píldora tooltip deslizante.",
            "Inverted capsule toolbar (color-mix text 86% / bg) with a 3-stage elastic slime blob (680 ms: 200 ms leading advance + 0.84 cross squeeze, 160 ms delayed SWATCH trail, elastic relax), re-click squish, 1.1x icon hover zoom, and a gliding tooltip pill.",
        ),
        vec![
            p.example(
                p.tr("Raíl icónico (vertical y horizontal con tooltip)", "Iconic rail (vertical & horizontal with gliding tip)"),
                None,
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(28.0))
                    .child(vertical_rail)
                    .child(horiz),
                Some("toolbar"),
            ),
            p.example(
                p.tr("Compacto e inline (show_labels)", "Compact & inline labels (show_labels)"),
                None,
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(24.0))
                    .child(icons_only)
                    .child(labeled),
                None,
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}
