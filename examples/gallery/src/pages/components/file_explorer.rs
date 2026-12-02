//! file_explorer page.

use std::collections::HashSet;

use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};
use mk_ui::file_explorer::{FileEntry, FileExplorer, FileViewMode};

use crate::app::Gallery;
use crate::pages::P;

pub struct FileExplorerPageState {
    expanded: HashSet<SharedString>,
    selected: Option<SharedString>,
    current_dir: Option<SharedString>,
    mode: FileViewMode,
}

impl Default for FileExplorerPageState {
    fn default() -> Self {
        let mut expanded = HashSet::new();
        expanded.insert(SharedString::from("crates"));
        expanded.insert(SharedString::from("crates/mk_ui"));
        Self {
            expanded,
            selected: Some(SharedString::from("crates/mk_ui/lib.rs")),
            current_dir: Some(SharedString::from("crates/mk_ui")),
            mode: FileViewMode::Tree,
        }
    }
}

fn demo_entries() -> Vec<FileEntry> {
    vec![
        FileEntry::dir("crates", "crates").children(vec![
            FileEntry::dir("crates/mk_ui", "mk_ui").children(vec![
                FileEntry::file("crates/mk_ui/lib.rs", "lib.rs").size("6.4 KB"),
                FileEntry::file("crates/mk_ui/Cargo.toml", "Cargo.toml").size("1.1 KB"),
                FileEntry::file("crates/mk_ui/tokens.json", "tokens.json").size("24 KB"),
            ]),
            FileEntry::dir("crates/mk_icons", "mk_icons").children(vec![
                FileEntry::file("crates/mk_icons/icon.rs", "icon.rs").size("8.3 KB"),
            ]),
        ]),
        FileEntry::file("README.md", "README.md").size("4.0 KB"),
        FileEntry::file("Cargo.lock", "Cargo.lock").size("112 KB"),
    ]
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let st = g.state::<FileExplorerPageState>();
    let expanded = st.expanded.clone();
    let selected = st.selected.clone();
    let current_dir = st.current_dir.clone();
    let mode = st.mode;

    let this_sel = p.this.clone();
    let this_tog = p.this.clone();
    let this_mode = p.this.clone();
    let this_bc = p.this.clone();

    let explorer = div().w_full().child(
        FileExplorer::new("fe-demo", t, demo_entries())
            .h(px(300.0))
            .expanded(expanded)
            .selected(selected)
            .current_dir(current_dir)
            .view_mode(mode)
            .on_select(move |path, _, cx| {
                this_sel.update(cx, |g, cx| {
                    let st = g.state::<FileExplorerPageState>();
                    st.selected = Some(path);
                    cx.notify();
                });
            })
            .on_toggle(move |path, open, _, cx| {
                this_tog.update(cx, |g, cx| {
                    let st = g.state::<FileExplorerPageState>();
                    if open {
                        st.expanded.insert(path.clone());
                        st.current_dir = Some(path);
                    } else {
                        st.expanded.remove(&path);
                    }
                    cx.notify();
                });
            })
            .on_view_mode(move |m, _, cx| {
                this_mode.update(cx, |g, cx| {
                    g.state::<FileExplorerPageState>().mode = m;
                    cx.notify();
                });
            })
            .on_breadcrumb(move |path, _, cx| {
                this_bc.update(cx, |g, cx| {
                    let st = g.state::<FileExplorerPageState>();
                    st.current_dir = if path.is_empty() {
                        None
                    } else {
                        Some(path.clone())
                    };
                    st.selected = if path.is_empty() { None } else { Some(path) };
                    cx.notify();
                });
            }),
    );

    p.section_page(
        p.tr(
            "Explorador de archivos compuesto por Breadcrumb, SegmentedControl (Árbol / Cuadrícula), TreeView e iconos FileIcon por extensión.",
            "File explorer composed from Breadcrumb, SegmentedControl (Tree / Grid), TreeView, and extension-based FileIcons.",
        ),
        vec![p.example(
            p.tr("Árbol y cuadrícula", "Tree and grid"),
            None,
            explorer,
            Some("file-explorer"),
        )],
    )
}
