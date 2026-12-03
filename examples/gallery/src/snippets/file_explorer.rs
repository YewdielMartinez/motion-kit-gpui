//! Snippets of the `file_explorer` page (compile-checked; see `snippets/mod.rs`).

use std::collections::HashSet;

use gpui::{Entity, SharedString, prelude::*, px};
use mk_theme::Theme;
use mk_ui::file_explorer::{FileEntry, FileExplorer, FileSortDir, FileSortKey, FileViewMode};

use super::Settings;

fn file_explorer(
    theme: &Theme,
    this: Entity<Settings>,
    expanded: HashSet<SharedString>,
) -> impl IntoElement {
    let this2 = this.clone();
    let this3 = this.clone();
    // [file-explorer]
    let entries = vec![FileEntry::dir("src", "src").children(vec![
        FileEntry::file("src/main.rs", "main.rs").size("1.8 KB"),
    ])];
    FileExplorer::new("files", theme, entries)
        .h(px(320.0))
        .root_label("Mi unidad")
        .expanded(expanded)
        .view_mode(FileViewMode::List)
        .sort(FileSortKey::Name, FileSortDir::Asc)
        .on_navigate(move |_, _, cx| this.update(cx, |_, cx| cx.notify()))
        .on_view_mode(move |_, _, cx| this2.update(cx, |_, cx| cx.notify()))
        .on_change(move |_, _, cx| this3.update(cx, |_, cx| cx.notify()))
    // [/]
}
