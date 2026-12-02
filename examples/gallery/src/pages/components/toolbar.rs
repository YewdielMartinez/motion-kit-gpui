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
            ToolbarItem::new("files", "").icon(Icon::Files),
            ToolbarItem::new("git", "").icon(Icon::GitBranch),
            ToolbarItem::new("term", "").icon(Icon::Terminal),
            ToolbarItem::new("settings", "").icon(Icon::Settings),
        ],
        st.icons,
    )
    .compact(true)
    .changed_at(st.icons_at)
    .on_change(set_tool(&p.this, |s, ix, at| {
        s.icons = ix;
        s.icons_at = Some(at);
    }));

    let vertical = Toolbar::new(
        "tb-vert",
        t,
        vec![
            ToolbarItem::new("files", p.tr("Archivos", "Files")).icon(Icon::Files),
            ToolbarItem::new("search", p.tr("Buscar", "Search")).icon(Icon::Search),
            ToolbarItem::new("history", p.tr("Historial", "History")).icon(Icon::History),
        ],
        st.vert,
    )
    .orientation(ToolbarOrientation::Vertical)
    .changed_at(st.vert_at)
    .on_change(set_tool(&p.this, |s, ix, at| {
        s.vert = ix;
        s.vert_at = Some(at);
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
            "Barra de herramientas cápsula (surface_2) con píldora elástica tipo slime (420 ms, retardo de 80 ms en el borde trasero, ease::SWATCH). Soporta orientación horizontal/vertical, compacto, press_squash y navegación por flechas / Home / End.",
            "Capsule toolbar (surface_2) with an elastic slime pill (420 ms, 80 ms trailing-edge lag, ease::SWATCH). Supports horizontal/vertical orientation, compact mode, press_squash and arrow / Home / End keyboard navigation.",
        ),
        vec![
            p.example(
                p.tr("Horizontal con etiquetas", "Horizontal with labels"),
                None,
                div().flex().child(horiz),
                Some("toolbar"),
            ),
            p.example(
                p.tr("Solo iconos (compact) y vertical", "Icon-only (compact) & vertical"),
                None,
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(24.0))
                    .child(icons_only)
                    .child(vertical),
                None,
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}
