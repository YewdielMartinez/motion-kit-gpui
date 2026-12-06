//! Snippets of the `branch-nav` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::{BranchNav, BranchNavChild, BranchNavItem, Icon};

fn branch_nav(theme: &Theme) -> impl IntoElement {
    // [branch-nav]
    div().w(px(260.0)).child(
        BranchNav::new(
            "docs",
            theme,
            vec![
                BranchNavItem::new("Primeros pasos").children(vec![
                    BranchNavChild::new("instalacion", "Instalación").icon(Icon::Download),
                    BranchNavChild::new("temas", "Temas").icon(Icon::Appearance),
                ]),
                BranchNavItem::new("Componentes").children(vec![
                    BranchNavChild::new("botones", "Botones").icon(Icon::Star),
                    BranchNavChild::new("capas", "Capas").icon(Icon::Layers),
                ]),
                BranchNavItem::new("Ayuda").value("ayuda"),
            ],
        )
        .open([0, 1])
        .active("instalacion")
        .on_select(|value, _, _| {
            let _ = value;
        })
        .on_toggle(|index, open, _, _| {
            let _ = (index, open);
        }),
    )
    // [/]
}
