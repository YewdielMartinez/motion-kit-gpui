//! breadcrumb page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::{Breadcrumb, BreadcrumbItem, Button, Icon};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Clone, Default)]
struct BreadcrumbPageState {
    depth: usize,
    alt_route: bool,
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

    let main_items = [
        BreadcrumbItem::new(p.tr("Inicio", "Home")).icon(Icon::Home),
        BreadcrumbItem::new(p.tr("Espacio", "Workspace")).icon(Icon::Folder),
        BreadcrumbItem::new("motion-kit-gpui"),
        BreadcrumbItem::new("crates"),
        BreadcrumbItem::new("mk_ui"),
        BreadcrumbItem::new("breadcrumb.rs"),
    ];
    let alt_items = [
        BreadcrumbItem::new(p.tr("Inicio", "Home")).icon(Icon::Home),
        BreadcrumbItem::new(p.tr("Diseño", "Design")).icon(Icon::Layers),
        BreadcrumbItem::new("tokens"),
        BreadcrumbItem::new(p.tr("Paletas", "Palettes")),
        BreadcrumbItem::new(p.tr("Movimiento", "Motion")),
        BreadcrumbItem::new("reflow.rs"),
    ];
    let source = if st.alt_route {
        &alt_items
    } else {
        &main_items
    };
    let depth = if st.depth == 0 {
        3
    } else {
        st.depth.clamp(2, source.len())
    };
    let active_items: Vec<BreadcrumbItem> = source[..depth].to_vec();

    let this_sel = p.this.clone();
    let basic = Breadcrumb::new("bc-basic", t, active_items).on_select(move |ix, _, cx| {
        this_sel.update(cx, |g, cx| {
            let s = g.state::<BreadcrumbPageState>();
            s.depth = (ix + 1).max(2);
            s.last_clicked = Some(ix);
            cx.notify();
        });
    });

    let this_deepen = p.this.clone();
    let this_route = p.this.clone();
    let this_reset = p.this.clone();
    let dynamic_controls = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap(px(8.0))
        .child(
            Button::tonal("bc-btn-deepen", t, p.tr("Profundizar", "Deepen"))
                .disabled(depth >= source.len())
                .on_click(move |_, _, cx| {
                    this_deepen.update(cx, |g, cx| {
                        let s = g.state::<BreadcrumbPageState>();
                        let cur = if s.depth == 0 { 3 } else { s.depth };
                        s.depth = (cur + 1).min(6);
                        cx.notify();
                    });
                }),
        )
        .child(
            Button::secondary("bc-btn-route", t, p.tr("Cambiar ruta", "Switch route")).on_click(
                move |_, _, cx| {
                    this_route.update(cx, |g, cx| {
                        let s = g.state::<BreadcrumbPageState>();
                        s.alt_route = !s.alt_route;
                        if s.depth == 0 {
                            s.depth = 4;
                        }
                        cx.notify();
                    });
                },
            ),
        )
        .child(
            Button::ghost("bc-btn-reset", t, p.tr("Restablecer", "Reset")).on_click(
                move |_, _, cx| {
                    this_reset.update(cx, |g, cx| {
                        let s = g.state::<BreadcrumbPageState>();
                        s.depth = 3;
                        s.alt_route = false;
                        s.last_clicked = None;
                        cx.notify();
                    });
                },
            ),
        );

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

    let this_refold = p.this.clone();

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
            "Ruta de navegación jerárquica con FLIP Reflow (620 ms, Ease::Ratio(0.52)). Los enlaces subrayan desde la izquierda en 250 ms (ease::WIPE); la página actual es semibold estática; los niveles intermedios se pliegan en \"…\" y se despliegan desde la izquierda (-12 px).",
            "Hierarchical path navigation with FLIP Reflow (620 ms, Ease::Ratio(0.52)). Links underline from the left in 250 ms (ease::WIPE); the current page is static semibold; middle levels fold into \"…\" and expand in place from the left (-12 px).",
        ),
        vec![
            p.example(
                p.tr("Ruta interactiva y Reflow en vivo", "Interactive path & live Reflow"),
                Some(p.tr(
                    "Profundiza o cambia la ruta para ver el prefijo compartido deslizarse y los niveles nuevos entrar desde la derecha (+12 px).",
                    "Deepen or switch route to watch shared prefix segments glide while new ones slide in from the right (+12 px).",
                )),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(dynamic_controls)
                    .child(basic)
                    .when_some(st.last_clicked, |d, ix| {
                        d.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(c.muted)
                                .child(format!(
                                    "{}: #{ix}",
                                    p.tr("Último nivel activado", "Last activated level")
                                )),
                        )
                    }),
                None,
            ),
            p.example(
                p.tr("Plegado intermedio (max_visible = 4)", "Middle collapse (max_visible = 4)"),
                Some(p.tr(
                    "Pulsa \"…\" para desplegar los niveles ocultos desde la izquierda mientras el final se desliza con FLIP.",
                    "Click \"…\" to reveal hidden middle levels from the left while the tail glides with FLIP.",
                )),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(div().flex().child(collapsed))
                    .when(st.expanded, |d| {
                        d.child(
                            div().flex().child(
                                Button::ghost(
                                    "bc-btn-refold",
                                    t,
                                    p.tr("Volver a plegar", "Fold again"),
                                )
                                .on_click(move |_, _, cx| {
                                    this_refold.update(cx, |g, cx| {
                                        g.state::<BreadcrumbPageState>().expanded = false;
                                        cx.notify();
                                    });
                                }),
                            ),
                        )
                    }),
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
