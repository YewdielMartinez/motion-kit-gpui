//! Snippets of the `checkbox` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::{Theme};
use mk_ui::{Checkbox, RadioGroup, RadioRow};

use super::Settings;

fn checkbox(theme: &Theme, this: Entity<Settings>, agreed: bool) -> impl IntoElement {
    // [checkbox]
    Checkbox::new("diag", theme)
        .label("Enviar diagnósticos")
        .checked(agreed)
        .on_change(move |v, _, cx| {
            this.update(cx, |s, cx| {
                s.agreed = v;
                cx.notify();
            })
        })
    // [/]
}

fn radio_group(theme: &Theme, this: Entity<Settings>, density: usize) -> impl IntoElement {
    // [radio-group]
    RadioGroup::new("density", theme, ["Compacta", "Cómoda", "Amplia"])
        .selected(Some(density))
        .horizontal(true)
        .on_change(move |ix, _, cx| {
            this.update(cx, |s, cx| {
                s.density = ix;
                cx.notify();
            })
        })
    // [/]
}

fn radio_row(theme: &Theme, this: Entity<Settings>, density: usize) -> impl IntoElement {
    // [radio-row]
    // Una sola parada de Tab para el grupo; flechas para moverse, Espacio para elegir.
    RadioRow::new("model", 1, 3, theme)
        .selected(Some(density))
        .on_select(move |ix, _, cx| {
            this.update(cx, |s, cx| {
                s.density = ix;
                cx.notify();
            })
        })
        .child("Equilibrado")
    // [/]
}
