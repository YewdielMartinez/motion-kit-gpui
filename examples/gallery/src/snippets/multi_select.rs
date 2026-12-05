//! Snippets of the `multi-select` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Context, Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::{MultiSelect, MultiSelectOption};

use super::Settings;

fn multi_select(theme: Theme, cx: &mut Context<Settings>) -> Entity<MultiSelect> {
    // [multi-select]
    let multi = cx.new(|cx| {
        MultiSelect::new("labels", theme, cx)
            .options([
                MultiSelectOption::new("rust", "Rust").group("Lenguajes"),
                MultiSelectOption::new("gpui", "GPUI").group("Lenguajes"),
                MultiSelectOption::new("design", "Diseño").group("Disciplinas"),
                MultiSelectOption::new("motion", "Movimiento").group("Disciplinas"),
            ])
            .value(["rust"])
            .max(3)
            .width(320.0)
    });
    // [/]
    multi
}
