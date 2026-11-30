//! Snippets of the `swatch` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Entity, prelude::*};
use mk_theme::{Theme, rgb};
use mk_ui::{SwatchRow};

use super::Settings;

fn swatch(theme: &Theme, this: Entity<Settings>, accent: usize) -> impl IntoElement {
    // [swatch]
    let accents = [0x00AAFF, 0x7FCB8F, 0xBC8CE8, 0xE0B96A, 0xE8707B].map(rgb);
    SwatchRow::new("accent", theme, accents)
        .selected(Some(accent))
        .on_select(move |ix, _, cx| {
            this.update(cx, |s, cx| {
                s.accent = ix;
                cx.notify();
            })
        })
    // [/]
}
