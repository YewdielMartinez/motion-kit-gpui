//! The status line (engine.ts:428-443, css:506-531): the folder's item count, and a note (an
//! error, the selection with its size, or the cut list).

use std::collections::HashSet;

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px};
use mk_theme::Theme;

use super::super::model::{FileEntry, format_size_bytes};
use super::super::state::FrameView;

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The note of the status line: `(text, is_error)`.
pub(crate) fn status_note(
    visible: &[FileEntry],
    selection: &HashSet<SharedString>,
    cut: usize,
    error: Option<&SharedString>,
) -> Option<(SharedString, bool)> {
    if let Some(err) = error {
        return Some((err.clone(), true));
    }
    if !selection.is_empty() {
        let bytes: u64 = visible
            .iter()
            .filter(|e| !e.is_dir && selection.contains(&e.path))
            .filter_map(|e| e.size_bytes)
            .sum();
        let base = plural(selection.len(), "seleccionado", "seleccionados");
        let text = if bytes > 0 {
            format!("{base} · {}", format_size_bytes(bytes))
        } else {
            base
        };
        return Some((SharedString::from(text), false));
    }
    (cut > 0).then(|| {
        (
            SharedString::from(format!(
                "{} · pega con Ctrl+V en otra carpeta",
                plural(cut, "cortado", "cortados")
            )),
            false,
        )
    })
}

pub(crate) fn render_status(
    t: &Theme,
    folder_len: usize,
    visible: &[FileEntry],
    selection: &HashSet<SharedString>,
    frame: &FrameView,
) -> Div {
    let c = t.colors;
    let note = status_note(visible, selection, frame.cut.len(), frame.note.as_ref());
    div()
        .w_full()
        .px(px(14.0))
        .py(px(7.0))
        .border_t_1()
        .border_color(c.outline_soft)
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .text_size(px(12.0))
        .text_color(c.muted)
        .child(div().flex_none().whitespace_nowrap().child(plural(
            folder_len,
            "elemento",
            "elementos",
        )))
        .when_some(note, |d, (msg, is_err)| {
            d.child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .when(is_err, |d| {
                        d.text_color(c.error).font_weight(FontWeight::MEDIUM)
                    })
                    .child(msg),
            )
        })
}
