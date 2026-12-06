//! context menu page.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, Context, Pixels, SharedString, Window, canvas, div, prelude::*, px,
};
use mk_ui::{ContextMenu, ContextMenuHandle, Icon, IconButton, MenuDensity, MenuItem, ScrollArea};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
struct ContextDemoState {
    last_action: Option<SharedString>,
    wrapped: bool,
    /// One handle per row of the sidebar-like list.
    row_handles: Vec<ContextMenuHandle>,
    row_buttons: Vec<Rc<Cell<Option<Bounds<Pixels>>>>>,
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let this = &p.this;
    let (last_action, wrapped) = {
        let st = g.state::<ContextDemoState>();
        (st.last_action.clone(), st.wrapped)
    };

    let pick = |label: &'static str| {
        let this = this.clone();
        move |_: &mut Window, cx: &mut gpui::App| {
            this.update(cx, |g, cx| {
                g.state::<ContextDemoState>().last_action = Some(label.into());
                cx.notify();
            });
        }
    };

    let note = match last_action {
        Some(action) => format!("{} {action}", p.tr("Última acción:", "Last action:")),
        None => p
            .tr(
                "Clic derecho, Mayús+F10 o la tecla Menú (con el área enfocada con Tab).",
                "Right click, Shift+F10 or the Menu key (with the area focused by Tab).",
            )
            .to_string(),
    };

    let area = ContextMenu::new("ctx-demo", t)
        .fill(true)
        .focusable(true)
        .items([
            MenuItem::label(p.tr("Archivo", "File")),
            MenuItem::action("open", p.tr("Abrir", "Open"))
                .icon(Icon::FolderOpen)
                .shortcut("Enter")
                .on_select(pick(p.tr("Abrir", "Open"))),
            MenuItem::action("copy", p.tr("Copiar ruta", "Copy path"))
                .icon(Icon::Copy)
                .shortcut("Ctrl+Shift+C")
                .on_select(pick(p.tr("Copiar ruta", "Copy path"))),
            MenuItem::action("rename", p.tr("Renombrar", "Rename"))
                .icon(Icon::Edit)
                .shortcut("F2")
                .disabled(true),
            MenuItem::separator(),
            MenuItem::action("wrap", p.tr("Ajuste de línea", "Word wrap"))
                .checked(wrapped)
                .on_select({
                    let this = this.clone();
                    move |_, cx| {
                        this.update(cx, |g, cx| {
                            let st = g.state::<ContextDemoState>();
                            st.wrapped = !st.wrapped;
                            cx.notify();
                        });
                    }
                }),
            MenuItem::action("delete", p.tr("Eliminar", "Delete"))
                .icon(Icon::Trash)
                .danger(true)
                .shortcut("Del")
                .on_select(pick(p.tr("Eliminar", "Delete"))),
        ])
        .target(
            div()
                .size_full()
                .rounded(px(mk_theme::Radius::MD))
                .bg(t.colors.surface_1)
                .p(px(16.0))
                .child(p.caption(note)),
        );

    let compact = ContextMenu::new("ctx-compact", t)
        .fill(true)
        .focusable(true)
        .density(MenuDensity::Compact)
        .items([
            MenuItem::action("dup", p.tr("Duplicar", "Duplicate")).on_select(pick("Duplicate")),
            MenuItem::action("archive", p.tr("Archivar", "Archive"))
                .icon(Icon::Archive)
                .on_select(pick("Archive")),
            MenuItem::separator(),
            MenuItem::action("remove", p.tr("Eliminar", "Delete"))
                .danger(true)
                .on_select(pick("Delete")),
        ])
        .target(
            div()
                .size_full()
                .rounded(px(mk_theme::Radius::MD))
                .bg(t.colors.surface_1)
                .p(px(16.0))
                .child(p.caption(p.tr("Compacto (28 px)", "Compact (28 px)"))),
        );

    let (handles, buttons) = {
        let st = g.state::<ContextDemoState>();
        if st.row_handles.is_empty() {
            st.row_handles = (0..12).map(|_| ContextMenuHandle::new()).collect();
            st.row_buttons = (0..12).map(|_| Rc::new(Cell::new(None))).collect();
        }
        (st.row_handles.clone(), st.row_buttons.clone())
    };
    let rows = ScrollArea::new("ctx-rows", t)
        .w(px(300.0))
        .h(px(220.0))
        .bg(t.colors.surface_1)
        .rounded(px(mk_theme::Radius::MD))
        .p(px(6.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .children((0..12).map(|ix| {
            let handle = handles[ix].clone();
            let track = buttons[ix].clone();
            let bounds = buttons[ix].clone();
            let menu = ContextMenu::new(format!("ctx-row-{ix}"), t)
                .handle(&handle)
                .items([
                    MenuItem::action("rename", p.tr("Renombrar", "Rename")).icon(Icon::Edit),
                    MenuItem::action("pin", p.tr("Fijar", "Pin")).checked(ix % 3 == 0),
                    MenuItem::separator(),
                    MenuItem::action("delete", p.tr("Eliminar", "Delete"))
                        .icon(Icon::Trash)
                        .danger(true),
                ])
                .target(
                    div()
                        .h(px(34.0))
                        .px(px(10.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .rounded(px(8.0))
                        .text_size(px(13.0))
                        .text_color(t.colors.text)
                        .child(format!("{} {ix}", p.tr("Hilo", "Thread")))
                        .child(
                            div()
                                .relative()
                                .child(
                                    IconButton::new(format!("ctx-more-{ix}"), t, Icon::Dots)
                                        .passthrough(true)
                                        .on_click(move |_, window, _| {
                                            if let Some(b) = bounds.get() {
                                                handle.toggle_below(b, window);
                                            }
                                        }),
                                )
                                .child(
                                    canvas(move |b, _, _| track.set(Some(b)), |_, (), _, _| {})
                                        .absolute()
                                        .top_0()
                                        .left_0()
                                        .size_full(),
                                ),
                        ),
                );
            div().w_full().flex_none().child(menu)
        }));

    p.section_page(
        p.tr(
            "Menú contextual sobre cualquier elemento: se abre con el clic derecho (esquina en el puntero), Mayús+F10 o la tecla Menú, con las filas, la navegación y el volteo en bordes de Menu.",
            "Context menu over any element: opens on right click (corner at the pointer), Shift+F10 or the Menu key, with Menu's rows, navigation and edge flipping.",
        ),
        vec![
            p.example(
                p.tr("Área con menú contextual", "Area with a context menu"),
                Some(p.tr(
                    "Prueba el clic derecho cerca del borde de la ventana: el panel se voltea y se recorta. Enter/Espacio, flechas, letras (typeahead) y Esc funcionan como en Menu.",
                    "Try a right click near the window edge: the panel flips and clamps. Enter/Space, arrows, letters (type-ahead) and Esc work as in Menu.",
                )),
                div().w_full().h(px(180.0)).child(area).into_any_element(),
                Some("context-menu"),
            ),
            p.example(
                p.tr("Filas con clic derecho y botón «⋯»", "Rows with right click and a \"...\" button"),
                Some(p.tr(
                    "Cada fila lleva el MISMO menú: clic derecho en cualquier punto de la fila o el botón ⋯ (ContextMenuHandle::toggle_below). Dentro de un ScrollArea la rueda sigue funcionando sobre las filas y el botón.",
                    "Each row carries the SAME menu: right click anywhere on the row or the ... button (ContextMenuHandle::toggle_below). Inside a ScrollArea the wheel keeps working over the rows and the button.",
                )),
                rows,
                None,
            ),
            p.example(
                p.tr("Densidad compacta", "Compact density"),
                None,
                div().w_full().h(px(110.0)).child(compact).into_any_element(),
                None,
            ),
        ],
    )
}
