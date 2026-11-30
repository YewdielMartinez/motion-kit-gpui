//! Snippets of the `selectable_text` page (compile-checked; see `snippets/mod.rs`).

use gpui::{App, prelude::*};
use mk_theme::{Theme};
use mk_ui::{Gap, Segments, SelectableText, SelectionGroup};

fn selectable(theme: &Theme, cx: &mut App) -> impl IntoElement {
    // [selectable-text]
    let group = SelectionGroup::new(cx); // guárdalo en el estado de la vista
    let mut segs = Segments::new();
    let a = segs.push("Primer párrafo seleccionable.", Gap::Block);
    let b = segs.push("Segundo párrafo: Ctrl+A, Ctrl+C.", Gap::Block);
    group.set_segments(segs);
    group
        .container("msg-1", theme)
        .child(SelectableText::new(
            &group,
            a,
            "Primer párrafo seleccionable.",
        ))
        .child(SelectableText::new(
            &group,
            b,
            "Segundo párrafo: Ctrl+A, Ctrl+C.",
        ))
    // [/]
}
