//! drilldown-menu page.

use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::{DrilldownItem, DrilldownMenu, Pill};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
struct DrilldownPageState {
    path: Vec<SharedString>,
    status: Option<SharedString>,
    deep_path: Vec<SharedString>,
    deep_status: Option<SharedString>,
}

fn items(p: &P) -> Vec<DrilldownItem> {
    vec![
        DrilldownItem::new("project", p.tr("Proyecto", "Project"))
            .description(p.tr(
                "Compartir, exportar y organizar",
                "Share, export and organise",
            ))
            .children([
                DrilldownItem::new("share", p.tr("Compartir", "Share"))
                    .description(p.tr(
                        "Elige cómo invitar a tu equipo",
                        "Choose how to invite your team",
                    ))
                    .children([
                        DrilldownItem::new("link", p.tr("Copiar enlace", "Copy link")).description(
                            p.tr(
                                "Acceso de lectura al proyecto",
                                "Read-only access to the project",
                            ),
                        ),
                        DrilldownItem::new("invite", p.tr("Invitar por correo", "Invite by email"))
                            .description(p.tr(
                                "Envía una invitación al equipo",
                                "Send an invitation to the team",
                            )),
                        DrilldownItem::new(
                            "public",
                            p.tr("Publicar en la web", "Publish to the web"),
                        )
                        .description(p.tr("Disponible en el plan Pro", "Available on the Pro plan"))
                        .disabled(true),
                    ]),
                DrilldownItem::new("export", p.tr("Exportar", "Export")).children([
                    DrilldownItem::new("pdf", p.tr("Documento PDF", "PDF document"))
                        .description(p.tr("Listo para presentar", "Ready to present")),
                    DrilldownItem::new("images", p.tr("Imágenes PNG", "PNG images"))
                        .description(p.tr("Una imagen por página", "One image per page")),
                ]),
                DrilldownItem::new("templates", p.tr("Plantillas guardadas", "Saved templates"))
                    .description(p.tr(
                        "Un nivel vacío también se puede visitar",
                        "An empty level can be visited too",
                    ))
                    .children([]),
            ]),
        DrilldownItem::new("workspace", p.tr("Espacio de trabajo", "Workspace")).children([
            DrilldownItem::new("appearance", p.tr("Apariencia", "Appearance")).children([
                DrilldownItem::new("light", p.tr("Tema claro", "Light theme")),
                DrilldownItem::new("dark", p.tr("Tema oscuro", "Dark theme")),
            ]),
            DrilldownItem::new("members", p.tr("Administrar miembros", "Manage members")),
        ]),
        DrilldownItem::new("help", p.tr("Abrir ayuda", "Open help"))
            .description(p.tr("Guías y atajos de teclado", "Guides and keyboard shortcuts")),
    ]
}

fn menu(
    p: &P,
    theme: &Theme,
    id: &'static str,
    path: Vec<SharedString>,
    status: Option<SharedString>,
    on_path: impl Fn(&mut Gallery, Vec<SharedString>, &mut Context<Gallery>) + 'static,
    on_select: impl Fn(&mut Gallery, SharedString, &mut Context<Gallery>) + 'static,
) -> impl IntoElement {
    let on_path = std::rc::Rc::new(on_path);
    let this_path = p.this.clone();
    let this_select = p.this.clone();
    let back_path = path
        .get(..path.len().saturating_sub(1))
        .map_or_else(Vec::new, <[SharedString]>::to_vec);
    let reset_path = Vec::new();
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(14.0))
        .max_w(px(460.0))
        .child(
            DrilldownMenu::new(id, theme)
                .items(items(p))
                .path(path.clone())
                .label(p.tr("Todas las acciones", "All actions"))
                .empty_text(p.tr("Aún no hay plantillas guardadas", "No saved templates yet"))
                .width(400.0)
                .on_path_change({
                    let on_path = on_path.clone();
                    move |next, _, cx| {
                        let next = next.to_vec();
                        this_path.update(cx, |g, cx| on_path(g, next, cx));
                    }
                })
                .on_select(move |item, selected, _, cx| {
                    let text: SharedString = format!(
                        "{} · {}",
                        item.label,
                        selected
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join(" / ")
                    )
                    .into();
                    this_select.update(cx, |g, cx| on_select(g, text, cx));
                }),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child({
                    let this = p.this.clone();
                    let on_path = on_path.clone();
                    let next = back_path;
                    let empty = path.is_empty();
                    Pill::new(format!("{id}-back"), theme)
                        .label(p.tr("Volver un nivel", "Back one level"))
                        .disabled(empty)
                        .on_click(move |_, _, cx| {
                            let next = next.clone();
                            this.update(cx, |g, cx| on_path(g, next, cx));
                        })
                })
                .child({
                    let this = p.this.clone();
                    let next = reset_path;
                    let empty = path.is_empty();
                    Pill::new(format!("{id}-reset"), theme)
                        .label(p.tr("Ir al inicio", "Go to start"))
                        .disabled(empty)
                        .on_click(move |_, _, cx| {
                            let next = next.clone();
                            this.update(cx, |g, cx| on_path(g, next, cx));
                        })
                }),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(theme.colors.muted)
                .min_h(px(18.0))
                .child(status.unwrap_or_else(|| {
                    p.tr(
                        "Elige una acción. Proyecto → Compartir tiene tres niveles.",
                        "Choose an action. Project → Share has three levels.",
                    )
                    .into()
                })),
        )
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = p.t;
    let (path, status, deep_path, deep_status) = {
        let st = g.state::<DrilldownPageState>();
        (
            st.path.clone(),
            st.status.clone(),
            st.deep_path.clone(),
            st.deep_status.clone(),
        )
    };
    let deep_path = if deep_path.is_empty() {
        vec![
            SharedString::from("workspace"),
            SharedString::from("appearance"),
        ]
    } else {
        deep_path
    };

    let live = menu(
        p,
        &t,
        "drilldown-live",
        path,
        status,
        |g, next, cx| {
            g.state::<DrilldownPageState>().path = next;
            cx.notify();
        },
        |g, status, cx| {
            g.state::<DrilldownPageState>().status = Some(status);
            cx.notify();
        },
    );

    let deep = menu(
        p,
        &t,
        "drilldown-deep",
        deep_path,
        deep_status,
        |g, next, cx| {
            g.state::<DrilldownPageState>().deep_path = next;
            cx.notify();
        },
        |g, status, cx| {
            g.state::<DrilldownPageState>().deep_status = Some(status);
            cx.notify();
        },
    );

    let lead = p.tr(
        "Menú jerárquico con un solo nivel vivo. Al entrar o salir el nivel se desliza ±28 px en 0,36 s con la curva de firma; las filas le siguen desde ±12 px cada 35 ms y la altura del panel se ajusta en 0,36 s. El resaltado se desliza 0,35 s con SWATCH. Teclado: flechas, Home/End, Enter/Espacio o → para entrar, ←/Escape para volver.",
        "Hierarchical menu with one live level. Entering or leaving slides the level ±28 px over 0.36 s on the signature curve; rows follow from ±12 px every 35 ms and the panel height tweens over 0.36 s. The highlight glides for 0.35 s on SWATCH. Keyboard: arrows, Home/End, Enter/Space or → to enter, ←/Escape to go back.",
    );

    p.section_page(
        lead,
        vec![
            p.example(
                p.tr("Acciones del proyecto", "Project actions"),
                Some(p.tr(
                    "Proyecto → Compartir abre tres niveles. «Plantillas guardadas» es un nivel vacío; «Publicar en la web» está deshabilitado y se salta con el teclado.",
                    "Project → Share opens three levels. “Saved templates” is an empty level; “Publish to the web” is disabled and skipped by the keyboard.",
                )),
                live,
                Some("drilldown-menu"),
            ),
            p.example(
                p.tr(
                    "Empezar en un nivel profundo",
                    "Start on a deep level",
                ),
                Some(p.tr(
                    "`path` marca el nivel inicial: aquí Espacio de trabajo → Apariencia. La ruta y la flecha de volver aparecen desde el primer fotograma, sin animación.",
                    "`path` sets the initial level: here Workspace → Appearance. The breadcrumb and back arrow are there on the first frame, with no animation.",
                )),
                deep,
                None,
            ),
        ],
    )
}
