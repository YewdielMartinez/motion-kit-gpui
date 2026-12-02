//! `FileExplorer`: project file browser built on [`TreeView`](crate::tree_view::TreeView),
//! [`Breadcrumb`](crate::breadcrumb::Breadcrumb), and [`mk_icons::FileIcon`] with tree and grid
//! view modes.
//!
//! ```ignore
//! FileExplorer::new("files", &theme, entries)
//!     .expanded(expanded)
//!     .selected(selected)
//!     .view_mode(FileViewMode::Tree)
//!     .on_select(|path, _, cx| { /* open file */ })
//!     .on_toggle(|path, open, _, cx| { /* toggle folder */ })
//!     .h(px(320.0))
//! ```

use std::collections::HashSet;
use std::path::Path;
use std::rc::Rc;

use gpui::{
    App, Div, ElementId, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString,
    StyleRefinement, Styled, Window, div, prelude::*, px,
};
use mk_icons::{FileIcon, Icon, file_icon, icon};
use mk_theme::Theme;

use crate::breadcrumb::{Breadcrumb, BreadcrumbItem};
use crate::empty_state::EmptyState;
use crate::layout_probe::{self, BoxKind};
use crate::motion::{Interaction, state_layer};
use crate::segmented::{Segment, SegmentedControl};
use crate::tree_view::{TreeNode, TreeView};

type PathFn = Rc<dyn Fn(SharedString, &mut Window, &mut App) + 'static>;
type ToggleFn = Rc<dyn Fn(SharedString, bool, &mut Window, &mut App) + 'static>;
type ViewModeFn = Rc<dyn Fn(FileViewMode, &mut Window, &mut App) + 'static>;

/// Display mode of [`FileExplorer`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileViewMode {
    #[default]
    Tree,
    Grid,
}

/// One file or directory entry inside [`FileExplorer`].
#[derive(Clone, Debug)]
pub struct FileEntry {
    pub path: SharedString,
    pub name: SharedString,
    pub is_dir: bool,
    pub size: Option<SharedString>,
    pub modified: Option<SharedString>,
    pub children: Vec<FileEntry>,
}

impl FileEntry {
    pub fn file(path: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            path: path.into(),
            name: name.into(),
            is_dir: false,
            size: None,
            modified: None,
            children: Vec::new(),
        }
    }

    pub fn dir(path: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            path: path.into(),
            name: name.into(),
            is_dir: true,
            size: None,
            modified: None,
            children: Vec::new(),
        }
    }

    pub fn size(mut self, size: impl Into<SharedString>) -> Self {
        self.size = Some(size.into());
        self
    }

    pub fn modified(mut self, modified: impl Into<SharedString>) -> Self {
        self.modified = Some(modified.into());
        self
    }

    pub fn children(mut self, children: Vec<FileEntry>) -> Self {
        self.children = children;
        self
    }
}

/// Converts [`FileEntry`] hierarchies into [`TreeNode`] items, assigning folder icons to
/// directories and [`FileIcon::for_path`] to files.
///
/// ```
/// use mk_icons::FileIcon;
/// use mk_ui::file_explorer::{FileEntry, file_entries_to_tree};
///
/// let entries = vec![FileEntry::dir("src", "src").children(vec![
///     FileEntry::file("src/main.rs", "main.rs").size("1.2 KB"),
/// ])];
/// let nodes = file_entries_to_tree(&entries);
/// assert_eq!(nodes.len(), 1);
/// assert_eq!(nodes[0].children[0].file_icon, Some(FileIcon::Rust));
/// ```
pub fn file_entries_to_tree(entries: &[FileEntry]) -> Vec<TreeNode> {
    entries
        .iter()
        .map(|entry| {
            let mut node = TreeNode::new(entry.path.clone(), entry.name.clone());
            if entry.is_dir {
                node = node.icon(Icon::Folder);
            } else {
                node = node.file_icon(FileIcon::for_path(Path::new(entry.name.as_ref())));
            }
            if let Some(size) = &entry.size {
                node = node.meta(size.clone());
            }
            if !entry.children.is_empty() {
                node = node.children(file_entries_to_tree(&entry.children));
            }
            node
        })
        .collect()
}

fn find_dir_entries<'a>(entries: &'a [FileEntry], path: &str) -> Option<&'a [FileEntry]> {
    for e in entries {
        if e.is_dir && e.path.as_ref() == path {
            return Some(&e.children);
        }
        if let Some(found) = find_dir_entries(&e.children, path) {
            return Some(found);
        }
    }
    None
}

fn flatten_grid_matches<'a>(
    entries: &'a [FileEntry],
    query_lower: &str,
    out: &mut Vec<&'a FileEntry>,
) {
    for e in entries {
        if query_lower.is_empty() || e.name.to_lowercase().contains(query_lower) {
            out.push(e);
        }
        if !query_lower.is_empty() {
            flatten_grid_matches(&e.children, query_lower, out);
        }
    }
}

/// File explorer combining [`Breadcrumb`](crate::breadcrumb::Breadcrumb), view-mode switcher,
/// and [`TreeView`] / grid view.
#[derive(IntoElement)]
pub struct FileExplorer {
    base: Div,
    id: ElementId,
    theme: Theme,
    entries: Vec<FileEntry>,
    expanded: HashSet<SharedString>,
    selected: Option<SharedString>,
    current_dir: Option<SharedString>,
    view_mode: FileViewMode,
    query: SharedString,
    on_select: Option<PathFn>,
    on_toggle: Option<ToggleFn>,
    on_view_mode: Option<ViewModeFn>,
    on_breadcrumb: Option<PathFn>,
}

impl FileExplorer {
    pub fn new(id: impl Into<ElementId>, theme: &Theme, entries: Vec<FileEntry>) -> Self {
        Self {
            base: div().flex().flex_col().min_h_0(),
            id: id.into(),
            theme: *theme,
            entries,
            expanded: HashSet::new(),
            selected: None,
            current_dir: None,
            view_mode: FileViewMode::Tree,
            query: SharedString::default(),
            on_select: None,
            on_toggle: None,
            on_view_mode: None,
            on_breadcrumb: None,
        }
    }

    pub fn expanded(mut self, expanded: HashSet<SharedString>) -> Self {
        self.expanded = expanded;
        self
    }

    pub fn selected(mut self, selected: Option<SharedString>) -> Self {
        self.selected = selected;
        self
    }

    pub fn current_dir(mut self, dir: Option<SharedString>) -> Self {
        self.current_dir = dir;
        self
    }

    pub fn view_mode(mut self, mode: FileViewMode) -> Self {
        self.view_mode = mode;
        self
    }

    pub fn query(mut self, query: impl Into<SharedString>) -> Self {
        self.query = query.into();
        self
    }

    pub fn on_select(mut self, f: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn on_toggle(
        mut self,
        f: impl Fn(SharedString, bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    pub fn on_view_mode(
        mut self,
        f: impl Fn(FileViewMode, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_view_mode = Some(Rc::new(f));
        self
    }

    pub fn on_breadcrumb(
        mut self,
        f: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_breadcrumb = Some(Rc::new(f));
        self
    }
}

impl Styled for FileExplorer {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for FileExplorer {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let t = self.theme;
        let c = t.colors;

        let active_path: &str = self
            .selected
            .as_ref()
            .or(self.current_dir.as_ref())
            .map_or("", |s| s.as_ref());
        let mut crumb_paths: Vec<SharedString> = vec![SharedString::new_static("")];
        let mut crumb_items = vec![BreadcrumbItem::new("root").icon(Icon::Folder)];
        if !active_path.is_empty() {
            let mut acc = String::new();
            for part in active_path.split('/').filter(|p| !p.is_empty()) {
                if !acc.is_empty() {
                    acc.push('/');
                }
                acc.push_str(part);
                crumb_paths.push(SharedString::from(acc.clone()));
                crumb_items.push(BreadcrumbItem::new(SharedString::from(part.to_string())));
            }
        }

        let bc_paths = Rc::new(crumb_paths);
        let on_bc = self.on_breadcrumb.clone();
        let bc = Breadcrumb::new(
            ElementId::NamedChild(Box::new(self.id.clone()), SharedString::new_static("bc")),
            &t,
            crumb_items,
        )
        .max_visible(4)
        .on_select(move |ix, window, cx| {
            if let Some(p) = bc_paths.get(ix)
                && let Some(f) = &on_bc
            {
                f(p.clone(), window, cx);
            }
        });

        let mode_ix = match self.view_mode {
            FileViewMode::Tree => 0,
            FileViewMode::Grid => 1,
        };
        let on_mode = self.on_view_mode.clone();
        let mode_switch = SegmentedControl::new(
            SharedString::from(format!("{}-mode", self.id)),
            &t,
            vec![
                Segment::new("Árbol").icon(Icon::List),
                Segment::new("Cuadrícula").icon(Icon::Grid),
            ],
        )
        .selected(mode_ix)
        .on_change(move |ix, window, cx| {
            if let Some(f) = &on_mode {
                let next = if ix == 0 {
                    FileViewMode::Tree
                } else {
                    FileViewMode::Grid
                };
                f(next, window, cx);
            }
        });

        let header = div()
            .w_full()
            .px(px(10.0))
            .py(px(8.0))
            .bg(c.surface_2)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(div().flex_1().min_w_0().child(bc))
            .child(div().flex_none().child(mode_switch));

        let body = match self.view_mode {
            FileViewMode::Tree => {
                let nodes = file_entries_to_tree(&self.entries);
                let mut tv = TreeView::new(
                    ElementId::NamedChild(
                        Box::new(self.id.clone()),
                        SharedString::new_static("tree"),
                    ),
                    &t,
                    nodes,
                )
                .expanded(self.expanded)
                .selected(self.selected)
                .query(self.query)
                .flex_1()
                .w_full();
                if let Some(f) = self.on_select {
                    tv = tv.on_select(move |p, w, cx| f(p, w, cx));
                }
                if let Some(f) = self.on_toggle {
                    tv = tv.on_toggle(move |p, open, w, cx| f(p, open, w, cx));
                }
                tv.into_any_element()
            }
            FileViewMode::Grid => {
                let slice: &[FileEntry] = self
                    .current_dir
                    .as_ref()
                    .map(|d| d.as_ref())
                    .filter(|d| !d.is_empty())
                    .and_then(|d| find_dir_entries(&self.entries, d))
                    .unwrap_or(&self.entries);
                let q = self.query.trim().to_lowercase();
                let mut visible = Vec::new();
                flatten_grid_matches(slice, &q, &mut visible);

                if visible.is_empty() {
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(EmptyState::new(&t, "Carpeta vacía").icon(Icon::Folder))
                        .into_any_element()
                } else {
                    let on_sel = self.on_select.clone();
                    let sel = self.selected.clone();
                    div()
                        .flex_1()
                        .p(px(10.0))
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .content_start()
                        .gap(px(8.0))
                        .children(visible.into_iter().enumerate().map(|(ix, entry)| {
                            let is_sel = sel.as_ref().is_some_and(|s| s == &entry.path);
                            let bg = if is_sel {
                                t.selected_fill()
                            } else {
                                c.surface_2
                            };
                            let fg = if is_sel { t.on_selected() } else { c.text };
                            let hover_bg = state_layer(bg, fg, Interaction::Hover);
                            let path = entry.path.clone();
                            let on_sel = on_sel.clone();
                            let glyph = if entry.is_dir {
                                icon(Icon::Folder, 24.0, if is_sel { fg } else { c.accent })
                                    .into_any_element()
                            } else {
                                file_icon(
                                    FileIcon::for_path(Path::new(entry.name.as_ref())),
                                    24.0,
                                    fg,
                                )
                                .into_any_element()
                            };
                            let card = div()
                                .id(ElementId::Name(SharedString::from(format!(
                                    "fe-card-{ix}-{}",
                                    entry.path
                                ))))
                                .w(px(116.0))
                                .p(px(10.0))
                                .rounded(px(10.0))
                                .bg(bg)
                                .text_color(fg)
                                .cursor_pointer()
                                .hover(move |s| s.bg(hover_bg))
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(6.0))
                                .child(glyph)
                                .child(
                                    div()
                                        .w_full()
                                        .text_center()
                                        .text_size(px(12.0))
                                        .when(is_sel, |d| d.font_weight(FontWeight::MEDIUM))
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(entry.name.clone()),
                                )
                                .when_some(entry.size.clone(), |d, sz| {
                                    d.child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(if is_sel { fg } else { c.muted })
                                            .whitespace_nowrap()
                                            .child(sz),
                                    )
                                })
                                .on_click(move |_, window, cx| {
                                    if let Some(f) = &on_sel {
                                        f(path.clone(), window, cx);
                                    }
                                });
                            layout_probe::mark(
                                card,
                                BoxKind::Widget,
                                format!("fe-card-{ix}"),
                                false,
                            )
                        }))
                        .into_any_element()
                }
            }
        };

        layout_probe::mark(
            self.base
                .id(self.id)
                .rounded(px(12.0))
                .bg(c.surface_1)
                .border_1()
                .border_color(c.outline_soft)
                .overflow_hidden()
                .child(header)
                .child(body),
            BoxKind::Region,
            "file_explorer",
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, TestAppContext};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{assert_idle, reduced_motion_override};
    use crate::testing::open_window;

    fn sample_entries() -> Vec<FileEntry> {
        vec![
            FileEntry::dir("crates", "crates").children(vec![
                FileEntry::file("crates/lib.rs", "lib.rs").size("3.4 KB"),
                FileEntry::file("crates/Cargo.toml", "Cargo.toml").size("0.8 KB"),
            ]),
            FileEntry::file("README.md", "README.md").size("2.1 KB"),
        ]
    }

    #[test]
    fn converts_entries_with_file_icons() {
        let nodes = file_entries_to_tree(&sample_entries());
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].icon, Some(Icon::Folder));
        assert_eq!(nodes[0].children[0].file_icon, Some(FileIcon::Rust));
        assert_eq!(nodes[1].file_icon, Some(FileIcon::Markdown));
    }

    struct ExplorerHarness {
        mode: FileViewMode,
    }

    impl gpui::Render for ExplorerHarness {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            let mut expanded = HashSet::new();
            expanded.insert(SharedString::from("crates"));
            layout_probe::mark(
                div().size_full().p(px(12.0)).child(
                    FileExplorer::new("fe-test", &theme, sample_entries())
                        .h(px(260.0))
                        .expanded(expanded)
                        .selected(Some(SharedString::from("crates/lib.rs")))
                        .view_mode(self.mode),
                ),
                BoxKind::Region,
                "root",
                false,
            )
        }
    }

    #[gpui::test]
    fn tree_and_grid_modes_are_idle_and_pass_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        for mode in [FileViewMode::Tree, FileViewMode::Grid] {
            let (_, vcx) = open_window(cx, move |_, _| ExplorerHarness { mode });
            assert_idle(vcx);
            let frame = measure(vcx, 600.0, 320.0);
            let mut bad = Vec::new();
            let at = |s: &str| s.to_string();
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "root", &["root"], &mut bad);
            assert!(bad.is_empty(), "mode {mode:?} layout issues: {bad:?}");
        }
    }
}
