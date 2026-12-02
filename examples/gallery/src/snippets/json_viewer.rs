//! Snippets of the `json_viewer` page (compile-checked; see `snippets/mod.rs`).

use std::collections::HashSet;

use gpui::{Entity, SharedString, prelude::*};
use mk_theme::Theme;
use mk_ui::json_viewer::JsonViewer;

use super::Settings;

fn json_viewer(
    theme: &Theme,
    this: Entity<Settings>,
    expanded: HashSet<SharedString>,
) -> impl IntoElement {
    let this2 = this.clone();
    // [json-viewer]
    JsonViewer::parse("payload", theme, r#"{"ok": true, "count": 42}"#)
        .expanded(expanded)
        .copyable(true)
        .on_toggle(move |_, _, _, cx| this.update(cx, |_, cx| cx.notify()))
        .on_select(move |_, _, cx| this2.update(cx, |_, cx| cx.notify()))
    // [/]
}
