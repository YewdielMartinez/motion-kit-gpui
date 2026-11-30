//! Snippets of the `drop_zone` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, px, prelude::*};
use mk_theme::{Theme};
use mk_ui::{DropZone};

fn drop_zone(theme: &Theme) -> impl IntoElement {
    // [drop-zone]
    // Último hijo de un contenedor relative(): lo cubre sin capturar el puntero.
    div()
        .relative()
        .h(px(120.0))
        .child("Arrastra archivos aquí")
        .child(
            DropZone::new("drop", theme, "Soltar para adjuntar archivos").on_drop(|paths, _, _| {
                let _ = paths.len();
            }),
        )
    // [/]
}
