//! Snippets of the `breadcrumb` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::{Breadcrumb, BreadcrumbItem, Icon};

use super::Settings;

fn breadcrumb(theme: &Theme, this: Entity<Settings>) -> impl IntoElement {
    // [breadcrumb]
    Breadcrumb::new(
        "path",
        theme,
        vec![
            BreadcrumbItem::new("Inicio").icon(Icon::Home),
            BreadcrumbItem::new("Proyectos"),
            BreadcrumbItem::new("motion-kit"),
            BreadcrumbItem::new("Componentes"),
            BreadcrumbItem::new("Breadcrumb"),
        ],
    )
    .max_visible(4)
    .on_select(move |ix, _, cx| {
        this.update(cx, |s, cx| {
            s.selected = ix;
            cx.notify();
        });
    })
    // [/]
}
