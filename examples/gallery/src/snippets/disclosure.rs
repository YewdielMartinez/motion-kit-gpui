//! Snippets of the `disclosure` page (compile-checked; see `snippets/mod.rs`).

use std::time::Instant;

use gpui::{Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::disclosure::{
    Accordion, AccordionItem, AccordionMode, Disclosure, toggle_multi, toggle_single,
};
use mk_ui::motion;

use super::Settings;

fn disclosure(
    theme: &Theme,
    this: Entity<Settings>,
    open: bool,
    toggled_at: Option<Instant>,
) -> impl IntoElement {
    // [disclosure]
    Disclosure::new("billing-details", theme, "Detalles de facturación", open)
        .description("Desglose mensual e impuestos.")
        .toggled_at(toggled_at)
        .on_toggle(move |next, _, cx| {
            this.update(cx, |s, cx| {
                s.open = next;
                cx.notify();
            });
        })
        .child("La factura se emite el primer día de cada ciclo.")
    // [/]
}

fn accordion(
    theme: &Theme,
    this: Entity<Settings>,
    selected: Option<usize>,
    multi: &mut [bool],
    toggled_at: Option<Instant>,
) -> impl IntoElement {
    let mut selected_copy = selected;
    selected_copy = toggle_single(selected_copy, 0);
    toggle_multi(multi, 0);
    let _ = (selected_copy, motion::now());
    Accordion::new("faq", theme)
        .mode(AccordionMode::Single)
        .toggled_at(toggled_at)
        .on_toggle(move |ix, _, _, cx| {
            this.update(cx, |s, cx| {
                s.selected = toggle_single(Some(s.selected), ix).unwrap_or(0);
                cx.notify();
            });
        })
        .item(AccordionItem::new("Atajos", selected == Some(0)).child("Tab, Enter y Espacio."))
}
