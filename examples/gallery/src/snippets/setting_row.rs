//! Snippets of the `setting_row` page (compile-checked; see `snippets/mod.rs`).

use gpui::{prelude::*};
use mk_theme::{Theme};
use mk_ui::{SettingRow, Toggle};

fn setting_row(theme: &Theme, narrow: bool) -> impl IntoElement {
    // [setting-row]
    SettingRow::new(theme, "Hook de estado", Toggle::new("hook", theme).on(true))
        .description("Avisa al terminal cuando un agente termina.")
        .error(None)
        .stacked(narrow)
    // [/]
}
