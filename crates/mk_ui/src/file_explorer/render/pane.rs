//! The content pane (engine.ts:258-289, css:167-251): the sort header (list only), the items in
//! a scroll area, the folder push-slide with the leaving copy, and the keyboard.

use std::collections::HashSet;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, Div, ElementId, Entity, FocusHandle, FontWeight, KeyDownEvent, SharedString,
    Stateful, canvas, div, prelude::*, px,
};
use mk_icons::{Icon, icon};

use super::super::FileExplorer;
use super::super::anim::{
    ICON_FLIP_MAX_ITEMS, PASTE_SHAKE_AMPLITUDE, REFLOW_MAX_ITEMS, folder_leaving_at,
    folder_transition_at, view_switch_icon_scale_at, view_switch_label_opacity_at,
};
use super::super::keyboard::KeyContext;
use super::super::model::{FileEntry, FileSortDir, FileSortKey, FileViewMode};
use super::super::state::{ExplorerUiState, FolderSnapshot, FrameView};
use super::item::{
    COLUMN_GAP, DATE_COLUMN, GlyphTransform, ItemCallbacks, ItemCtx, ItemLook, SIZE_COLUMN,
    entry_glyph, glyph_metrics, item_content, item_radius, item_surface, render_item,
};
use super::{GRID_GAP, LIST_GAP, PANE_PADDING};
use crate::layout_probe::{self, BoxKind};
use crate::motion::{reflow_container, shake};
use crate::scroll_area::ScrollArea;

pub(crate) struct PaneInput<'a> {
    pub(crate) props: &'a FileExplorer,
    pub(crate) ui_state: &'a Entity<ExplorerUiState>,
    pub(crate) frame: &'a FrameView,
    pub(crate) now: Instant,
    pub(crate) dir: &'a str,
    pub(crate) visible: &'a [FileEntry],
    pub(crate) visible_paths: &'a [SharedString],
    pub(crate) selection_set: &'a HashSet<SharedString>,
    pub(crate) callbacks: &'a Rc<ItemCallbacks>,
    pub(crate) focus: &'a FocusHandle,
}

/// The items container of a view: a column of rows or wrapping tiles.
fn items_container(mode: FileViewMode) -> Div {
    let base = div().w_full().p(px(PANE_PADDING)).flex();
    match mode {
        FileViewMode::List => base.flex_col().gap(px(LIST_GAP)),
        FileViewMode::Grid => base
            .flex_row()
            .flex_wrap()
            .content_start()
            .gap(px(GRID_GAP)),
    }
}

pub(crate) fn render_pane(input: PaneInput<'_>) -> Stateful<Div> {
    let PaneInput {
        props: p,
        ui_state,
        frame,
        now,
        dir,
        visible,
        visible_paths,
        selection_set,
        callbacks,
        focus,
    } = input;
    let t = p.theme;
    let c = t.colors;

    let (slide_x, fade) = folder_transition_at(
        frame.nav.map(|n| n.started_at),
        frame.nav.is_some_and(|n| n.forward),
        now,
    );
    let leaving = frame.leaving.as_ref().and_then(|l| {
        folder_leaving_at(Some(l.started_at), l.forward, now).map(|(x, alpha)| {
            div()
                .id(SharedString::new_static("fe-leaving-layer"))
                .debug_selector(|| "fe-leaving-layer".to_string())
                .absolute()
                .top_0()
                .left(px(x))
                .w_full()
                .opacity(alpha)
                .child(leaving_copy(&l.snapshot, &t))
        })
    });

    let items: AnyElement = if visible.is_empty() {
        // `[data-mk-fx-empty]` (css:433-438).
        div()
            .w_full()
            .py(px(40.0))
            .px(px(16.0))
            .text_center()
            .text_color(c.muted)
            .child("Esta carpeta está vacía")
            .into_any_element()
    } else {
        let use_item_reflow = visible.len() <= REFLOW_MAX_ITEMS && frame.view_switch_at.is_none();
        let use_icon_reflow = visible.len() <= ICON_FLIP_MAX_ITEMS && frame.nav.is_none();
        let ctx = ItemCtx {
            t: &t,
            mode: p.view_mode,
            now,
            frame,
            ui_state,
            selection_set,
            visible_paths: Rc::new(visible_paths.to_vec()),
            selection: Rc::new(
                p.selection
                    .iter()
                    .filter(|s| selection_set.contains(*s))
                    .cloned()
                    .collect(),
            ),
            callbacks: callbacks.clone(),
            read_only: p.read_only,
            label_fade: view_switch_label_opacity_at(frame.view_switch_at, now),
            icon_flip_scale: view_switch_icon_scale_at(frame.view_switch_at, p.view_mode, now),
            item_reflow: use_item_reflow.then_some(&frame.item_reflow),
            icon_reflow: use_icon_reflow.then_some(&frame.icon_reflow),
        };
        let list = items_container(p.view_mode).children(
            visible
                .iter()
                .enumerate()
                .map(|(ix, entry)| render_item(&ctx, ix, entry)),
        );
        let list = shake(list, frame.paste_shake_at, PASTE_SHAKE_AMPLITUDE).w_full();
        reflow_container(
            frame.item_reflow.clone(),
            reflow_container(frame.icon_reflow.clone(), list),
        )
        .into_any_element()
    };

    let stage = div()
        .w_full()
        .relative()
        .child(
            div()
                .w_full()
                .relative()
                .left(px(slide_x))
                .opacity(fade)
                .child(items),
        )
        .children(leaving);

    let st_bounds = ui_state.clone();
    let scroll = layout_probe::mark(
        ScrollArea::new(
            ElementId::NamedChild(Box::new(p.id.clone()), SharedString::new_static("scroll")),
            &t,
        )
        .flex_1()
        .w_full()
        .min_h_0()
        .child(stage)
        .child(
            canvas(
                move |bounds, _, cx| st_bounds.read(cx).geometry.pane_bounds.set(Some(bounds)),
                |_, (), _, _| {},
            )
            .absolute()
            .inset_0(),
        ),
        BoxKind::Region,
        "file_explorer_pane",
        false,
    );

    let keys = KeyContext {
        ui_state: ui_state.clone(),
        theme: t,
        entries: p.entries.clone(),
        visible: visible.to_vec(),
        visible_paths: visible_paths.to_vec(),
        selection: p
            .selection
            .iter()
            .filter(|s| selection_set.contains(*s))
            .cloned()
            .collect(),
        dir: SharedString::from(dir.to_string()),
        mode: p.view_mode,
        read_only: p.read_only,
        callbacks: callbacks.clone(),
        on_change: p.on_change.clone(),
    };
    div()
        .id(ElementId::NamedChild(
            Box::new(p.id.clone()),
            SharedString::new_static("main-pane"),
        ))
        .track_focus(focus)
        .flex_1()
        .min_w_0()
        .h_full()
        .min_h_0()
        .flex()
        .flex_col()
        .children((p.view_mode == FileViewMode::List).then(|| sort_header(p)))
        .child(scroll)
        .on_key_down(move |ev: &KeyDownEvent, window, cx| {
            if keys.handle(ev, window, cx) {
                cx.stop_propagation();
            }
        })
}

/// The list's sort header (engine.ts:260-275, css:175-226): the same columns as the rows; the
/// active column shows an arrow (up ascending, down descending).
fn sort_header(p: &FileExplorer) -> Div {
    let c = p.theme.colors;
    let column = |label: &'static str, key: FileSortKey, width: Option<f32>| {
        let active = p.sort_key == key;
        let next_dir = if active {
            p.sort_dir.toggle()
        } else {
            FileSortDir::Asc
        };
        let on_sort = p.on_sort.clone();
        let arrow = if p.sort_dir == FileSortDir::Asc {
            Icon::ArrowUp
        } else {
            Icon::ArrowDown
        };
        let col = div()
            .id(ElementId::Name(SharedString::from(format!(
                "{}-sort-{label}",
                p.id
            ))))
            .py(px(4.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .cursor_pointer()
            .text_size(px(12.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if active { c.text } else { c.muted })
            .on_click(move |_, window, cx| {
                if let Some(f) = &on_sort {
                    f(key, next_dir, window, cx);
                }
            })
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(label),
            )
            .when(active, |d| d.child(icon(arrow, 12.0, c.text)));
        match width {
            Some(w) => col.w(px(w)).flex_none(),
            None => col.flex_1().min_w_0(),
        }
    };
    let (_, slot) = glyph_metrics(FileViewMode::List);
    div()
        .w_full()
        .pt(px(6.0))
        .px(px(16.0))
        .pb(px(2.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(COLUMN_GAP))
        .child(div().w(px(slot)).flex_none())
        .child(column("Nombre", FileSortKey::Name, None))
        .child(column("Tamaño", FileSortKey::Size, Some(SIZE_COLUMN)))
        .child(column(
            "Modificado",
            FileSortKey::Modified,
            Some(DATE_COLUMN),
        ))
}

/// The old folder's items as they were drawn, sliding out (engine.ts:553-565).
fn leaving_copy(snap: &FolderSnapshot, t: &mk_theme::Theme) -> Div {
    let c = t.colors;
    let mode = snap.view_mode;
    let (glyph_px, slot_px) = glyph_metrics(mode);
    items_container(mode).children(snap.entries.iter().map(|entry| {
        let selected = snap.selection.contains(&entry.path);
        let (bg, fg) = if selected {
            (t.selected_fill(), t.on_selected())
        } else {
            (gpui::Rgba { a: 0.0, ..c.text }, c.text)
        };
        let content = item_content(ItemLook {
            entry,
            mode,
            fg,
            muted: c.muted,
            selected,
            label_alpha: 1.0,
            glyph: entry_glyph(entry, glyph_px, slot_px, t, GlyphTransform::default()),
            name: None,
        });
        div()
            .relative()
            .flex_none()
            .when(mode == FileViewMode::List, |d| {
                d.w_full().h(px(super::item::ROW_HEIGHT))
            })
            .when(mode == FileViewMode::Grid, |d| {
                d.w(px(super::item::TILE_WIDTH))
            })
            .child(item_surface(bg, None, item_radius(mode), 1.0))
            .child(content)
    }))
}
