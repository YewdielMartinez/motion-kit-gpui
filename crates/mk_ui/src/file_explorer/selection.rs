//! Selection rules of [`FileExplorer`](super::FileExplorer) (engine.ts:503-543, 821-841): a click
//! selects one item, `Ctrl` / `⌘` toggles, `Shift` takes the range from the anchor (with `Ctrl`
//! it adds the range). Pure functions: the caller stores the returned anchor.

use gpui::{App, SharedString, Window};

use super::{PathFn, SelectionFn};

/// Result of a selection gesture: the new selection and the new anchor (`None`: keep it).
#[derive(Debug, PartialEq)]
pub(crate) struct SelectionChange {
    pub(crate) selection: Vec<SharedString>,
    pub(crate) anchor: Option<SharedString>,
}

/// The selection after clicking `clicked` among `visible` (in display order).
pub(crate) fn click_selection(
    anchor: Option<&SharedString>,
    clicked: &SharedString,
    visible: &[SharedString],
    current: &[SharedString],
    ctrl: bool,
    shift: bool,
) -> SelectionChange {
    if shift
        && let Some(anchor) = anchor
        && let Some(range) = range_between(visible, anchor, clicked)
    {
        let selection = if ctrl {
            let mut out = current.to_vec();
            for p in range {
                if !out.contains(&p) {
                    out.push(p);
                }
            }
            out
        } else {
            range
        };
        return SelectionChange {
            selection,
            anchor: None,
        };
    }
    let selection = if ctrl {
        toggled(current, clicked)
    } else {
        vec![clicked.clone()]
    };
    SelectionChange {
        selection,
        anchor: Some(clicked.clone()),
    }
}

/// `current` with `path` added, or removed if it was there.
pub(crate) fn toggled(current: &[SharedString], path: &SharedString) -> Vec<SharedString> {
    let mut out = current.to_vec();
    if let Some(pos) = out.iter().position(|p| p == path) {
        out.remove(pos);
    } else {
        out.push(path.clone());
    }
    out
}

/// The items from `from` to `to` (both included, in display order); `None` if either is missing.
pub(crate) fn range_between(
    visible: &[SharedString],
    from: &SharedString,
    to: &SharedString,
) -> Option<Vec<SharedString>> {
    let a = visible.iter().position(|p| p == from)?;
    let b = visible.iter().position(|p| p == to)?;
    Some(visible[a.min(b)..=a.max(b)].to_vec())
}

/// Tells the app about a new selection (`on_selection_change`, then `on_select` with the first).
pub(crate) fn emit_selection(
    next: Vec<SharedString>,
    on_selection_change: &Option<SelectionFn>,
    on_select: &Option<PathFn>,
    window: &mut Window,
    cx: &mut App,
) {
    let first = next.first().cloned();
    if let Some(f) = on_selection_change {
        f(next, window, cx);
    }
    if let Some(f) = on_select
        && let Some(first) = first
    {
        f(first, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[&str]) -> Vec<SharedString> {
        v.iter()
            .map(|s| SharedString::from(s.to_string()))
            .collect()
    }

    #[test]
    fn click_ctrl_and_shift_follow_the_web_rules() {
        let vis = ids(&["a", "b", "c", "d"]);
        let b = SharedString::from("b");
        let d = SharedString::from("d");
        let plain = click_selection(None, &b, &vis, &ids(&["a"]), false, false);
        assert_eq!(plain.selection, ids(&["b"]));
        assert_eq!(plain.anchor, Some(b.clone()));

        let toggle = click_selection(None, &b, &vis, &ids(&["a", "b"]), true, false);
        assert_eq!(toggle.selection, ids(&["a"]));

        let range = click_selection(Some(&b), &d, &vis, &ids(&["b"]), false, true);
        assert_eq!(range.selection, ids(&["b", "c", "d"]));
        assert_eq!(range.anchor, None, "a range keeps the anchor");

        let add = click_selection(Some(&b), &d, &vis, &ids(&["a"]), true, true);
        assert_eq!(add.selection, ids(&["a", "b", "c", "d"]));
    }
}
