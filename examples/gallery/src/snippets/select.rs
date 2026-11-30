//! Snippets of the `select` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Context, Entity, prelude::*};
use mk_theme::{Theme};
use mk_ui::{Select, SelectEvent, SelectOption};

use super::Settings;

fn select(theme: Theme, cx: &mut Context<Settings>) -> Entity<Select> {
    // [select]
    let select = cx.new(|cx| {
        Select::new("theme", theme, cx)
            .options([
                SelectOption::new("system", "Sistema"),
                SelectOption::new("dark", "Oscuro").detail("recomendado"),
                SelectOption::new("oled", "OLED").disabled(true),
            ])
            .with_value("dark")
            .width(220.0)
    });
    cx.subscribe(&select, |view, select, _: &SelectEvent, cx| {
        view.dark = select.read(cx).value().is_some_and(|v| v == "dark");
        cx.notify();
    })
    .detach();
    // [/]
    select
}
