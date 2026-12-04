//! The bar (engine.ts:203-251, css:26-126): the breadcrumb, then the tools (up, new folder,
//! rename, delete) and the List / Grid switch with its sliding indicator.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{Div, ElementId, Entity, SharedString, div, prelude::*, px};
use mk_icons::Icon;

use super::super::model::{FileChange, FileViewMode, create_folder_in, find_entry, parent_dir_of};
use super::super::selection::emit_selection;
use super::super::state::ExplorerUiState;
use super::super::{FileExplorer, trigger_delete};
use super::item::ItemCallbacks;
use super::navigate_to;
use crate::breadcrumb::{Breadcrumb, BreadcrumbItem};
use crate::button::IconButton;
use crate::segmented::{Segment, SegmentedControl};

/// Tool buttons (`min-width / height: 2.25rem`, css:52-53) with 18 px icons (engine.ts:91).
const TOOL_SIZE: f32 = 36.0;
const TOOL_ICON: f32 = 18.0;
/// Name of a new folder (engine.ts:650).
const NEW_FOLDER_NAME: &str = "Nueva carpeta";

pub(crate) fn render_header(
    p: &FileExplorer,
    ui_state: &Entity<ExplorerUiState>,
    dir: &str,
    selection_set: &HashSet<SharedString>,
    callbacks: &Rc<ItemCallbacks>,
) -> Div {
    let t = p.theme;
    let c = t.colors;

    // Breadcrumb: root -> each segment of the open folder; going back selects where it came from.
    let mut crumb_paths: Vec<SharedString> = vec![SharedString::new_static("")];
    let mut crumbs = vec![BreadcrumbItem::new(p.root_label.clone()).icon(Icon::Folder)];
    let mut acc = String::new();
    for part in dir.split('/').filter(|s| !s.is_empty()) {
        if !acc.is_empty() {
            acc.push('/');
        }
        acc.push_str(part);
        crumb_paths.push(SharedString::from(acc.clone()));
        crumbs.push(BreadcrumbItem::new(SharedString::from(part.to_string())));
    }
    let st_bc = ui_state.clone();
    let cb_bc = callbacks.clone();
    let from_bc = SharedString::from(dir.to_string());
    let breadcrumb = Breadcrumb::new(
        ElementId::NamedChild(Box::new(p.id.clone()), SharedString::new_static("bc")),
        &t,
        crumbs,
    )
    .max_visible(3)
    .on_select(move |ix, window, cx| {
        if let Some(target) = crumb_paths.get(ix)
            && target != &from_bc
        {
            navigate_to(
                &st_bc,
                &cb_bc,
                target.clone(),
                Some(from_bc.clone()),
                window,
                cx,
            );
        }
    });

    let tool = |suffix: &str, icon: Icon, tooltip: &'static str| {
        IconButton::new(format!("{}-{suffix}", p.id), &t, icon)
            .size(TOOL_SIZE)
            .icon_size(TOOL_ICON)
            .tooltip(tooltip)
    };

    let st_up = ui_state.clone();
    let cb_up = callbacks.clone();
    let from_up = SharedString::from(dir.to_string());
    let parent = SharedString::from(parent_dir_of(dir).to_string());
    let up = tool("up", Icon::ArrowUp, "Subir un nivel")
        .disabled(dir.is_empty())
        .on_click(move |_, window, cx| {
            navigate_to(
                &st_up,
                &cb_up,
                parent.clone(),
                Some(from_up.clone()),
                window,
                cx,
            );
        });

    let crud = (!p.read_only).then(|| {
        let single = (selection_set.len() == 1)
            .then(|| {
                p.selection
                    .iter()
                    .find(|s| selection_set.contains(*s))
                    .cloned()
            })
            .flatten();
        let selected: Vec<SharedString> = p
            .selection
            .iter()
            .filter(|s| selection_set.contains(*s))
            .cloned()
            .collect();

        let st_new = ui_state.clone();
        let entries_new = p.entries.clone();
        let dir_new = SharedString::from(dir.to_string());
        let on_change_new = p.on_change.clone();
        let cb_new = callbacks.clone();
        let new = tool("new", Icon::FolderPlus, "Nueva carpeta").on_click(move |_, window, cx| {
            let Some((path, updated)) =
                create_folder_in(&entries_new, dir_new.as_ref(), NEW_FOLDER_NAME)
            else {
                return;
            };
            let name = find_entry(&updated, path.as_ref())
                .map(|e| e.name.clone())
                .unwrap_or_else(|| SharedString::new_static(NEW_FOLDER_NAME));
            // The new folder grows in (the reflow's entering pop) and asks for its name at once.
            st_new.update(cx, |st, cx| {
                {
                    let mut ctx = st.rename_ctx.borrow_mut();
                    ctx.entries = updated.clone();
                    ctx.target_path = path.clone();
                    ctx.parent_dir = dir_new.clone();
                    ctx.original_name = name.clone();
                }
                st.anchor = Some(path.clone());
                st.begin_rename(path.clone(), name, t, window, cx);
            });
            if let Some(f) = &on_change_new {
                f(
                    FileChange::Create {
                        path: path.clone(),
                        parent: dir_new.clone(),
                        entries: updated,
                    },
                    window,
                    cx,
                );
            }
            emit_selection(
                vec![path],
                &cb_new.on_selection_change,
                &cb_new.on_select,
                window,
                cx,
            );
        });

        let st_ren = ui_state.clone();
        let entries_ren = p.entries.clone();
        let single_ren = single.clone();
        let rename = tool("ren", Icon::Edit, "Renombrar (F2)")
            .disabled(single.is_none())
            .on_click(move |_, window, cx| {
                if let Some(target) = &single_ren
                    && let Some(entry) = find_entry(&entries_ren, target.as_ref())
                {
                    let name = entry.name.clone();
                    st_ren.update(cx, |st, cx| {
                        st.begin_rename(target.clone(), name, t, window, cx);
                    });
                }
            });

        let st_del = ui_state.clone();
        let entries_del = p.entries.clone();
        let on_change_del = p.on_change.clone();
        let on_sel_del = p.on_selection_change.clone();
        let has_selection = !selected.is_empty();
        let delete = tool("del", Icon::Trash, "Eliminar (Supr)")
            .disabled(!has_selection)
            .on_click(move |_, window, cx| {
                trigger_delete(
                    &st_del,
                    selected.clone(),
                    &entries_del,
                    on_change_del.clone(),
                    on_sel_del.clone(),
                    window,
                    cx,
                );
            });
        [new, rename, delete]
    });

    let on_mode = p.on_view_mode.clone();
    let mode_switch = SegmentedControl::new(
        SharedString::from(format!("{}-mode", p.id)),
        &t,
        vec![
            Segment::new("Lista").icon(Icon::List),
            Segment::new("Cuadrícula").icon(Icon::Grid),
        ],
    )
    .compact(true)
    .track(c.surface_3)
    .selected(match p.view_mode {
        FileViewMode::List => 0,
        FileViewMode::Grid => 1,
    })
    .on_change(move |ix, window, cx| {
        if let Some(f) = &on_mode {
            let next = if ix == 0 {
                FileViewMode::List
            } else {
                FileViewMode::Grid
            };
            f(next, window, cx);
        }
    });

    div()
        .w_full()
        .pl(px(14.0))
        .pr(px(8.0))
        .py(px(8.0))
        .border_b_1()
        .border_color(c.outline_soft)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(div().flex_1().min_w_0().child(breadcrumb))
        .child(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(2.0))
                .child(up)
                .children(crud.into_iter().flatten())
                .child(div().ml(px(4.0)).child(mode_switch)),
        )
}
