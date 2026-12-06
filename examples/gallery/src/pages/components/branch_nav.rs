//! branch-nav page (the web docs window and the settings menu).

use std::collections::HashSet;

use gpui::{AnyElement, App, Context, SharedString, Window, div, prelude::*, px};
use mk_icons::Icon;
use mk_theme::Theme;
use mk_ui::{BranchNav, BranchNavChild, BranchNavItem, Button};

use crate::app::Gallery;
use crate::pages::P;

type DocChild = (&'static str, &'static str, Icon);
type DocSection = (&'static str, &'static [DocChild]);

const DOCS_SECTIONS: [DocSection; 2] = [
    (
        "Primeros pasos",
        &[
            ("instalacion", "Instalación", Icon::Download),
            ("inicio-rapido", "Inicio rápido", Icon::Send),
            ("configuracion", "Configuración", Icon::Settings),
            ("temas", "Temas", Icon::Appearance),
        ],
    ),
    (
        "Componentes",
        &[
            ("botones", "Botones", Icon::Star),
            ("tipografia", "Tipografía", Icon::Edit),
            ("capas", "Capas", Icon::Layers),
            ("avisos", "Avisos", Icon::Bell),
        ],
    ),
];

type SettingChild = (&'static str, &'static str, Icon, bool);
type SettingSection = (&'static str, &'static [SettingChild]);

const SETTINGS_SECTIONS: [SettingSection; 3] = [
    (
        "Cuenta",
        &[
            ("perfil", "Perfil", Icon::User, false),
            ("seguridad", "Seguridad", Icon::Lock, false),
            ("sesiones", "Sesiones", Icon::Agents, false),
            (
                "notificaciones",
                "Notificaciones por correo y en el móvil",
                Icon::Bell,
                false,
            ),
        ],
    ),
    (
        "Proyecto",
        &[
            ("general", "General", Icon::Tune, false),
            ("miembros", "Miembros", Icon::Users, false),
            ("facturacion", "Facturación", Icon::Tag, true),
        ],
    ),
    ("Ayuda", &[]),
];

fn docs_items() -> Vec<BranchNavItem> {
    DOCS_SECTIONS
        .iter()
        .map(|(label, children)| {
            BranchNavItem::new(*label).children(
                children
                    .iter()
                    .map(|(value, child, icon)| BranchNavChild::new(*value, *child).icon(*icon))
                    .collect(),
            )
        })
        .collect()
}

fn settings_items() -> Vec<BranchNavItem> {
    SETTINGS_SECTIONS
        .iter()
        .map(|(label, children)| {
            if children.is_empty() {
                BranchNavItem::new(*label).value("ayuda")
            } else {
                BranchNavItem::new(*label).children(
                    children
                        .iter()
                        .map(|(value, child, icon, disabled)| {
                            BranchNavChild::new(*value, *child)
                                .icon(*icon)
                                .disabled(*disabled)
                        })
                        .collect(),
                )
            }
        })
        .collect()
}

fn docs_label(value: &str) -> &'static str {
    DOCS_SECTIONS
        .iter()
        .flat_map(|(_, children)| children.iter())
        .find(|(entry, _, _)| *entry == value)
        .map(|(_, label, _)| *label)
        .unwrap_or("—")
}

fn docs_section(value: &str) -> &'static str {
    DOCS_SECTIONS
        .iter()
        .find(|(_, children)| children.iter().any(|(entry, _, _)| *entry == value))
        .map(|(label, _)| *label)
        .unwrap_or("—")
}

fn docs_section_index(value: &str) -> Option<usize> {
    DOCS_SECTIONS
        .iter()
        .position(|(_, children)| children.iter().any(|(entry, _, _)| *entry == value))
}

fn docs_order() -> Vec<&'static str> {
    DOCS_SECTIONS
        .iter()
        .flat_map(|(_, children)| children.iter().map(|(value, _, _)| *value))
        .collect()
}

fn docs_text(value: &str) -> &'static str {
    match value {
        "instalacion" => {
            "Añade el paquete con tu gestor y carga su CSS una vez en la raíz de la app."
        }
        "inicio-rapido" => "Crea tu primer componente en tres líneas: marcado, motor y destroy().",
        "configuracion" => "Ajusta tiempos, curvas y tokens globales sin tocar cada componente.",
        "temas" => "Diecinueve temas en claro y oscuro, o el tuyo generado desde un color.",
        "botones" => "Píldoras con pulsación, estados de carga y confirmación.",
        "tipografia" => "DM Sans variable con la escala de Material para títulos y cuerpo.",
        "capas" => "Diálogos, menús y popovers que nacen del elemento que los abre.",
        "avisos" => "Toasts apilados que entran con pop y se descartan deslizando.",
        _ => "",
    }
}

fn settings_label(value: &str) -> &'static str {
    SETTINGS_SECTIONS
        .iter()
        .find(|(_, children)| children.iter().any(|(entry, _, _, _)| *entry == value))
        .and_then(|(_, children)| {
            children
                .iter()
                .find(|(entry, _, _, _)| *entry == value)
                .map(|(_, label, _, _)| *label)
        })
        .unwrap_or("Ayuda")
}

fn settings_section(value: &str) -> &'static str {
    SETTINGS_SECTIONS
        .iter()
        .find(|(_, children)| children.iter().any(|(entry, _, _, _)| *entry == value))
        .map(|(label, _)| *label)
        .unwrap_or("Ayuda")
}

pub struct BranchNavDemo {
    docs_active: SharedString,
    docs_open: HashSet<usize>,
    log: SharedString,
    setting: SharedString,
    setting_open: HashSet<usize>,
}

impl Default for BranchNavDemo {
    fn default() -> Self {
        Self {
            docs_active: "instalacion".into(),
            docs_open: HashSet::from([0, 1]),
            log: "Pulsa una sección para plegarla.".into(),
            setting: "miembros".into(),
            setting_open: HashSet::from([1]),
        }
    }
}

fn select_docs(this: &gpui::Entity<Gallery>, value: SharedString, cx: &mut App) {
    this.update(cx, |g, cx| {
        let state = g.state::<BranchNavDemo>();
        state.docs_active = value.clone();
        if let Some(index) = docs_section_index(&value) {
            state.docs_open.insert(index);
        }
        cx.notify();
    });
}

fn nav_width() -> f32 {
    240.0
}

fn page_panel(p: &P, active: &SharedString) -> AnyElement {
    let c = p.t.colors;
    let order = docs_order();
    let position = order.iter().position(|value| *value == active.as_ref());
    let previous = position.and_then(|i| i.checked_sub(1)).map(|i| order[i]);
    let next = position.and_then(|i| order.get(i + 1).copied());

    let this_prev = p.this.clone();
    let prev_button = Button::tonal("bn-prev", &p.t, "Anterior")
        .disabled(previous.is_none())
        .on_click(move |_, _, cx| {
            if let Some(value) = previous {
                select_docs(&this_prev, SharedString::from(value), cx);
            }
        });
    let this_next = p.this.clone();
    let next_button = Button::tonal("bn-next", &p.t, "Siguiente")
        .disabled(next.is_none())
        .on_click(move |_, _, cx| {
            if let Some(value) = next {
                select_docs(&this_next, SharedString::from(value), cx);
            }
        });
    let pager = div()
        .flex()
        .flex_row()
        .justify_between()
        .gap(px(8.0))
        .child(div().flex_none().child(prev_button))
        .child(div().flex_none().child(next_button));

    let skeleton = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .w(gpui::relative(0.92))
                .h(px(8.0))
                .rounded(px(4.0))
                .bg(c.surface_4),
        )
        .child(
            div()
                .w(gpui::relative(0.78))
                .h(px(8.0))
                .rounded(px(4.0))
                .bg(c.surface_4),
        )
        .child(
            div()
                .w(gpui::relative(0.85))
                .h(px(8.0))
                .rounded(px(4.0))
                .bg(c.surface_4),
        )
        .child(
            div()
                .w(gpui::relative(0.46))
                .h(px(8.0))
                .rounded(px(4.0))
                .bg(c.surface_4),
        );

    div()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(240.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .p(px(20.0))
        .rounded(px(24.0))
        .bg(c.surface_2)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .text_size(px(13.0))
                .text_color(c.muted)
                .child(
                    div()
                        .flex_none()
                        .child(mk_icons::icon(Icon::Snippet, 14.0, c.muted)),
                )
                .child(docs_section(active)),
        )
        .child(
            div()
                .text_size(px(24.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(docs_label(active)),
        )
        .child(
            div()
                .text_size(px(14.0))
                .line_height(px(20.0))
                .text_color(c.muted)
                .child(docs_text(active)),
        )
        .child(div().flex_1().child(skeleton))
        .child(pager)
        .into_any_element()
}

fn readout(p: &P, setting: &SharedString, open: &HashSet<usize>) -> AnyElement {
    let c = p.t.colors;
    let open_label = if open.is_empty() {
        "Ninguna".to_string()
    } else {
        let mut indexes: Vec<usize> = open.iter().copied().collect();
        indexes.sort_unstable();
        indexes
            .iter()
            .map(|index| SETTINGS_SECTIONS[*index].0)
            .collect::<Vec<_>>()
            .join(", ")
    };
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .p(px(20.0))
        .rounded(px(24.0))
        .bg(c.surface_2)
        .child(
            div()
                .text_size(px(12.0))
                .text_color(c.muted)
                .child("Sección"),
        )
        .child(
            div()
                .text_size(px(16.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(settings_section(setting)),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(c.muted)
                .child("Página"),
        )
        .child(
            div()
                .text_size(px(16.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(settings_label(setting)),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(c.muted)
                .child("Abiertas"),
        )
        .child(div().text_size(px(14.0)).child(open_label))
        .into_any_element()
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t: Theme = p.t;
    let state = g.state::<BranchNavDemo>();
    let docs_active = state.docs_active.clone();
    let docs_open = state.docs_open.clone();
    let log = state.log.clone();
    let setting = state.setting.clone();
    let setting_open = state.setting_open.clone();

    let docs = BranchNav::new("bn-docs", &t, docs_items())
        .open(docs_open)
        .active(docs_active.clone())
        .on_select({
            let this = p.this.clone();
            move |value, _, cx| select_docs(&this, value, cx)
        })
        .on_toggle({
            let this = p.this.clone();
            move |index, open, _, cx| {
                this.update(cx, |g, cx| {
                    let state = g.state::<BranchNavDemo>();
                    if open {
                        state.docs_open.insert(index);
                    } else {
                        state.docs_open.remove(&index);
                    }
                    let label = DOCS_SECTIONS
                        .get(index)
                        .map(|(label, _)| *label)
                        .unwrap_or("");
                    state.log = SharedString::from(format!(
                        "{label} {}",
                        if open { "desplegado" } else { "plegado" }
                    ));
                    cx.notify();
                });
            }
        })
        .w(px(nav_width()));

    let docs_stage = div()
        .w_full()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap(px(24.0))
        .items_start()
        .child(div().flex_none().w(px(nav_width())).child(docs))
        .child(page_panel(p, &docs_active))
        .child(
            div()
                .w_full()
                .text_size(px(13.0))
                .text_color(t.colors.muted)
                .child(log),
        );

    let settings = BranchNav::new("bn-settings", &t, settings_items())
        .open(setting_open.clone())
        .active(setting.clone())
        .on_select({
            let this = p.this.clone();
            move |value, _, cx| {
                this.update(cx, |g, cx| {
                    g.state::<BranchNavDemo>().setting = value;
                    cx.notify();
                });
            }
        })
        .on_toggle({
            let this = p.this.clone();
            move |index, open, _, cx| {
                this.update(cx, |g, cx| {
                    let state = g.state::<BranchNavDemo>();
                    if open {
                        state.setting_open.insert(index);
                    } else {
                        state.setting_open.remove(&index);
                    }
                    cx.notify();
                });
            }
        })
        .w(px(210.0));

    let settings_stage = div()
        .w_full()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap(px(24.0))
        .items_start()
        .child(div().flex_none().w(px(210.0)).child(settings))
        .child(readout(p, &setting, &setting_open));

    p.section_page(
        p.tr(
            "Árbol de documentación con un raíl dibujado: la marca viaja a la sección activa, el acento se retrae y se dibuja por el tronco hasta el hijo nuevo y el icono rebota al llegar. Las cabeceras pliegan con fundido y las ramas se recogen.",
            "Documentation tree with a painted rail: the marker travels to the active section, the accent retracts and draws along the trunk into the new child, and the icon pops on arrival. Headers fold with a fade and the branches retract.",
        ),
        vec![
            p.example(
                p.tr("Ventana de documentación", "Documentation window"),
                Some(p.tr(
                    "Prueba los estados: ↓/↑/Inicio/Fin recorren, ← pliega o sube a la cabecera, → despliega o entra, Enter y Espacio seleccionan. Las páginas Anterior/Siguiente mueven la selección.",
                    "Try the states: ↓/↑/Home/End move, ← folds or goes to the header, → unfolds or enters, Enter and Space select. The Previous/Next buttons move the selection.",
                )),
                docs_stage,
                Some("branch-nav"),
            ),
            p.example(
                p.tr("Ajustes", "Settings"),
                Some(p.tr(
                    "La hoja «Ayuda» selecciona sin rama; «Facturación» está deshabilitada y tiembla al pulsarla. El nombre largo se corta con puntos suspensivos.",
                    "The “Ayuda” leaf selects without a branch; “Facturación” is disabled and shakes when pressed. The long name is cut with an ellipsis.",
                )),
                settings_stage,
                None,
            ),
        ],
    )
}
