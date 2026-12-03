//! menu page.

use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};
use mk_ui::{Align, Icon, IconButton, Menu, MenuDensity, MenuItem, Pill, Side};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
struct MenuDemoState {
    basic_open: bool,
    compact_open: bool,
    states_open: bool,
    pinned: bool,
    last_action: Option<SharedString>,
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let this = &p.this;
    let (basic_open, compact_open, states_open, pinned, last_action) = {
        let st = g.state::<MenuDemoState>();
        (
            st.basic_open,
            st.compact_open,
            st.states_open,
            st.pinned,
            st.last_action.clone(),
        )
    };

    let pick = |label: &'static str| {
        let this = this.clone();
        move |_: &mut Window, cx: &mut gpui::App| {
            this.update(cx, |g, cx| {
                g.state::<MenuDemoState>().last_action = Some(label.into());
                cx.notify();
            });
        }
    };

    let basic_menu = Menu::new("menu-basic", t)
        .open(basic_open)
        .side(Side::Bottom)
        .align(Align::Start)
        .origin_color(Some(t.selected_fill()))
        .origin_radius(Some(14.0))
        .on_dismiss({
            let this = this.clone();
            move |_, cx| {
                this.update(cx, |g, cx| {
                    g.state::<MenuDemoState>().basic_open = false;
                    cx.notify();
                });
            }
        })
        .trigger(
            Pill::new("menu-basic-trigger", t)
                .icon(Icon::Layout)
                .label(p.tr("Archivo", "File"))
                .active(basic_open)
                .on_click({
                    let this = this.clone();
                    move |_, _, cx| {
                        this.update(cx, |g, cx| {
                            let st = g.state::<MenuDemoState>();
                            st.basic_open = !st.basic_open;
                            st.compact_open = false;
                            st.states_open = false;
                            cx.notify();
                        });
                    }
                }),
        )
        .items([
            MenuItem::label(p.tr("Documento", "Document")),
            MenuItem::action("new", p.tr("Nuevo archivo", "New file"))
                .icon(Icon::Plus)
                .shortcut("Ctrl+N")
                .on_select(pick(p.tr("Nuevo archivo", "New file"))),
            MenuItem::action("copy", p.tr("Copiar", "Copy"))
                .icon(Icon::Copy)
                .shortcut("Ctrl+C")
                .on_select(pick(p.tr("Copiar", "Copy"))),
            MenuItem::action("rename", p.tr("Renombrar", "Rename"))
                .icon(Icon::Edit)
                .shortcut("F2")
                .on_select(pick(p.tr("Renombrar", "Rename"))),
            MenuItem::separator(),
            MenuItem::action("pin", p.tr("Fijar barra", "Pin bar"))
                .checked(pinned)
                .on_select({
                    let this = this.clone();
                    move |_, cx| {
                        this.update(cx, |g, cx| {
                            let st = g.state::<MenuDemoState>();
                            st.pinned = !st.pinned;
                            st.last_action =
                                Some(if st.pinned { "Pin: on" } else { "Pin: off" }.into());
                            cx.notify();
                        });
                    }
                }),
            MenuItem::action("delete", p.tr("Eliminar", "Delete"))
                .icon(Icon::Trash)
                .danger(true)
                .shortcut("Del")
                .on_select(pick(p.tr("Eliminar", "Delete"))),
        ]);

    let status_note = match last_action {
        Some(action) => format!("{} {action}", p.tr("Última acción:", "Last action:")),
        None => p
            .tr(
                "Clic, Enter o Espacio para abrir; flechas, Inicio/Fin y Esc para navegar.",
                "Click, Enter or Space to open; arrows, Home/End and Esc to navigate.",
            )
            .to_string(),
    };

    let basic_stage = div()
        .min_h(px(230.0))
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(16.0))
        .child(basic_menu)
        .child(div().pt(px(6.0)).child(p.caption(status_note)));

    let compact_menu = Menu::new("menu-compact", t)
        .open(compact_open)
        .density(MenuDensity::Compact)
        .side(Side::Bottom)
        .align(Align::End)
        .origin_color(Some(t.selected_fill()))
        .origin_radius(Some(18.0))
        .on_dismiss({
            let this = this.clone();
            move |_, cx| {
                this.update(cx, |g, cx| {
                    g.state::<MenuDemoState>().compact_open = false;
                    cx.notify();
                });
            }
        })
        .trigger(
            IconButton::new("menu-compact-trigger", t, Icon::Dots)
                .active(compact_open)
                .tooltip(p.tr("Más opciones", "More options"))
                .on_click({
                    let this = this.clone();
                    move |_, _, cx| {
                        this.update(cx, |g, cx| {
                            let st = g.state::<MenuDemoState>();
                            st.compact_open = !st.compact_open;
                            st.basic_open = false;
                            st.states_open = false;
                            cx.notify();
                        });
                    }
                }),
        )
        .items([
            MenuItem::action("dup", p.tr("Duplicar", "Duplicate"))
                .icon(Icon::Copy)
                .on_select(pick(p.tr("Duplicar", "Duplicate"))),
            MenuItem::action("archive", p.tr("Archivar", "Archive"))
                .icon(Icon::Archive)
                .on_select(pick(p.tr("Archivar", "Archive"))),
            MenuItem::action("prefs", p.tr("Ajustes", "Settings"))
                .icon(Icon::Settings)
                .on_select(pick(p.tr("Ajustes", "Settings"))),
            MenuItem::separator(),
            MenuItem::action("remove", p.tr("Eliminar", "Delete"))
                .icon(Icon::Trash)
                .danger(true)
                .on_select(pick(p.tr("Eliminar", "Delete"))),
        ]);

    let states_menu = Menu::new("menu-states", t)
        .open(states_open)
        .side(Side::Bottom)
        .align(Align::Start)
        .origin_color(Some(t.selected_fill()))
        .origin_radius(Some(14.0))
        .on_dismiss({
            let this = this.clone();
            move |_, cx| {
                this.update(cx, |g, cx| {
                    g.state::<MenuDemoState>().states_open = false;
                    cx.notify();
                });
            }
        })
        .trigger(
            Pill::new("menu-states-trigger", t)
                .icon(Icon::Settings)
                .label(p.tr("Estados", "States"))
                .active(states_open)
                .on_click({
                    let this = this.clone();
                    move |_, _, cx| {
                        this.update(cx, |g, cx| {
                            let st = g.state::<MenuDemoState>();
                            st.states_open = !st.states_open;
                            st.basic_open = false;
                            st.compact_open = false;
                            cx.notify();
                        });
                    }
                }),
        )
        .items([
            MenuItem::label(p.tr("Opciones", "Options")),
            MenuItem::action("active", p.tr("Activo (checked)", "Active (checked)"))
                .checked(true)
                .on_select(pick("Active")),
            MenuItem::action("locked", p.tr("Deshabilitado", "Disabled"))
                .icon(Icon::Keyboard)
                .shortcut("Ctrl+K")
                .disabled(true),
            MenuItem::separator(),
            MenuItem::action("danger", p.tr("Acción destructiva", "Destructive action"))
                .icon(Icon::Alert)
                .danger(true)
                .on_select(pick("Destructive")),
        ]);

    let variants_stage = div()
        .min_h(px(210.0))
        .flex()
        .flex_row()
        .items_start()
        .justify_between()
        .child(p.cell(
            p.tr(
                "Deshabilitado / checked / danger",
                "Disabled / checked / danger",
            ),
            states_menu,
        ))
        .child(p.cell("Compact · Align::End", compact_menu));

    p.section_page(
        p.tr(
            "Lista flotante anclada a un disparador con navegación completa por teclado (flechas, Inicio/Fin, Enter/Espacio y Esc con retorno de foco), volteo automático en bordes y entrada escalonada POP.",
            "Floating list anchored to a trigger with full keyboard navigation (arrows, Home/End, Enter/Space, and Esc returning focus), automatic edge flipping, and staggered POP entrance.",
        ),
        vec![
            p.example(
                p.tr("Básico", "Basic"),
                Some(p.tr(
                    "Filas de 32 px (MenuDensity::Default), separadores, etiquetas de sección, atajos y checked.",
                    "32 px rows (MenuDensity::Default), separators, section labels, shortcuts, and checked state.",
                )),
                basic_stage,
                Some("menu"),
            ),
            p.example(
                p.tr("Densidad compacta y estados", "Compact density and states"),
                Some(p.tr(
                    "MenuDensity::Compact (28 px, radio 10 px), ítems deshabilitados (0.38) y acciones destructivas (error).",
                    "MenuDensity::Compact (28 px, 10 px radius), disabled items (0.38), and destructive actions (error).",
                )),
                variants_stage,
                None,
            ),
        ],
    )
}

/// `--open`: opens the basic menu for screenshots.
pub fn open(g: &mut Gallery, _window: &mut Window, _cx: &mut Context<Gallery>) {
    g.state::<MenuDemoState>().basic_open = true;
}
