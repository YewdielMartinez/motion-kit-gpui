//! `FileExplorer`: dual-pane file browser, a port of the web `file-explorer`
//! (`components/file-explorer/{engine.ts,file-explorer.css}`).
//!
//! The folder tree ([`TreeView`](crate::tree_view::TreeView)) beside the content, the path as a
//! [`Breadcrumb`](crate::breadcrumb::Breadcrumb) with the tools (up, new folder, rename, delete)
//! and a List / Grid switch, the open folder as a sortable list ([`FileViewMode::List`]) or a grid
//! of big icons ([`FileViewMode::Grid`]), and a status line.
//!
//! Motion, as in the web: opening a folder pushes the content aside (the old copy slides out and
//! fades while the new one slides in from the other side, 340 ms `SIGNATURE`; going up goes the
//! other way); switching views flies every icon to its new place (500 ms) while the texts fade in
//! again; sorting and every change glide the items to their new order (reflow) and arriving items
//! pop in; a fresh click scales the item `0.97 -> 1`; deleted items shrink out (220 ms) before the
//! change is reported; a new folder asks for its name in place and a wrong name shakes; dragging
//! lifts a card that follows the pointer and tilts with its speed, and dropping it on a folder
//! flies it in and pulses the folder. Keyboard: arrows (`Shift` extends), `Home` / `End`,
//! `Ctrl+A`, `Space`, `Enter` opens, `Backspace` goes up, `F2` renames, `Supr` deletes,
//! `Ctrl+X` / `Ctrl+V` move, and typing jumps to a name.
//!
//! The explorer is controlled: the app owns entries, folder, selection, view and sort, and
//! applies what the callbacks report.
//!
//! ```ignore
//! FileExplorer::new("files", &theme, entries)
//!     .current_dir(current_dir)
//!     .expanded(expanded)
//!     .selection(selection)
//!     .view_mode(FileViewMode::List)
//!     .on_navigate(|dir, _, cx| { /* update current_dir */ })
//!     .on_change(|change, _, cx| { /* apply entries from change */ })
//!     .h(px(340.0))
//! ```

mod anim;
mod drag;
mod keyboard;
mod model;
mod render;
mod selection;
mod state;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    App, Div, ElementId, Entity, IntoElement, RenderOnce, SharedString, StyleRefinement, Styled,
    Window, div,
};
use mk_theme::Theme;

pub use model::{
    FileChange, FileEntry, FileFamily, FileSortDir, FileSortKey, FileViewMode, create_folder_in,
    delete_entries_in, file_dirs_to_tree, file_entries_to_tree, file_extension, file_family,
    is_file_name_taken, move_entries_to, rename_entry_in, sort_file_entries, unique_file_name,
};

use crate::motion;
use model::delete_entries_in as delete_in;
use state::{DeletingState, ExplorerUiState};

type PathFn = Rc<dyn Fn(SharedString, &mut Window, &mut App) + 'static>;
type EntryFn = Rc<dyn Fn(FileEntry, &mut Window, &mut App) + 'static>;
type SelectionFn = Rc<dyn Fn(Vec<SharedString>, &mut Window, &mut App) + 'static>;
type ToggleFn = Rc<dyn Fn(SharedString, bool, &mut Window, &mut App) + 'static>;
type ViewModeFn = Rc<dyn Fn(FileViewMode, &mut Window, &mut App) + 'static>;
type SortFn = Rc<dyn Fn(FileSortKey, FileSortDir, &mut Window, &mut App) + 'static>;
type ChangeFn = Rc<dyn Fn(FileChange, &mut Window, &mut App) + 'static>;

/// Dual-pane file explorer with folder tree, breadcrumb + CRUD toolbar, sortable list / icon grid,
/// keyboard shortcuts, inline rename with `shake` validation, and status bar.
#[derive(IntoElement)]
pub struct FileExplorer {
    base: Div,
    id: ElementId,
    theme: Theme,
    root_label: SharedString,
    entries: Vec<FileEntry>,
    expanded: HashSet<SharedString>,
    selection: Vec<SharedString>,
    current_dir: SharedString,
    view_mode: FileViewMode,
    sort_key: FileSortKey,
    sort_dir: FileSortDir,
    show_tree: bool,
    read_only: bool,
    query: SharedString,
    on_select: Option<PathFn>,
    on_selection_change: Option<SelectionFn>,
    on_open: Option<EntryFn>,
    on_navigate: Option<PathFn>,
    on_toggle: Option<ToggleFn>,
    on_view_mode: Option<ViewModeFn>,
    on_sort: Option<SortFn>,
    on_change: Option<ChangeFn>,
}

impl FileExplorer {
    pub fn new(id: impl Into<ElementId>, theme: &Theme, entries: Vec<FileEntry>) -> Self {
        Self {
            base: div().flex().flex_col().min_h_0(),
            id: id.into(),
            theme: *theme,
            root_label: SharedString::new_static("Inicio"),
            entries,
            expanded: HashSet::new(),
            selection: Vec::new(),
            current_dir: SharedString::new_static(""),
            view_mode: FileViewMode::List,
            sort_key: FileSortKey::Name,
            sort_dir: FileSortDir::Asc,
            show_tree: true,
            read_only: false,
            query: SharedString::default(),
            on_select: None,
            on_selection_change: None,
            on_open: None,
            on_navigate: None,
            on_toggle: None,
            on_view_mode: None,
            on_sort: None,
            on_change: None,
        }
    }

    pub fn root_label(mut self, label: impl Into<SharedString>) -> Self {
        self.root_label = label.into();
        self
    }

    pub fn expanded(mut self, expanded: HashSet<SharedString>) -> Self {
        self.expanded = expanded;
        self
    }

    /// Single-item convenience setter (kept for compatibility with simple callers).
    pub fn selected(mut self, selected: Option<SharedString>) -> Self {
        self.selection = selected.into_iter().collect();
        self
    }

    /// Multi-item selection list.
    pub fn selection(mut self, selection: Vec<SharedString>) -> Self {
        self.selection = selection;
        self
    }

    /// Currently opened folder path (`""` for root).
    pub fn current_dir(mut self, dir: Option<SharedString>) -> Self {
        self.current_dir = dir.unwrap_or_else(|| SharedString::new_static(""));
        self
    }

    pub fn view_mode(mut self, mode: FileViewMode) -> Self {
        self.view_mode = mode;
        self
    }

    pub fn sort(mut self, key: FileSortKey, dir: FileSortDir) -> Self {
        self.sort_key = key;
        self.sort_dir = dir;
        self
    }

    pub fn show_tree(mut self, show: bool) -> Self {
        self.show_tree = show;
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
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

    pub fn on_selection_change(
        mut self,
        f: impl Fn(Vec<SharedString>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_selection_change = Some(Rc::new(f));
        self
    }

    pub fn on_open(mut self, f: impl Fn(FileEntry, &mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(f));
        self
    }

    pub fn on_navigate(
        mut self,
        f: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_navigate = Some(Rc::new(f));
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

    pub fn on_sort(
        mut self,
        f: impl Fn(FileSortKey, FileSortDir, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_sort = Some(Rc::new(f));
        self
    }

    pub fn on_change(mut self, f: impl Fn(FileChange, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl Styled for FileExplorer {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for FileExplorer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        render::render(self, window, cx)
    }
}

/// Deletes `paths`: they shrink out first (220 ms) and the change is reported when they are gone;
/// under reduced motion it is reported at once.
fn trigger_delete(
    ui_state: &Entity<ExplorerUiState>,
    paths: Vec<SharedString>,
    entries: &[FileEntry],
    on_change: Option<ChangeFn>,
    on_selection_change: Option<SelectionFn>,
    window: &mut Window,
    cx: &mut App,
) {
    if paths.is_empty() {
        return;
    }
    let updated = delete_in(entries, &paths);
    if motion::reduced_motion() {
        if let Some(f) = &on_change {
            f(
                FileChange::Delete {
                    paths,
                    entries: updated,
                },
                window,
                cx,
            );
        }
        if let Some(f) = &on_selection_change {
            f(Vec::new(), window, cx);
        }
        return;
    }
    let started = ui_state.update(cx, |st, _| {
        if st.deleting.is_some() {
            return false;
        }
        st.rename = None;
        st.deleting = Some(DeletingState {
            paths,
            started_at: motion::now(),
            updated_entries: updated,
            on_change,
            on_selection_change,
        });
        true
    });
    if started {
        window.refresh();
    }
}
