//! Snippets of the `dialog` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Bounds, Entity, Pixels, div, prelude::*, px};
use mk_theme::Theme;
use mk_ui::{Button, Dialog, DialogSize, DialogVariant};

use super::Settings;

fn dialog(
    theme: &Theme,
    this: Entity<Settings>,
    open: bool,
    trigger_bounds: Option<Bounds<Pixels>>,
) -> impl IntoElement {
    // [dialog]
    let close = this.clone();
    Dialog::new("confirm", theme)
        .open(open)
        .origin(trigger_bounds)
        .variant(DialogVariant::Morph)
        .size(DialogSize::Md)
        .title("Confirmar acción")
        .description("El diálogo crece desde su botón y devuelve el foco al cerrar.")
        .on_close(move |_, cx| {
            this.update(cx, |s, cx| {
                s.open = false;
                cx.notify();
            })
        })
        .footer(
            div()
                .flex()
                .gap(px(8.0))
                .child(Button::ghost("cancel", theme, "Cancelar"))
                .child(
                    Button::primary("ok", theme, "Continuar").on_click(move |_, _, cx| {
                        close.update(cx, |s, cx| {
                            s.open = false;
                            cx.notify();
                        })
                    }),
                ),
        )
        .child("Contenido desplazable del diálogo.")
    // [/]
}
