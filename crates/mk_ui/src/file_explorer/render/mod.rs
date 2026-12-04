//! The render pass of [`FileExplorer`]: state sync, then the bar, the tree, the content pane and
//! the status line (css:6-23: a 20 px panel on surface-1 with a hairline border).

pub(crate) mod header;
pub(crate) mod item;
pub(crate) mod pane;
pub(crate) mod status;

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{App, ElementId, Entity, SharedString, Window, div, prelude::*, px, relative};

use super::FileExplorer;
use super::drag::drag_listeners;
use super::model::{FileChange, FileEntry, file_dirs_to_tree, find_dir_entries, sort_file_entries};
use super::selection::emit_selection;
use super::state::{ExplorerUiState, Visible};
use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::motion;
use crate::tree_view::TreeView;
use item::ItemCallbacks;

/// Root corner radius (`border-radius: 20px`, css:19).
const ROOT_RADIUS: f32 = 20.0;
/// Root text size (`font-size: 0.875rem`, css:22).
const ROOT_TEXT: f32 = 14.0;
/// Padding of the content pane (`padding: 0.375rem`, css:232).
pub(crate) const PANE_PADDING: f32 = 6.0;
/// Gap between grid tiles (`gap: 0.25rem`, css:447).
pub(crate) const GRID_GAP: f32 = 4.0;
/// Gap between list rows (`gap: 2px`, css:238).
pub(crate) const LIST_GAP: f32 = 2.0;
/// The tree takes 30 % of the explorer, between 8.5rem and 13rem (css:137).
const TREE_FRACTION: f32 = 0.3;
const TREE_MIN: f32 = 136.0;
const TREE_MAX: f32 = 208.0;

/// Opens `target`. Going up (`from` is below `target`) selects the folder it came from, as the web
/// does for the up button, `Backspace` and the breadcrumb (engine.ts:567-571).
pub(crate) fn navigate_to(
    ui_state: &Entity<ExplorerUiState>,
    callbacks: &ItemCallbacks,
    target: SharedString,
    from: Option<SharedString>,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(f) = &callbacks.on_navigate {
        f(target.clone(), window, cx);
    }
    let came_from = from.and_then(|from| {
        let rest = if target.is_empty() {
            from.as_ref()
        } else {
            from.strip_prefix(target.as_ref())?.strip_prefix('/')?
        };
        let child = rest.split('/').next().filter(|s| !s.is_empty())?;
        Some(SharedString::from(super::model::join_path(&target, child)))
    });
    if let Some(back) = came_from {
        ui_state.update(cx, |st, _| st.anchor = Some(back.clone()));
        emit_selection(
            vec![back],
            &callbacks.on_selection_change,
            &callbacks.on_select,
            window,
            cx,
        );
    }
}

pub(super) fn render(p: FileExplorer, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let t = p.theme;
    let c = t.colors;
    let state_key = ElementId::NamedChild(
        Box::new(p.id.clone()),
        SharedString::new_static("fe-ui-state"),
    );
    let ui_state = window.use_keyed_state(state_key, cx, |_, _| ExplorerUiState::default());

    let dir = p.current_dir.as_ref().trim_matches('/').to_string();
    let now = motion::now();
    let folder = find_dir_entries(&p.entries, &dir).unwrap_or(&p.entries);
    let folder_len = folder.len();
    let query = p.query.trim().to_lowercase();
    let filtered: Vec<FileEntry> = folder
        .iter()
        .filter(|e| query.is_empty() || e.name.to_lowercase().contains(&query))
        .cloned()
        .collect();
    let visible = sort_file_entries(&filtered, p.sort_key, p.sort_dir);
    let visible_paths: Vec<SharedString> = visible.iter().map(|e| e.path.clone()).collect();
    let selection_set: HashSet<SharedString> = p
        .selection
        .iter()
        .filter(|s| visible_paths.contains(s))
        .cloned()
        .collect();

    let frame = ui_state.update(cx, |st, cx| {
        st.sync(
            &p,
            &Visible {
                dir: &dir,
                entries: &visible,
                selection: &selection_set,
            },
            now,
            window,
            cx,
        )
    });
    if frame.needs_frame(&visible_paths) {
        motion::request_frame(window);
    }
    if let Some(done) = frame.completed_delete.clone() {
        window.defer(cx, move |window, cx| {
            if let Some(f) = &done.on_change {
                f(
                    FileChange::Delete {
                        paths: done.paths,
                        entries: done.updated_entries,
                    },
                    window,
                    cx,
                );
            }
            if let Some(f) = &done.on_selection_change {
                f(Vec::new(), window, cx);
            }
        });
    }

    let callbacks = Rc::new(ItemCallbacks {
        on_select: p.on_select.clone(),
        on_selection_change: p.on_selection_change.clone(),
        on_open: p.on_open.clone(),
        on_navigate: p.on_navigate.clone(),
    });
    let list_focus = focus::handle(
        window,
        cx,
        &ElementId::NamedChild(Box::new(p.id.clone()), SharedString::new_static("pane")),
    );

    let header = header::render_header(&p, &ui_state, &dir, &selection_set, &callbacks);
    let side_tree = p.show_tree.then(|| side_tree(&p, &dir));
    let main_pane = pane::render_pane(pane::PaneInput {
        props: &p,
        ui_state: &ui_state,
        frame: &frame,
        now,
        dir: &dir,
        visible: &visible,
        visible_paths: &visible_paths,
        selection_set: &selection_set,
        callbacks: &callbacks,
        focus: &list_focus,
    });
    let status = status::render_status(&t, folder_len, &visible, &selection_set, &frame);

    let root_focus_id =
        ElementId::NamedChild(Box::new(p.id.clone()), SharedString::new_static("root"));
    let root = p
        .base
        .id(p.id)
        .rounded(px(ROOT_RADIUS))
        .bg(c.surface_1)
        .text_color(c.text)
        .text_size(px(ROOT_TEXT))
        .border_1()
        .border_color(c.outline_soft)
        .overflow_hidden()
        .child(header)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_row()
                .children(side_tree)
                .child(main_pane),
        )
        .child(status)
        .children(frame.drag_armed.then(|| drag_listeners(ui_state.clone())))
        .children(frame.ghost);
    let root = focus::wire(
        root,
        Some(list_focus),
        &root_focus_id,
        ROOT_RADIUS,
        t.focus_ring(),
    );
    layout_probe::mark(root, BoxKind::Region, "file_explorer", false)
}

/// The folder tree beside the content (engine.ts:351-388, css:136-147): only folders, with the
/// open folder's ancestors expanded and the open folder selected.
fn side_tree(p: &FileExplorer, dir: &str) -> gpui::Div {
    let c = p.theme.colors;
    let mut expanded = p.expanded.clone();
    expanded.insert(SharedString::new_static(""));
    let mut acc = String::new();
    for part in dir.split('/').filter(|s| !s.is_empty()) {
        if !acc.is_empty() {
            acc.push('/');
        }
        acc.push_str(part);
        expanded.insert(SharedString::from(acc.clone()));
    }
    let mut tree = TreeView::new(
        ElementId::NamedChild(Box::new(p.id.clone()), SharedString::new_static("tree")),
        &p.theme,
        file_dirs_to_tree(p.root_label.as_ref(), &p.entries),
    )
    .expanded(expanded)
    .selected(Some(SharedString::from(dir.to_string())))
    .h_full()
    .w_full()
    .rounded(px(0.0));
    if let Some(f) = p.on_navigate.clone() {
        tree = tree.on_select(move |path, w, cx| f(path, w, cx));
    }
    if let Some(f) = p.on_toggle.clone() {
        tree = tree.on_toggle(move |path, open, w, cx| f(path, open, w, cx));
    }
    div()
        .w(relative(TREE_FRACTION))
        .min_w(px(TREE_MIN))
        .max_w(px(TREE_MAX))
        .flex_none()
        .h_full()
        .min_h_0()
        .py(px(8.0))
        .px(px(6.0))
        .border_r_1()
        .border_color(c.outline_soft)
        .child(tree)
}
