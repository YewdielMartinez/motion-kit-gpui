//! Keyboard of the content pane (engine.ts:1063-1181): arrows (`Shift` extends; the grid steps a
//! row by its column count), `Home` / `End`, `Enter` opens, `Backspace` / `Alt+Up` go up, `F2`
//! renames, `Supr` deletes, `Escape` cancels a drag, clears the cut list or the selection,
//! `Space` selects (`Ctrl+Space` toggles), `Ctrl+A` / `Ctrl+X` / `Ctrl+V`, and typing jumps to the
//! next name that starts with what was typed.

use std::rc::Rc;

use gpui::{App, Entity, KeyDownEvent, SharedString, Window};
use mk_theme::Theme;

use super::anim::TYPE_AHEAD_WINDOW;
use super::drag::cancel_drag;
use super::model::{FileChange, FileEntry, FileViewMode, find_dir_entries, move_entries_to};
use super::render::item::{ItemCallbacks, TILE_WIDTH, open_entry};
use super::render::{GRID_GAP, PANE_PADDING, navigate_to};
use super::selection::{emit_selection, range_between, toggled};
use super::state::{ExplorerUiState, TypeAhead};
use super::{ChangeFn, trigger_delete};
use crate::motion;

/// Everything the key handler needs from the render that built it.
pub(crate) struct KeyContext {
    pub(crate) ui_state: Entity<ExplorerUiState>,
    pub(crate) theme: Theme,
    pub(crate) entries: Vec<FileEntry>,
    pub(crate) visible: Vec<FileEntry>,
    pub(crate) visible_paths: Vec<SharedString>,
    pub(crate) selection: Vec<SharedString>,
    pub(crate) dir: SharedString,
    pub(crate) mode: FileViewMode,
    pub(crate) read_only: bool,
    pub(crate) callbacks: Rc<ItemCallbacks>,
    pub(crate) on_change: Option<ChangeFn>,
}

/// Items per grid row for a pane `width` wide (fixed tiles wrapping with a 4 px gap).
pub(crate) fn grid_columns(width: f32) -> usize {
    let inner = width - PANE_PADDING * 2.0;
    (((inner + GRID_GAP) / (TILE_WIDTH + GRID_GAP)).floor() as usize).max(1)
}

impl KeyContext {
    fn columns(&self, cx: &App) -> usize {
        match self.mode {
            FileViewMode::List => 1,
            FileViewMode::Grid => self
                .ui_state
                .read(cx)
                .geometry
                .pane_bounds
                .get()
                .map_or(1, |b| grid_columns(f32::from(b.size.width))),
        }
    }

    fn current_index(&self) -> Option<usize> {
        self.selection
            .first()
            .and_then(|s| self.visible_paths.iter().position(|p| p == s))
    }

    fn emit(&self, next: Vec<SharedString>, window: &mut Window, cx: &mut App) {
        emit_selection(
            next,
            &self.callbacks.on_selection_change,
            &self.callbacks.on_select,
            window,
            cx,
        );
    }

    /// Moves to item `next` (clamped); `Shift` extends from the anchor, `Ctrl` alone keeps the
    /// selection (engine.ts:1082-1093).
    fn go(&self, next: isize, shift: bool, ctrl: bool, window: &mut Window, cx: &mut App) {
        let Some(last) = self.visible_paths.len().checked_sub(1) else {
            return;
        };
        let ix = next.clamp(0, last as isize) as usize;
        let target = self.visible_paths[ix].clone();
        if shift {
            let anchor = self
                .ui_state
                .read(cx)
                .anchor
                .clone()
                .or_else(|| self.selection.first().cloned())
                .unwrap_or_else(|| target.clone());
            let range = range_between(&self.visible_paths, &anchor, &target)
                .unwrap_or_else(|| vec![target.clone()]);
            let next = if ctrl {
                let mut out = self.selection.clone();
                out.extend(range.into_iter().filter(|p| !self.selection.contains(p)));
                out
            } else {
                range
            };
            self.emit(next, window, cx);
        } else if !ctrl {
            self.ui_state
                .update(cx, |st, _| st.anchor = Some(target.clone()));
            self.emit(vec![target], window, cx);
        }
    }

    fn go_up(&self, window: &mut Window, cx: &mut App) {
        if self.dir.is_empty() {
            return;
        }
        let parent = super::model::parent_dir_of(self.dir.as_ref()).to_string();
        navigate_to(
            &self.ui_state,
            &self.callbacks,
            SharedString::from(parent),
            Some(self.dir.clone()),
            window,
            cx,
        );
    }

    /// Type-ahead: jumps to the next name starting with the typed prefix (engine.ts:1171-1180).
    fn type_ahead(&self, letter: &str, window: &mut Window, cx: &mut App) {
        let now = motion::now();
        let typed = self.ui_state.update(cx, |st, _| {
            let typed = match &st.type_ahead {
                Some(ta) if now.saturating_duration_since(ta.at) <= TYPE_AHEAD_WINDOW => {
                    format!("{}{letter}", ta.typed)
                }
                _ => letter.to_string(),
            };
            st.type_ahead = Some(TypeAhead {
                typed: typed.clone(),
                at: now,
            });
            typed
        });
        let index = self.current_index().map_or(-1, |i| i as isize);
        let start = (index + if typed.chars().count() == 1 { 1 } else { 0 }).max(0) as usize;
        let n = self.visible.len();
        let found = (0..n)
            .map(|k| (start + k) % n.max(1))
            .find(|&i| self.visible[i].name.to_lowercase().starts_with(&typed));
        if let Some(i) = found {
            self.go(i as isize, false, false, window, cx);
        }
    }

    /// Handles a key; returns whether it was used.
    pub(crate) fn handle(&self, ev: &KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
        if self.ui_state.read(cx).rename.is_some() {
            return false;
        }
        let mods = ev.keystroke.modifiers;
        let cmd = mods.control || mods.platform;
        let shift = mods.shift;
        let key = ev.keystroke.key.as_str();
        let index = self.current_index();
        let at = |delta: isize| index.map_or(0, |i| i as isize + delta);
        let step = self.columns(cx) as isize;
        let grid = self.mode == FileViewMode::Grid;
        let has_items = !self.visible_paths.is_empty();
        match key {
            "down" if has_items => self.go(at(step), shift, cmd, window, cx),
            "up" if mods.alt => self.go_up(window, cx),
            "up" if has_items => self.go(
                index.map_or(0, |i| i as isize - step),
                shift,
                cmd,
                window,
                cx,
            ),
            "right" if grid && has_items => self.go(at(1), shift, cmd, window, cx),
            "left" if grid && has_items => {
                self.go(index.map_or(0, |i| i as isize - 1), shift, cmd, window, cx)
            }
            "home" if has_items => self.go(0, shift, cmd, window, cx),
            "end" if has_items => self.go(
                self.visible_paths.len() as isize - 1,
                shift,
                cmd,
                window,
                cx,
            ),
            "enter" => {
                let Some(entry) = index.and_then(|i| self.visible.get(i)) else {
                    return false;
                };
                open_entry(&self.ui_state, entry, &self.callbacks, window, cx);
            }
            "backspace" => self.go_up(window, cx),
            "f2" if !self.read_only => {
                let [target] = self.selection.as_slice() else {
                    return false;
                };
                let Some(entry) = self.visible.iter().find(|e| &e.path == target) else {
                    return false;
                };
                let (path, name, theme) = (target.clone(), entry.name.clone(), self.theme);
                self.ui_state
                    .update(cx, |st, cx| st.begin_rename(path, name, theme, window, cx));
            }
            "delete" if !self.read_only && !self.selection.is_empty() => {
                trigger_delete(
                    &self.ui_state,
                    self.selection.clone(),
                    &self.entries,
                    self.on_change.clone(),
                    self.callbacks.on_selection_change.clone(),
                    window,
                    cx,
                );
            }
            "escape" => {
                if self.ui_state.update(cx, |st, _| cancel_drag(st)) {
                    window.refresh();
                    return true;
                }
                let had_cut = self.ui_state.update(cx, |st, _| {
                    st.note = None;
                    !std::mem::take(&mut st.cut).is_empty()
                });
                if !had_cut && !self.selection.is_empty() {
                    self.emit(Vec::new(), window, cx);
                }
                window.refresh();
            }
            "space" => {
                let Some(target) = index.and_then(|i| self.visible_paths.get(i)).cloned() else {
                    return false;
                };
                let next = if cmd {
                    toggled(&self.selection, &target)
                } else {
                    vec![target.clone()]
                };
                self.ui_state.update(cx, |st, _| st.anchor = Some(target));
                self.emit(next, window, cx);
            }
            "a" if cmd => {
                self.ui_state
                    .update(cx, |st, _| st.anchor = self.visible_paths.first().cloned());
                self.emit(self.visible_paths.clone(), window, cx);
            }
            "x" if cmd && !self.read_only && !self.selection.is_empty() => {
                self.ui_state.update(cx, |st, _| {
                    st.cut = self.selection.clone();
                    st.note = None;
                });
                window.refresh();
            }
            "v" if cmd && !self.read_only => self.paste(window, cx),
            _ => {
                let single =
                    ev.keystroke.key_char.as_deref().filter(|k| {
                        k.chars().count() == 1 && k.chars().all(|ch| !ch.is_whitespace())
                    });
                match single {
                    Some(letter) if !cmd && !mods.alt => {
                        self.type_ahead(&letter.to_lowercase(), window, cx)
                    }
                    _ => return false,
                }
            }
        }
        true
    }

    /// `Ctrl+V`: moves the cut entries here, or shakes the list (engine.ts:1163-1169).
    fn paste(&self, window: &mut Window, cx: &mut App) {
        let cut = self.ui_state.read(cx).cut.clone();
        if cut.is_empty() {
            return;
        }
        match move_entries_to(&self.entries, &cut, self.dir.as_ref()) {
            Some(updated) => {
                self.ui_state.update(cx, |st, _| {
                    st.cut.clear();
                    st.note = None;
                });
                // The moved entries arrive selected (engine.ts:806-809); their paths are new.
                let before: Vec<&SharedString> = find_dir_entries(&self.entries, &self.dir)
                    .unwrap_or(&[])
                    .iter()
                    .map(|e| &e.path)
                    .collect();
                let arrived: Vec<SharedString> = find_dir_entries(&updated, &self.dir)
                    .unwrap_or(&[])
                    .iter()
                    .filter(|e| !before.contains(&&e.path))
                    .map(|e| e.path.clone())
                    .collect();
                if let Some(f) = &self.on_change {
                    f(
                        FileChange::Move {
                            paths: cut,
                            to: self.dir.clone(),
                            entries: updated,
                        },
                        window,
                        cx,
                    );
                }
                self.emit(arrived, window, cx);
            }
            None => {
                self.ui_state.update(cx, |st, _| {
                    st.note = Some(SharedString::new_static("No se puede pegar aquí"));
                    st.paste_shake_at = (!motion::reduced_motion()).then(motion::now);
                });
                window.refresh();
            }
        }
    }
}
