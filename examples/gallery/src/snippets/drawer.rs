//! Snippets of the `drawer` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::{Button, Drawer, DrawerSide, DrawerSize};

use super::Settings;

fn drawer(theme: &Theme, this: Entity<Settings>, open: bool) -> impl IntoElement {
    // [drawer]
    let close = this.clone();
    Drawer::new("filters", theme)
        .open(open)
        .side(DrawerSide::Right)
        .size(DrawerSize::Md)
        .dividers(true)
        .title("Filtros")
        .description("Acota los resultados visibles.")
        .on_close(move |_, cx| {
            this.update(cx, |s, cx| {
                s.open = false;
                cx.notify();
            })
        })
        .footer(
            Button::primary("apply", theme, "Aplicar").on_click(move |_, _, cx| {
                close.update(cx, |s, cx| {
                    s.open = false;
                    cx.notify();
                })
            }),
        )
        .child("Controles del panel lateral.")
    // [/]
}
