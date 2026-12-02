//! breadcrumb page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{Breadcrumb, BreadcrumbItem, Icon};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Clone, Default)]
struct BreadcrumbPageState {
    depth: usize,
    last_clicked: Option<usize>,
    expanded: bool,
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let st = g.state::<BreadcrumbPageState>().clone();

    let all_items = [
        BreadcrumbItem::new(p.tr("Inicio", "Home")).icon(Icon::Home),
        BreadcrumbItem::new(p.tr("Espacio", "Workspace")).icon(Icon::Folder),
        BreadcrumbItem::new("motion-kit-gpui"),
        BreadcrumbItem::new("crates"),
        BreadcrumbItem::new("mk_ui"),
        BreadcrumbItem::new("breadcrumb.rs"),
    ];
    let depth = st.depth.clamp(3, all_items.len());
    let active_items: Vec<BreadcrumbItem> = all_items[..depth].to_vec();

    let this_sel = p.this.clone();
    let basic = Breadcrumb::new("bc-basic", t, active_items).on_select(move |ix, _, cx| {
        this_sel.update(cx, |g, cx| {
            let s = g.state::<BreadcrumbPageState>();
            s.depth = (ix + 1).max(3);
            s.last_clicked = Some(ix);
            cx.notify();
        });
    });

    let this_exp = p.this.clone();
    let this_col_sel = p.this.clone();
    let collapsed = Breadcrumb::new(
        "bc-collapsed",
        t,
        vec![
            BreadcrumbItem::new(p.tr("Raíz", "Root")).icon(Icon::Home),
            BreadcrumbItem::new("packages"),
            BreadcrumbItem::new("motion-kit"),
            BreadcrumbItem::new("components"),
            BreadcrumbItem::new("breadcrumb"),
            BreadcrumbItem::new("engine.ts"),
        ],
    )
    .max_visible(if st.expanded { usize::MAX } else { 4 })
    .on_select(move |ix, _, cx| {
        this_col_sel.update(cx, |g, cx| {
            g.state::<BreadcrumbPageState>().last_clicked = Some(ix);
            cx.notify();
        });
    })
    .on_expand(move |_, cx| {
        this_exp.update(cx, |g, cx| {
            g.state::<BreadcrumbPageState>().expanded = true;
            cx.notify();
        });
    });

    let responsive = div()
        .w_full()
        .max_w(px(360.0))
        .p(px(12.0))
        .rounded(px(10.0))
        .bg(c.surface_1)
        .child(
            Breadcrumb::new(
                "bc-responsive",
                t,
                vec![
                    BreadcrumbItem::new(p.tr("Inicio", "Home")).icon(Icon::Home),
                    BreadcrumbItem::new("src"),
                    BreadcrumbItem::new("components"),
                    BreadcrumbItem::new("navigation"),
                    BreadcrumbItem::new("Breadcrumb"),
                ],
            )
            .responsive_collapse(true)
            .on_select(|_, _, _| {}),
        );

    let states = p
        .row(24.0)
        .child(
            p.cell(
                p.tr("Reposo", "Rest"),
                Breadcrumb::new(
                    "bc-rest",
                    t,
                    vec![
                        BreadcrumbItem::new(p.tr("Inicio", "Home")),
                        BreadcrumbItem::new(p.tr("Ajustes", "Settings")),
                        BreadcrumbItem::new(p.tr("Tema", "Theme")),
                    ],
                )
                .on_select(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado (segmento 1)", "Keyboard focus (segment 1)"),
                Breadcrumb::new(
                    "bc-focus",
                    t,
                    vec![
                        BreadcrumbItem::new(p.tr("Inicio", "Home")),
                        BreadcrumbItem::new(p.tr("Componentes", "Components")),
                        BreadcrumbItem::new("Breadcrumb"),
                    ],
                )
                .on_select(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Segmento deshabilitado", "Disabled segment"),
                Breadcrumb::new(
                    "bc-disabled",
                    t,
                    vec![
                        BreadcrumbItem::new(p.tr("Inicio", "Home")),
                        BreadcrumbItem::new(p.tr("Privado", "Private")).disabled(true),
                        BreadcrumbItem::new(p.tr("Detalle", "Detail")),
                    ],
                )
                .on_select(|_, _, _| {}),
            ),
        );

    p.section_page(
        p.tr(
            "Ruta de navegación jerárquica. Los niveles anteriores son enlaces con hover y foco; la página actual (último elemento) es estática; los niveles intermedios se pliegan en \"…\" con max_visible o responsive_collapse.",
            "Hierarchical path navigation. Preceding levels are interactive links with hover and focus; the current page (last item) is static; middle levels fold into \"…\" via max_visible or responsive_collapse.",
        ),
        vec![
            p.example(
                p.tr("Ruta interactiva", "Interactive path"),
                None,
                div().flex().flex_col().gap(px(8.0)).child(basic).when_some(
                    st.last_clicked,
                    |d, ix| {
                        d.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(c.muted)
                                .child(format!(
                                    "{}: #{ix}",
                                    p.tr("Último nivel activado", "Last activated level")
                                )),
                        )
                    },
                ),
                None,
            ),
            p.example(
                p.tr("Plegado intermedio (max_visible = 4)", "Middle collapse (max_visible = 4)"),
                Some(p.tr(
                    "Pulsa \"…\" para desplegar los niveles ocultos en su sitio.",
                    "Click \"…\" to reveal the collapsed middle levels in place.",
                )),
                div().flex().child(collapsed),
                Some("breadcrumb"),
            ),
            p.example(
                p.tr("Colapso responsivo (MeasuredWidth)", "Responsive collapse (MeasuredWidth)"),
                None,
                responsive,
                None,
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}
