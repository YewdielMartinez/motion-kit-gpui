//! The code shown in the gallery. Every snippet is real code that compiles with the crate (so it
//! can never drift from the API): the text between `// [key]` and `// [/]` is what the page shows,
//! extracted from the module's own source by [`crate::code::snippet`].
//!
//! One module per page (`snippets/<page>.rs`). To add the snippets of a new page: create its file
//! with `// [key]` ... `// [/]` blocks inside functions that are never called (they exist to be
//! type-checked), add the module name to the list below and the keys to the page's registry entry
//! (`pages/registry.rs`, `.snippets(&[...])`); the tests check that every key exists and that no key
//! is repeated.
#![allow(dead_code, clippy::unwrap_used)]

use gpui::{Context, IntoElement, Render, Window, div};

/// The view the stateful snippets update (`this: Entity<Settings>`).
pub struct Settings {
    dark: bool,
    volume: f32,
    accent: usize,
    density: usize,
    agreed: bool,
    open: bool,
    selected: usize,
}

impl Render for Settings {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Declares the snippet modules and the table of their sources (`include_str!` of each file).
macro_rules! snippet_modules {
    ($($m:ident),* $(,)?) => {
        $(mod $m;)*
        /// The source text of every snippet module, searched by `code::snippet`.
        pub const SOURCES: &[&str] = &[$(include_str!(concat!(stringify!($m), ".rs"))),*];
    };
}

snippet_modules! {
    colors,
    typography,
    spacing,
    radii,
    motion,
    icons,
    button,
    action_button,
    pill,
    icon_button,
    chip,
    segmented,
    tabs,
    toggle,
    slider,
    swatch,
    checkbox,
    select,
    text_field,
    tooltip,
    popover,
    menu,
    context_menu,
    dialog,
    drawer,
    toast,
    list,
    setting_row,
    card,
    meter,
    status,
    empty_state,
    drop_zone,
    focus_card,
    selectable_text,
    panels,
}
