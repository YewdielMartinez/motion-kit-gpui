//! Snippets of the `theme_picker` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::{Palette, PaletteId, Theme};
use mk_ui::ThemePicker;

use super::Settings;

fn theme_picker(theme: &Theme, this: Entity<Settings>, selected: usize) -> impl IntoElement {
    let palette = Palette::all()
        .get(selected)
        .map_or(PaletteId::Neogreen, |p| p.id);
    // [theme-picker]
    ThemePicker::new("theme-picker", theme)
        .selected(palette)
        .show_hidden(false)
        .on_select(move |id, _, cx| {
            this.update(cx, |s, cx| {
                s.selected = id as usize;
                cx.notify();
            })
        })
    // [/]
}
