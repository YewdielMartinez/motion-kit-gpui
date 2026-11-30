//! icon_button page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{Icon, IconButton, Rotation};

use super::{click, noop};
use crate::app::Gallery;
use crate::pages::P;

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let icons = [
        Icon::Terminal,
        Icon::Files,
        Icon::GitBranch,
        Icon::Agents,
        Icon::History,
        Icon::Settings,
    ];
    let tips = [
        "Terminal",
        "Archivos",
        "Git",
        "Agentes",
        "Historial",
        "Ajustes",
    ];
    let tips_en = ["Terminal", "Files", "Git", "Agents", "History", "Settings"];
    let rail = div()
        .flex()
        .flex_row()
        .gap(px(4.0))
        .p(px(6.0))
        .rounded(px(14.0))
        .bg(t.colors.bg)
        .children(icons.into_iter().enumerate().map(|(ix, ic)| {
            IconButton::new(format!("ib-rail-{ix}"), t, ic)
                .active(g.demo.rail == ix)
                .tooltip(p.l.t(tips[ix], tips_en[ix]))
                .on_click(click(&p.this, move |d| d.rail = ix))
        }));
    let variants = p
        .row(24.0)
        .child(p.cell(
            p.tr("Reposo", "Rest"),
            IconButton::new("ib-rest", t, Icon::Search).on_click(noop),
        ))
        .child(
            p.cell(
                p.tr("Activo", "Active"),
                IconButton::new("ib-on", t, Icon::Search)
                    .active(true)
                    .on_click(noop),
            ),
        )
        .child(p.cell(
            p.tr("Foco de teclado", "Keyboard focus"),
            IconButton::new("ib-focus", t, Icon::Search).on_click(noop),
        ))
        .child(p.cell(
            p.tr("Deshabilitado", "Disabled"),
            IconButton::new("ib-off", t, Icon::Search).disabled(true),
        ))
        .child(
            p.cell(
                "size(28) · emphasize",
                IconButton::new("ib-add", t, Icon::Plus)
                    .size(28.0)
                    .emphasize_on_hover(true)
                    .on_click(noop),
            ),
        )
        .child(
            p.cell(
                "glass(true)",
                IconButton::new("ib-glass", t, Icon::Layout)
                    .glass(true)
                    .on_click(noop),
            ),
        );
    let rot = p.row(8.0).children(
        [
            ("ib-r0", Icon::ChevronDown, Rotation::None, "None"),
            ("ib-r1", Icon::ChevronDown, Rotation::Deg180, "Deg180"),
            ("ib-r2", Icon::ChevronRight, Rotation::None, "None"),
            ("ib-r3", Icon::ChevronRight, Rotation::Deg180, "Deg180"),
        ]
        .into_iter()
        .map(|(id, ic, r, label)| {
            p.cell(label, IconButton::new(id, t, ic).rotate(r).on_click(noop))
        }),
    );
    p.section_page(
        p.tr(
            "Botón circular de icono para rieles y barras de herramientas: 36 px por defecto, selección en accent_soft, capa de estado Material, press_squash y tooltip opcional.",
            "Circular icon button for rails and toolbars: 36 px default, accent_soft active fill, Material state layers, press_squash, and an optional tooltip.",
        ),
        vec![
            p.example(p.tr("Riel", "Rail"), Some(p.tr("Haz clic para mover el activo.", "Click to move the active one.")), div().flex().child(rail), Some("icon-button")),
            p.example(p.tr("Variantes y estados", "Variants and states"), None, variants, None),
            p.example(
                p.tr("Rotación", "Rotation"),
                Some(p.tr("Los chevrons hacia arriba e izquierda se derivan rotando en código, sin SVG extra.", "Up and left chevrons are derived by rotating in code, no extra SVG.")),
                rot,
                None,
            ),
        ],
    )
}
