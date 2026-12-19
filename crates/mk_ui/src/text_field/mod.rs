//! [`TextField`] (single line) and [`TextArea`] (multi line): the one text input of the kit.
//!
//! One `Entity<TextField>`
//! owns the text; it implements `EntityInputHandler` (IME composition, keyboard layouts), mouse
//! and keyboard selection (double click = word, triple = line / all), clipboard, word motion and
//! word delete, soft wrapping with a vertical scroll for the area, a horizontal scroll that
//! keeps the caret in view for the field, and a middle ellipsis (`abc...xyz`) while a long value
//! is not being edited.
//!
//! ```ignore
//! let name = cx.new(|cx| {
//!     TextField::new(theme, cx).placeholder("Preset name").with_text("My preset")
//! });
//! cx.subscribe(&name, |this, field, ev: &TextFieldEvent, cx| match ev {
//!     TextFieldEvent::Changed => this.validate(field.read(cx).text(), cx),
//!     TextFieldEvent::Submit => this.save(cx),
//!     TextFieldEvent::Cancel | TextFieldEvent::Blur => this.close(cx),
//!     _ => {}
//! })
//! .detach();
//! // in render: .child(name.clone())
//! ```
//!
//! Keys live in one `actions!` set bound under the single key context `MkTextField`
//! ([`init`](crate::init) binds them; components also call it lazily, so forgetting is harmless).
//!
//! | Variant | Enter | Shift+Enter | Ctrl+Enter |
//! |---|---|---|---|
//! | single line | `Submit` | `SubmitReverse` (find previous) | `Submit` (`SubmitAlt` with [`TextField::set_capture_nav`]) |
//! | area, [`EnterMode::Submit`] (chat) | `Submit` | newline | `Submit` |
//! | area, [`EnterMode::Newline`] (notes) | newline | newline | `Submit` |

mod buf;
mod element;

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, EntityInputHandler, EventEmitter,
    FocusHandle, Focusable, Hsla, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Render, Rgba, ScrollWheelEvent, SharedString, Subscription,
    UTF16Selection, Window, div, prelude::*, px,
};
use mk_theme::{Radius, Theme, tokens::type_scale};

pub use buf::{TextBuf, clean, middle_ellipsis};
pub(crate) use element::{Laid, SingleLayout};
#[cfg(test)]
pub(crate) use element::{RunSpan, split_runs};

use crate::motion::{Tween, duration, ease};
use crate::undo_history::{EditIntent, UndoHistory};

/// The focus ring fade (`transition: box-shadow 0.2s ease`, `field.css:38-40`).
const RING_FADE: Duration = Duration::from_millis(200);

/// The mask drawn for each char of a password field.
pub(crate) const MASK: char = '\u{2022}';

/// Key context of every text field.
pub const CONTEXT: &str = "MkTextField";

/// The actions of the text field (all under [`CONTEXT`]).
pub mod act {
    use gpui::actions;

    actions!(
        mk_text,
        [
            Backspace,
            Delete,
            DeleteWord,
            DeleteWordForward,
            Left,
            Right,
            WordLeft,
            WordRight,
            SelectLeft,
            SelectRight,
            SelectWordLeft,
            SelectWordRight,
            Up,
            Down,
            SelectUp,
            SelectDown,
            Home,
            End,
            SelectHome,
            SelectEnd,
            DocStart,
            DocEnd,
            SelectAll,
            Copy,
            Cut,
            Paste,
            Enter,
            ShiftEnter,
            CtrlEnter,
            Cancel,
            TabKey,
            BackTab,
            Undo,
            Redo,
        ]
    );
}

/// Binds the text field keys (called by [`init`](crate::init)).
pub(crate) fn bind_keys(cx: &mut App) {
    use act::*;
    use gpui::KeyBinding;
    let c = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, c),
        KeyBinding::new("delete", Delete, c),
        KeyBinding::new("ctrl-backspace", DeleteWord, c),
        KeyBinding::new("ctrl-delete", DeleteWordForward, c),
        KeyBinding::new("left", Left, c),
        KeyBinding::new("right", Right, c),
        KeyBinding::new("ctrl-left", WordLeft, c),
        KeyBinding::new("ctrl-right", WordRight, c),
        KeyBinding::new("shift-left", SelectLeft, c),
        KeyBinding::new("shift-right", SelectRight, c),
        KeyBinding::new("ctrl-shift-left", SelectWordLeft, c),
        KeyBinding::new("ctrl-shift-right", SelectWordRight, c),
        KeyBinding::new("up", Up, c),
        KeyBinding::new("down", Down, c),
        KeyBinding::new("shift-up", SelectUp, c),
        KeyBinding::new("shift-down", SelectDown, c),
        KeyBinding::new("home", Home, c),
        KeyBinding::new("end", End, c),
        KeyBinding::new("shift-home", SelectHome, c),
        KeyBinding::new("shift-end", SelectEnd, c),
        KeyBinding::new("ctrl-home", DocStart, c),
        KeyBinding::new("ctrl-end", DocEnd, c),
        KeyBinding::new("ctrl-a", SelectAll, c),
        KeyBinding::new("ctrl-c", Copy, c),
        KeyBinding::new("ctrl-x", Cut, c),
        KeyBinding::new("ctrl-v", Paste, c),
        KeyBinding::new("enter", Enter, c),
        KeyBinding::new("shift-enter", ShiftEnter, c),
        KeyBinding::new("ctrl-enter", CtrlEnter, c),
        KeyBinding::new("escape", Cancel, c),
        KeyBinding::new("tab", TabKey, c),
        KeyBinding::new("shift-tab", BackTab, c),
        KeyBinding::new("ctrl-z", Undo, c),
        KeyBinding::new("ctrl-y", Redo, c),
        KeyBinding::new("ctrl-shift-z", Redo, c),
    ]);
}

/// Navigation keys forwarded while [`TextField::set_capture_nav`] is on (a mention / completion
/// popover owned by the parent is open).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    Tab,
}

/// What a text field tells its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFieldEvent {
    /// The text changed by typing, deleting, pasting or an IME ([`TextField::set_text`] does not emit).
    Changed,
    /// `Enter` (or `Ctrl+Enter`), see the table of [`crate::text_field`].
    Submit,
    /// `Shift+Enter` in a single-line field (e.g. "previous match").
    SubmitReverse,
    /// `Esc`.
    Cancel,
    /// The field lost focus.
    Blur,
    /// `Up` / `Down` / `Tab` while [`TextField::set_capture_nav`] is on.
    Nav(Nav),
}

/// Extra keys of a single-line field, a separate event type so the existing [`TextFieldEvent`] and
/// [`Nav`] enums (matched exhaustively by consumers) stay as they are. Emitted only while
/// [`TextField::set_capture_nav`] is on; subscribe with `ev: &TextFieldAlt`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFieldAlt {
    /// `Ctrl+Enter` (alternate commit, e.g. "commit and push"). It replaces the plain `Submit`
    /// that `Ctrl+Enter` emits while the capture is off.
    SubmitAlt,
    /// `Shift+Tab` (it replaces moving the focus back).
    BackTab,
}

/// Boundary keys a host uses to extend the field (tag / multi-select chips). A separate event
/// type so [`TextFieldEvent`] and [`Nav`] stay closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFieldBoundary {
    /// `Backspace` with an empty text and no selection: nothing was deleted, so the parent may
    /// remove its last chip (and arm it on the first press).
    BackspaceEmpty,
}

/// What `Enter` does in a [`TextArea`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum EnterMode {
    /// `Enter` submits, `Shift+Enter` inserts a newline (chat composer).
    #[default]
    Submit,
    /// `Enter` inserts a newline, `Ctrl+Enter` submits (review notes).
    Newline,
}

/// Inline styling of a byte range of the field text (tokens such as `/skills`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextHighlight {
    /// Glyph color inside the range.
    pub color: Hsla,
    /// Rounded tint painted behind the range's glyph bounds per visual line.
    pub background: Option<Hsla>,
}

/// Size preset of a [`TextField`] / [`TextArea`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FieldSize {
    /// Dense desktop size: 32 px height (single line), `Radius::SM` (12 px).
    #[default]
    Md,
    /// Large / dialog size matching the web kit: 44 px height (single line), `Radius::MD` (16 px).
    Lg,
}

/// Snapshot of a field handed to [`TextField::on_key_intercept`] before the field handles a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldKeyState {
    /// The text at the time of the key. It is a copy, so the hook may edit the field.
    pub text: String,
    /// The selection in bytes, normalized (`start <= end`, empty = caret).
    pub selection: Range<usize>,
    /// Byte offset of the caret.
    pub caret: usize,
    /// `true` for the multi-line area.
    pub multiline: bool,
}

impl FieldKeyState {
    /// The selected text (empty for a caret).
    pub fn selected_text(&self) -> &str {
        &self.text[self.selection.clone()]
    }
}

/// A host key hook: receives the keystroke and a snapshot of the field; `true` consumes the key.
type KeyIntercept = dyn Fn(&gpui::KeystrokeEvent, &FieldKeyState, &mut Window, &mut App) -> bool;

/// A single reversible edit stored in [`TextField`]'s undo history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextChange {
    pub range: Range<usize>,
    pub old_text: String,
    pub new_text: String,
    pub sel_before: Range<usize>,
    pub reversed_before: bool,
    pub sel_after: Range<usize>,
    pub reversed_after: bool,
    pub intent: EditIntent,
}

#[derive(Clone, Debug)]
struct LastEdit {
    intent: EditIntent,
    range_start: usize,
    caret_after: usize,
}

#[derive(Clone, Debug)]
struct ImeSnapshot {
    text: String,
    sel: Range<usize>,
    reversed: bool,
}

/// The multi-line variant: the same entity built with [`TextField::area`].
pub type TextArea = TextField;

/// A text input entity. See the [module docs](crate::text_field).
pub struct TextField {
    theme: Theme,
    focus: FocusHandle,
    buf: TextBuf,
    placeholder: SharedString,
    multiline: bool,
    enter: EnterMode,
    size: FieldSize,
    read_only: bool,
    disabled: bool,
    password: bool,
    error: Option<SharedString>,
    invalid: bool,
    chrome: bool,
    mono: bool,
    font_size: Option<f32>,
    line_height: Option<f32>,
    min_lines: usize,
    max_lines: usize,
    capture_nav: bool,
    /// Inline highlights over byte ranges of `buf.text`, cleared on every text edit.
    highlights: Vec<(Range<usize>, TextHighlight)>,
    history: UndoHistory<TextChange>,
    last_edit: Option<LastEdit>,
    ime_snapshot: Option<ImeSnapshot>,
    shook_at: Option<Instant>,
    painted: bool,
    bg_tween: Tween<Rgba>,
    ring_tween: Tween<Rgba>,
    visual_init: bool,
    // Layout of the last frame (single line).
    single: Option<SingleLayout>,
    // Layout of the last frame (area).
    laid: Rc<RefCell<Option<Laid>>>,
    scroll: Rc<Cell<Pixels>>,
    // Caret offset the area last scrolled into view: it is only revealed again when it moves, so
    // the wheel can scroll away from it (a long paste can be read from the top).
    revealed_caret: Rc<Cell<Option<usize>>>,
    last_bounds: Option<Bounds<Pixels>>,
    selecting: bool,
    key_intercept: Option<Rc<KeyIntercept>>,
    _key_sub: Option<Subscription>,
    _blur: Option<Subscription>,
}

impl EventEmitter<TextFieldEvent> for TextField {}
impl EventEmitter<TextFieldAlt> for TextField {}
impl EventEmitter<TextFieldBoundary> for TextField {}

impl Focusable for TextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TextField {
    /// A single-line field (32 px box by default, `surface_3`, focus-ring border while focused: `Theme::focus_ring`).
    pub fn new(theme: Theme, cx: &mut Context<Self>) -> Self {
        Self {
            theme,
            focus: cx.focus_handle().tab_stop(true),
            buf: TextBuf::default(),
            placeholder: SharedString::default(),
            multiline: false,
            enter: EnterMode::Submit,
            size: FieldSize::Md,
            read_only: false,
            disabled: false,
            password: false,
            error: None,
            invalid: false,
            chrome: true,
            mono: false,
            font_size: None,
            line_height: None,
            min_lines: 1,
            max_lines: 1,
            capture_nav: false,
            highlights: Vec::new(),
            history: UndoHistory::new(),
            last_edit: None,
            ime_snapshot: None,
            shook_at: None,
            painted: false,
            bg_tween: Tween::new(theme.colors.surface_3),
            ring_tween: Tween::new(theme.colors.surface_3),
            visual_init: false,
            single: None,
            laid: Rc::new(RefCell::new(None)),
            scroll: Rc::new(Cell::new(px(0.0))),
            revealed_caret: Rc::new(Cell::new(None)),
            last_bounds: None,
            selecting: false,
            key_intercept: None,
            _key_sub: None,
            _blur: None,
        }
    }

    /// A multi-line area: soft wrapped, 1 to 10 lines tall (see [`TextField::lines`]).
    pub fn area(theme: Theme, cx: &mut Context<Self>) -> Self {
        let mut f = Self::new(theme, cx);
        f.multiline = true;
        f.max_lines = 10;
        f
    }

    // ----- builders ------------------------------------------------------------------------

    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// Initial text, caret at the end (no event).
    pub fn with_text(mut self, text: &str) -> Self {
        self.buf = TextBuf::with_text(&clean(text, self.multiline));
        self
    }

    /// Selectable and copyable, not editable.
    pub fn read_only(mut self, on: bool) -> Self {
        self.read_only = on;
        self
    }

    /// Dimmed at [`DISABLED_OPACITY`](crate::DISABLED_OPACITY), removed from tab order, and ignores all input.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self.focus = self.focus.clone().tab_stop(!disabled);
        self
    }

    /// Size preset (`Md` 32 px / `Radius::SM`, `Lg` 44 px / `Radius::MD`).
    pub fn size(mut self, size: FieldSize) -> Self {
        self.size = size;
        self
    }

    /// Draws bullets instead of the text and disables copy / cut. Single line only.
    pub fn password(mut self, on: bool) -> Self {
        self.password = on && !self.multiline;
        self
    }

    /// Masks or reveals the text at runtime (the password field's show/hide eye).
    pub fn set_password(&mut self, on: bool, cx: &mut Context<Self>) {
        let on = on && !self.multiline;
        if self.password != on {
            self.password = on;
            cx.notify();
        }
    }

    /// Whether the text is currently masked.
    pub fn is_password(&self) -> bool {
        self.password
    }

    /// Monospace font (paths, hashes, commands).
    pub fn monospace(mut self, on: bool) -> Self {
        self.mono = on;
        self
    }

    /// Text size in px (default: the theme's `ui_size_md`, 14 for the area).
    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = Some(size);
        self
    }

    /// Explicit line height in px. The chat composer needs the web's `line-height: 1.3`
    /// (`chat.css:158`, 31.2 px at 24 px) instead of the field's default `1.5` estimate.
    pub fn line_height(mut self, height: f32) -> Self {
        self.line_height = Some(height);
        self
    }

    /// Area height bounds in lines (it grows with its content between them).
    pub fn lines(mut self, min: usize, max: usize) -> Self {
        self.min_lines = min.max(1);
        self.max_lines = max.max(self.min_lines);
        self
    }

    pub fn enter_mode(mut self, mode: EnterMode) -> Self {
        self.enter = mode;
        self
    }

    /// No box, padding or error line: just the text, for hosts that draw their own chrome (the
    /// chat composer, a palette input inside its own bar).
    pub fn bare(mut self) -> Self {
        self.chrome = false;
        self
    }

    /// A host key hook called for every key press **before** the field handles it, while the field
    /// is focused and no IME composition is active. Return `true` to consume the key: neither the
    /// field actions nor text input see it. [`FieldKeyState`] carries a snapshot of the text,
    /// selection and caret, so the hook can edit the field through its entity.
    pub fn on_key_intercept(
        mut self,
        f: impl Fn(&gpui::KeystrokeEvent, &FieldKeyState, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.key_intercept = Some(Rc::new(f));
        self
    }

    // ----- setters / accessors -------------------------------------------------------------

    pub fn text(&self) -> &str {
        &self.buf.text
    }

    pub fn is_empty(&self) -> bool {
        self.buf.text.is_empty()
    }

    /// Only whitespace (or nothing).
    pub fn is_blank(&self) -> bool {
        self.buf.text.trim().is_empty()
    }

    /// Byte offset of the caret.
    pub fn caret(&self) -> usize {
        self.buf.cursor()
    }

    /// The selection in bytes (empty = a caret).
    pub fn selection(&self) -> Range<usize> {
        self.buf.sel.clone()
    }

    /// An IME composition is in progress.
    pub fn is_composing(&self) -> bool {
        self.buf.marked.is_some()
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    pub fn is_disabled(&self) -> bool {
        self.disabled
    }

    pub fn field_size(&self) -> FieldSize {
        self.size
    }

    pub fn error(&self) -> Option<&SharedString> {
        self.error.as_ref()
    }

    /// The border is painted as an error: a message is set or [`TextField::set_invalid`] is on.
    pub fn is_invalid(&self) -> bool {
        self.invalid || self.error.is_some()
    }

    /// Returns `true` if there is at least one undoable transaction.
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    /// Returns `true` if there is at least one redoable transaction.
    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Clears all undo and redo history.
    pub fn clear_history(&mut self) {
        self.history.clear();
        self.last_edit = None;
        self.ime_snapshot = None;
    }

    /// Reverts the last undo transaction; returns `true` if the buffer changed.
    pub fn undo(&mut self, cx: &mut Context<Self>) -> bool {
        if self.read_only || self.disabled {
            return false;
        }
        self.commit_ime_snapshot();
        let Some(changes) = self.history.undo() else {
            return false;
        };
        self.history.set_ignoring(true);
        for change in changes {
            let new_end = (change.range.start + change.new_text.len()).min(self.buf.text.len());
            let start = change.range.start.min(new_end);
            self.buf
                .text
                .replace_range(start..new_end, &change.old_text);
            let len = self.buf.text.len();
            self.buf.sel = change.sel_before.start.min(len)..change.sel_before.end.min(len);
            self.buf.reversed = change.reversed_before;
            self.buf.marked = None;
        }
        self.history.set_ignoring(false);
        self.last_edit = None;
        self.clear_highlights();
        cx.emit(TextFieldEvent::Changed);
        cx.notify();
        true
    }

    /// Replays the last undone transaction; returns `true` if the buffer changed.
    pub fn redo(&mut self, cx: &mut Context<Self>) -> bool {
        if self.read_only || self.disabled {
            return false;
        }
        self.commit_ime_snapshot();
        let Some(changes) = self.history.redo() else {
            return false;
        };
        self.history.set_ignoring(true);
        for change in changes {
            let end = change.range.end.min(self.buf.text.len());
            let start = change.range.start.min(end);
            self.buf.text.replace_range(start..end, &change.new_text);
            let len = self.buf.text.len();
            self.buf.sel = change.sel_after.start.min(len)..change.sel_after.end.min(len);
            self.buf.reversed = change.reversed_after;
            self.buf.marked = None;
        }
        self.history.set_ignoring(false);
        self.last_edit = None;
        self.clear_highlights();
        cx.emit(TextFieldEvent::Changed);
        cx.notify();
        true
    }

    /// Replaces the text from outside (hot reload); caret at the end. Does not emit `Changed` and
    /// clears undo history.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.clear_history();
        let text = clean(text, self.multiline);
        if self.buf.text != text {
            self.buf = TextBuf::with_text(&text);
            self.clear_highlights();
            self.scroll.set(px(0.0));
            self.revealed_caret.set(None);
            cx.notify();
        }
    }

    /// Styles byte `ranges` of [`TextField::text`] (`/skill` chips in the composer). Ranges are
    /// clamped to char boundaries; empty and past-the-end ranges are ignored. Ignored while the
    /// field is masked (`password`). Any text edit clears them: the caller re-sets them from the
    /// new text on `Changed`.
    pub fn set_highlights(
        &mut self,
        ranges: Vec<(Range<usize>, TextHighlight)>,
        cx: &mut Context<Self>,
    ) {
        let len = self.buf.text.len();
        let next: Vec<(Range<usize>, TextHighlight)> = ranges
            .into_iter()
            .filter_map(|(range, highlight)| {
                let start = self.clamp_boundary(range.start);
                let end = self.clamp_boundary(range.end);
                (start < end && start < len).then_some((start..end, highlight))
            })
            .collect();
        if self.highlights != next {
            self.highlights = next;
            cx.notify();
        }
    }

    fn clear_highlights(&mut self) {
        self.highlights.clear();
    }

    /// The text, leaving the field empty (no event) and clearing undo history.
    pub fn take_text(&mut self, cx: &mut Context<Self>) -> String {
        self.clear_history();
        let t = std::mem::take(&mut self.buf.text);
        self.buf = TextBuf::default();
        self.clear_highlights();
        self.scroll.set(px(0.0));
        self.revealed_caret.set(None);
        cx.notify();
        t
    }

    /// Types `text` at the caret (emits `Changed`).
    pub fn insert(&mut self, text: &str, cx: &mut Context<Self>) {
        let t = clean(text, self.multiline);
        self.edit_atomic(cx, |b| {
            b.replace(None, &t);
            true
        });
    }

    /// Replaces `range` with `with`, caret after it (emits `Changed`).
    pub fn replace_range(&mut self, range: Range<usize>, with: &str, cx: &mut Context<Self>) {
        let t = clean(with, self.multiline);
        self.edit_atomic(cx, |b| {
            b.replace(Some(range), &t);
            true
        });
    }

    /// Selects everything.
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.buf.select_all();
        self.history.break_group();
        self.last_edit = None;
        cx.notify();
    }

    /// Selects `range` from outside (byte offsets, clamped to the text and to UTF-8 char
    /// boundaries). An empty range is a caret. A range whose start is greater than its end is
    /// stored as a reversed selection (the caret lands on the smaller offset, `range.end`).
    /// The text and the undo/redo stacks are untouched.
    pub fn set_selection(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        let start = self.clamp_boundary(range.start);
        let end = self.clamp_boundary(range.end);
        if start <= end {
            self.buf.sel = start..end;
            self.buf.reversed = false;
        } else {
            self.buf.sel = end..start;
            self.buf.reversed = true;
        }
        self.history.break_group();
        self.last_edit = None;
        cx.notify();
    }

    /// Moves the caret to `offset` from outside (clamped to a UTF-8 char boundary), collapsing the
    /// selection. The text and the undo/redo stacks are untouched.
    pub fn set_caret(&mut self, offset: usize, cx: &mut Context<Self>) {
        let offset = self.clamp_boundary(offset);
        self.buf.sel = offset..offset;
        self.buf.reversed = false;
        self.history.break_group();
        self.last_edit = None;
        cx.notify();
    }

    pub fn set_placeholder(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.placeholder = text.into();
        cx.notify();
    }

    pub fn set_read_only(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.read_only != on {
            self.read_only = on;
            cx.notify();
        }
    }

    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled != disabled {
            self.disabled = disabled;
            self.focus = self.focus.clone().tab_stop(!disabled);
            if disabled {
                self.selecting = false;
            }
            cx.notify();
        }
    }

    pub fn set_size(&mut self, size: FieldSize, cx: &mut Context<Self>) {
        if self.size != size {
            self.size = size;
            cx.notify();
        }
    }

    /// Triggers the field's error shake (±5 px, 300 ms).
    pub fn trigger_shake(&mut self, cx: &mut Context<Self>) {
        self.shook_at = Some(crate::motion::now());
        cx.notify();
    }

    /// Shows `message` under the field and paints the border in `error`; `None` clears it.
    /// Transitions from valid to invalid after the first frame automatically trigger the error shake.
    pub fn set_error(&mut self, message: Option<impl Into<SharedString>>, cx: &mut Context<Self>) {
        let message = message.map(Into::into);
        if self.error != message {
            let was_invalid = self.is_invalid();
            self.error = message;
            let now_invalid = self.is_invalid();
            if !was_invalid && now_invalid && self.painted {
                self.shook_at = Some(crate::motion::now());
            }
            cx.notify();
        }
    }

    /// Paints the error border without a message line (the host explains the problem elsewhere).
    /// Independent of [`TextField::set_error`]: either one makes the field invalid.
    /// Transitions from valid to invalid after the first frame automatically trigger the error shake.
    pub fn set_invalid(&mut self, invalid: bool, cx: &mut Context<Self>) {
        if self.invalid != invalid {
            let was_invalid = self.is_invalid();
            self.invalid = invalid;
            let now_invalid = self.is_invalid();
            if !was_invalid && now_invalid && self.painted {
                self.shook_at = Some(crate::motion::now());
            }
            cx.notify();
        }
    }

    /// Re-themes the field (on a theme or accent change).
    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        if self.theme != theme {
            self.theme = theme;
            self.visual_init = false;
            cx.notify();
        }
    }

    pub fn set_lines(&mut self, min: usize, max: usize) {
        self.min_lines = min.max(1);
        self.max_lines = max.max(self.min_lines);
    }

    /// While on, `Up` / `Down` / `Tab` are emitted as [`TextFieldEvent::Nav`] instead of acting.
    /// A single-line field also emits `Shift+Tab` and `Ctrl+Enter` as [`TextFieldAlt`]; with it
    /// off both behave as before.
    pub fn set_capture_nav(&mut self, on: bool) {
        self.capture_nav = on;
    }

    pub fn focus(&self, window: &mut Window) {
        if !self.disabled {
            window.focus(&self.focus);
        }
    }

    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus.is_focused(window)
    }

    // ----- editing -------------------------------------------------------------------------

    /// Floor `offset` to the text length and to a UTF-8 char boundary.
    fn clamp_boundary(&self, offset: usize) -> usize {
        let text = &self.buf.text;
        let mut offset = offset.min(text.len());
        while offset > 0 && !text.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }

    /// Registers the host key hook once (needs the app, so it happens on the first frame).
    fn install_key_intercept(&mut self, cx: &mut Context<Self>) {
        if self._key_sub.is_some() {
            return;
        }
        let Some(handler) = self.key_intercept.clone() else {
            return;
        };
        let field = cx.entity().downgrade();
        self._key_sub = Some(cx.intercept_keystrokes(move |event, window, cx| {
            let Some(field) = field.upgrade() else {
                return;
            };
            let snapshot = field.read_with(cx, |field, _| {
                if field.disabled
                    || field.read_only
                    || field.buf.marked.is_some()
                    || !field.focus.is_focused(window)
                {
                    return None;
                }
                Some(FieldKeyState {
                    text: field.buf.text.clone(),
                    selection: field.buf.sel.clone(),
                    caret: field.buf.cursor(),
                    multiline: field.multiline,
                })
            });
            let Some(state) = snapshot else {
                return;
            };
            if handler(event, &state, window, cx) {
                cx.stop_propagation();
            }
        }));
    }

    fn mapped(&self) -> bool {
        self.password && !self.buf.text.is_empty()
    }

    /// Buffer byte offset to display byte offset (they differ only for a password).
    pub(crate) fn offset_to_display(&self, off: usize) -> usize {
        if self.mapped() {
            self.buf.text[..off.min(self.buf.text.len())]
                .chars()
                .count()
                * MASK.len_utf8()
        } else {
            off
        }
    }

    /// Display byte offset to buffer byte offset.
    pub(crate) fn display_to_offset(&self, d: usize) -> usize {
        if self.mapped() {
            self.buf
                .text
                .char_indices()
                .nth(d / MASK.len_utf8())
                .map_or(self.buf.text.len(), |(i, _)| i)
        } else {
            d.min(self.buf.text.len())
        }
    }

    fn record_change(&mut self, change: TextChange) {
        let has_newline = change.old_text.contains('\n') || change.new_text.contains('\n');
        let can_coalesce = !has_newline
            && change.intent != EditIntent::Atomic
            && self.last_edit.as_ref().is_some_and(|prev| {
                if prev.intent != change.intent {
                    return false;
                }
                match change.intent {
                    EditIntent::Typing => {
                        change.old_text.is_empty() && change.range.start == prev.caret_after
                    }
                    EditIntent::Backspace => {
                        change.new_text.is_empty() && change.range.end == prev.range_start
                    }
                    EditIntent::DeleteForward => {
                        change.new_text.is_empty() && change.range.start == prev.range_start
                    }
                    EditIntent::Atomic => false,
                }
            });

        if !can_coalesce {
            self.history.break_group();
        }
        let next_last = (!has_newline && change.intent != EditIntent::Atomic).then_some(LastEdit {
            intent: change.intent,
            range_start: change.range.start,
            caret_after: change.sel_after.end,
        });
        self.history.push(change);
        if has_newline {
            self.history.break_group();
        }
        self.last_edit = next_last;
    }

    fn commit_ime_snapshot(&mut self) {
        let Some(snap) = self.ime_snapshot.take() else {
            return;
        };
        if snap.text == self.buf.text {
            return;
        }
        let (range, old_text, new_text) = TextBuf::diff_range(&snap.text, &self.buf.text);
        self.record_change(TextChange {
            range,
            old_text,
            new_text,
            sel_before: snap.sel,
            reversed_before: snap.reversed,
            sel_after: self.buf.sel.clone(),
            reversed_after: self.buf.reversed,
            intent: EditIntent::Atomic,
        });
    }

    fn edit_atomic(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut TextBuf) -> bool) {
        if self.read_only || self.disabled {
            return;
        }
        self.commit_ime_snapshot();
        let before_text = self.buf.text.clone();
        let sel_before = self.buf.sel.clone();
        let reversed_before = self.buf.reversed;
        if f(&mut self.buf) {
            let (range, old_text, new_text) = TextBuf::diff_range(&before_text, &self.buf.text);
            if !old_text.is_empty() || !new_text.is_empty() {
                self.record_change(TextChange {
                    range,
                    old_text,
                    new_text,
                    sel_before,
                    reversed_before,
                    sel_after: self.buf.sel.clone(),
                    reversed_after: self.buf.reversed,
                    intent: EditIntent::Atomic,
                });
            }
            if self.buf.text != before_text {
                self.clear_highlights();
            }
            cx.emit(TextFieldEvent::Changed);
        }
        cx.notify();
    }

    fn on_backspace(&mut self, cx: &mut Context<Self>) {
        if self.read_only || self.disabled {
            return;
        }
        self.commit_ime_snapshot();
        let sel_before = self.buf.sel.clone();
        let reversed_before = self.buf.reversed;
        let was_empty_sel = sel_before.is_empty();
        let range = if was_empty_sel {
            let caret = self.buf.cursor();
            if caret == 0 {
                cx.emit(TextFieldBoundary::BackspaceEmpty);
                return;
            }
            self.buf.prev_boundary(caret)..caret
        } else {
            sel_before.clone()
        };
        let old_text = self.buf.text[range.clone()].to_string();
        self.buf.replace(Some(range.clone()), "");
        self.clear_highlights();
        let intent = if was_empty_sel {
            EditIntent::Backspace
        } else {
            EditIntent::Atomic
        };
        self.record_change(TextChange {
            range,
            old_text,
            new_text: String::new(),
            sel_before,
            reversed_before,
            sel_after: self.buf.sel.clone(),
            reversed_after: self.buf.reversed,
            intent,
        });
        cx.emit(TextFieldEvent::Changed);
        cx.notify();
    }

    fn on_delete(&mut self, cx: &mut Context<Self>) {
        if self.read_only || self.disabled {
            return;
        }
        self.commit_ime_snapshot();
        let sel_before = self.buf.sel.clone();
        let reversed_before = self.buf.reversed;
        let was_empty_sel = sel_before.is_empty();
        let range = if was_empty_sel {
            let caret = self.buf.cursor();
            if caret == self.buf.text.len() {
                return;
            }
            caret..self.buf.next_boundary(caret)
        } else {
            sel_before.clone()
        };
        let old_text = self.buf.text[range.clone()].to_string();
        self.buf.replace(Some(range.clone()), "");
        self.clear_highlights();
        let intent = if was_empty_sel {
            EditIntent::DeleteForward
        } else {
            EditIntent::Atomic
        };
        self.record_change(TextChange {
            range,
            old_text,
            new_text: String::new(),
            sel_before,
            reversed_before,
            sel_after: self.buf.sel.clone(),
            reversed_after: self.buf.reversed,
            intent,
        });
        cx.emit(TextFieldEvent::Changed);
        cx.notify();
    }

    fn motion(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut TextBuf)) {
        f(&mut self.buf);
        self.history.break_group();
        self.last_edit = None;
        cx.notify();
    }

    fn index_at(&self, p: Point<Pixels>) -> usize {
        if self.multiline {
            return match (&self.last_bounds, self.laid.borrow().as_ref()) {
                (Some(b), Some(laid)) => laid.index_for_position(gpui::point(
                    p.x - b.left(),
                    p.y - b.top() + self.scroll.get(),
                )),
                _ => self.buf.text.len(),
            };
        }
        match (&self.last_bounds, &self.single) {
            // The ellipsized copy has no 1:1 mapping to the text: a click just focuses at the end.
            (Some(_), Some(s)) if s.ellipsized => self.buf.text.len(),
            (Some(b), Some(s)) if !self.buf.text.is_empty() => {
                self.display_to_offset(s.line.closest_index_for_x(p.x - b.left() + s.scroll_x))
            }
            _ => 0,
        }
    }

    fn vertical(&mut self, dir: i32, select: bool, cx: &mut Context<Self>) {
        let target = {
            let laid = self.laid.borrow();
            let Some(laid) = laid.as_ref() else { return };
            let here = laid.position_for_index(self.buf.cursor());
            let y = here.y + laid.line_h * (dir as f32) + laid.line_h * 0.5;
            if y < px(0.0) {
                0
            } else if y >= laid.total_height() {
                self.buf.text.len()
            } else {
                laid.index_for_position(gpui::point(here.x, y))
            }
        };
        self.motion(cx, |b| {
            if select {
                b.select_to(target)
            } else {
                b.move_to(target)
            }
        });
    }

    fn newline(&mut self, cx: &mut Context<Self>) {
        if self.multiline {
            self.edit_atomic(cx, |b| {
                b.replace(None, "\n");
                true
            });
        }
    }

    fn on_enter(&mut self, _: &act::Enter, _: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        if self.multiline && self.enter == EnterMode::Newline {
            self.newline(cx);
        } else {
            cx.emit(TextFieldEvent::Submit);
        }
    }

    fn on_shift_enter(&mut self, _: &act::ShiftEnter, _: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        if self.multiline {
            self.newline(cx);
        } else {
            cx.emit(TextFieldEvent::SubmitReverse);
        }
    }

    fn on_up(&mut self, select: bool, cx: &mut Context<Self>) {
        if self.capture_nav && !select {
            cx.emit(TextFieldEvent::Nav(Nav::Up));
        } else if self.multiline {
            self.vertical(-1, select, cx);
        } else {
            // A single line has no rows: let a parent list use the key.
            cx.propagate();
        }
    }

    fn on_down(&mut self, select: bool, cx: &mut Context<Self>) {
        if self.capture_nav && !select {
            cx.emit(TextFieldEvent::Nav(Nav::Down));
        } else if self.multiline {
            self.vertical(1, select, cx);
        } else {
            cx.propagate();
        }
    }

    fn on_copy(&mut self, _: &act::Copy, _: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        if !self.buf.sel.is_empty() && !self.password {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.buf.selected_text().to_string(),
            ));
        }
    }

    fn on_cut(&mut self, _: &act::Cut, _: &mut Window, cx: &mut Context<Self>) {
        if !self.buf.sel.is_empty() && !self.password && !self.read_only && !self.disabled {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.buf.selected_text().to_string(),
            ));
            self.edit_atomic(cx, |b| {
                b.replace(None, "");
                true
            });
        }
    }

    fn on_paste(&mut self, _: &act::Paste, _: &mut Window, cx: &mut Context<Self>) {
        if self.read_only || self.disabled {
            return;
        }
        if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
            self.insert(&text, cx);
        }
    }

    fn on_mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        window.focus(&self.focus);
        self.history.break_group();
        self.last_edit = None;
        self.selecting = true;
        let i = self.index_at(e.position);
        match e.click_count {
            2 => {
                let w = self.buf.word_at(i);
                self.buf.select_range(w);
            }
            n if n >= 3 => {
                if self.multiline {
                    self.buf
                        .select_range(self.buf.line_start(i)..self.buf.line_end(i));
                } else {
                    self.buf.select_all();
                }
            }
            _ if e.modifiers.shift => self.buf.select_to(i),
            _ => self.buf.move_to(i),
        }
        cx.notify();
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.selecting = false;
    }

    fn on_mouse_move(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        if self.selecting {
            let i = self.index_at(e.position);
            self.buf.select_to(i);
            cx.notify();
        }
    }

    fn on_scroll(&mut self, e: &ScrollWheelEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled || !self.multiline {
            return;
        }
        let (Some(b), Some(laid)) = (self.last_bounds, self.laid.borrow().clone()) else {
            return;
        };
        let overflow = laid.total_height() - b.size.height;
        if overflow <= px(0.0) {
            return;
        }
        let dy = e.delta.pixel_delta(window.line_height()).y;
        let next = (self.scroll.get() - dy).max(px(0.0)).min(overflow);
        if next != self.scroll.get() {
            self.scroll.set(next);
            cx.stop_propagation();
            cx.notify();
        }
    }
}

impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let r = self.buf.range_from_utf16(&range_utf16);
        actual.replace(self.buf.range_to_utf16(&r));
        Some(self.buf.text[r].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.buf.range_to_utf16(&self.buf.sel),
            reversed: self.buf.reversed,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.buf.marked.as_ref().map(|r| self.buf.range_to_utf16(r))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.buf.marked = None;
        self.commit_ime_snapshot();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only || self.disabled {
            return;
        }
        let r = range_utf16.map(|r| self.buf.range_from_utf16(&r));
        let t = clean(new_text, self.multiline);
        if self.ime_snapshot.is_some() {
            let before = self.buf.text.clone();
            self.buf.replace(r, &t);
            if self.buf.text != before {
                self.clear_highlights();
            }
            self.commit_ime_snapshot();
            cx.emit(TextFieldEvent::Changed);
            cx.notify();
            return;
        }

        let before_text = self.buf.text.clone();
        let sel_before = self.buf.sel.clone();
        let reversed_before = self.buf.reversed;
        let intent = if r.is_none() && !t.contains('\n') {
            EditIntent::Typing
        } else {
            EditIntent::Atomic
        };
        self.buf.replace(r, &t);
        if self.buf.text != before_text {
            self.clear_highlights();
        }
        let (range, old_text, new_text) = TextBuf::diff_range(&before_text, &self.buf.text);
        if !old_text.is_empty() || !new_text.is_empty() {
            self.record_change(TextChange {
                range,
                old_text,
                new_text,
                sel_before,
                reversed_before,
                sel_after: self.buf.sel.clone(),
                reversed_after: self.buf.reversed,
                intent,
            });
        }
        cx.emit(TextFieldEvent::Changed);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_utf16: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only || self.disabled {
            return;
        }
        let new_text = clean(new_text, self.multiline);
        if self.ime_snapshot.is_none() {
            self.ime_snapshot = Some(ImeSnapshot {
                text: self.buf.text.clone(),
                sel: self.buf.sel.clone(),
                reversed: self.buf.reversed,
            });
        }
        let range = range_utf16
            .map(|r| self.buf.range_from_utf16(&r))
            .or_else(|| self.buf.marked.clone())
            .unwrap_or_else(|| self.buf.sel.clone());
        let end = range.end.min(self.buf.text.len());
        let range = range.start.min(end)..end;
        self.buf.text.replace_range(range.clone(), &new_text);
        self.buf.marked = (!new_text.is_empty()).then(|| range.start..range.start + new_text.len());
        self.buf.sel = new_selected_utf16
            .map(|r| self.buf.range_from_utf16(&r))
            .map(|r| r.start + range.start..r.end + range.start)
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.buf.reversed = false;
        self.clear_highlights();
        if self.buf.marked.is_none() {
            self.commit_ime_snapshot();
        }
        cx.emit(TextFieldEvent::Changed);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let r = self.buf.range_from_utf16(&range_utf16);
        if self.multiline {
            let laid = self.laid.borrow();
            let laid = laid.as_ref()?;
            let s = self.scroll.get();
            let (a, b) = (
                laid.position_for_index(r.start),
                laid.position_for_index(r.end),
            );
            return Some(Bounds::from_corners(
                gpui::point(bounds.left() + a.x, bounds.top() + a.y - s),
                gpui::point(
                    bounds.left() + b.x.max(a.x + px(1.0)),
                    bounds.top() + b.y - s + laid.line_h,
                ),
            ));
        }
        let s = self.single.as_ref()?;
        let (a, b) = (
            self.offset_to_display(r.start),
            self.offset_to_display(r.end),
        );
        Some(Bounds::from_corners(
            gpui::point(
                bounds.left() + s.line.x_for_index(a) - s.scroll_x,
                bounds.top(),
            ),
            gpui::point(
                bounds.left() + s.line.x_for_index(b) - s.scroll_x,
                bounds.bottom(),
            ),
        ))
    }

    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let b = self.last_bounds?;
        if self.multiline {
            let laid = self.laid.borrow();
            let laid = laid.as_ref()?;
            let utf8 = laid
                .index_for_position(gpui::point(
                    p.x - b.left(),
                    p.y - b.top() + self.scroll.get(),
                ))
                .min(self.buf.text.len());
            return Some(self.buf.offset_to_utf16(utf8));
        }
        let s = self.single.as_ref()?;
        let local = b.localize(&p)?;
        let utf8 = self.display_to_offset(s.line.index_for_x(p.x - local.x + s.scroll_x)?);
        Some(self.buf.offset_to_utf16(utf8.min(self.buf.text.len())))
    }
}

impl Render for TextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::ensure_init(cx);
        self.painted = true;
        self.install_key_intercept(cx);
        if self._blur.is_none() {
            // Needs the window, which the constructor does not have: subscribe on the first frame.
            self._blur = Some(cx.on_blur(&self.focus, window, |_, _, cx| {
                cx.emit(TextFieldEvent::Blur)
            }));
        }
        let c = self.theme.colors;
        let roles = self.theme.mk_roles();
        let ring = self.theme.focus_ring();
        let ty = self.theme.typography;
        let focused = self.focus.is_focused(window) && !self.disabled;
        let theme = self.theme;
        let multiline = self.multiline;
        let is_lg = self.size == FieldSize::Lg;
        let radius = if is_lg { Radius::MD } else { Radius::SM };
        let pad_x = if is_lg { 16.0 } else { 12.0 };
        let overflowing = !multiline
            && !focused
            && !self.buf.text.is_empty()
            && self.single.as_ref().is_some_and(|s| s.overflow);
        let full =
            (overflowing && !self.password).then(|| SharedString::from(self.buf.text.clone()));
        let id = ElementId::from(("ui-kit-text-field", cx.entity_id().as_u64() as usize));
        let invalid = self.is_invalid();
        let target_bg = if invalid {
            mk_theme::rgb(roles.error_soft)
        } else {
            c.surface_3
        };
        let text_color = if invalid {
            mk_theme::rgb(roles.on_error_soft)
        } else {
            c.text
        };
        // Invalid is only the `error-soft` fill (`field.css:74-77`); the focus ring still shows.
        let target_border = if focused { ring } else { target_bg };
        let (bg, border_color) = if !self.chrome {
            self.visual_init = true;
            (target_bg, target_border)
        } else if !self.visual_init {
            self.visual_init = true;
            self.bg_tween.set(target_bg);
            self.ring_tween.set(target_border);
            (target_bg, target_border)
        } else {
            self.bg_tween.to(target_bg, duration::FAST, ease::FLOW);
            self.ring_tween.to(target_border, RING_FADE, ease::FLOW);
            (self.bg_tween.tick(window), self.ring_tween.tick(window))
        };

        let mut field = div()
            .id(id)
            .debug_selector({
                let id = cx.entity_id().as_u64();
                move || format!("text-field-{id}")
            })
            .when_some(full, |d, text| {
                d.tooltip(crate::Tooltip::text(&theme, text))
            })
            .key_context(CONTEXT)
            .when(!self.disabled, |d| d.track_focus(&self.focus))
            .cursor(if self.disabled {
                CursorStyle::Arrow
            } else {
                CursorStyle::IBeam
            })
            .on_action(cx.listener(|t, _: &act::Backspace, _, cx| t.on_backspace(cx)))
            .on_action(cx.listener(|t, _: &act::Delete, _, cx| t.on_delete(cx)))
            .on_action(
                cx.listener(|t, _: &act::DeleteWord, _, cx| {
                    t.edit_atomic(cx, TextBuf::delete_word)
                }),
            )
            .on_action(cx.listener(|t, _: &act::DeleteWordForward, _, cx| {
                t.edit_atomic(cx, TextBuf::delete_word_forward)
            }))
            .on_action(cx.listener(|t, _: &act::Undo, _, cx| {
                t.undo(cx);
            }))
            .on_action(cx.listener(|t, _: &act::Redo, _, cx| {
                t.redo(cx);
            }))
            .on_action(cx.listener(|t, _: &act::Left, _, cx| t.motion(cx, TextBuf::left)))
            .on_action(cx.listener(|t, _: &act::Right, _, cx| t.motion(cx, TextBuf::right)))
            .on_action(cx.listener(|t, _: &act::WordLeft, _, cx| {
                t.motion(cx, |b| b.move_to(b.prev_word(b.cursor())));
            }))
            .on_action(cx.listener(|t, _: &act::WordRight, _, cx| {
                t.motion(cx, |b| b.move_to(b.next_word(b.cursor())));
            }))
            .on_action(cx.listener(|t, _: &act::SelectLeft, _, cx| {
                t.motion(cx, |b| b.select_to(b.prev_boundary(b.cursor())));
            }))
            .on_action(cx.listener(|t, _: &act::SelectRight, _, cx| {
                t.motion(cx, |b| b.select_to(b.next_boundary(b.cursor())));
            }))
            .on_action(cx.listener(|t, _: &act::SelectWordLeft, _, cx| {
                t.motion(cx, |b| b.select_to(b.prev_word(b.cursor())));
            }))
            .on_action(cx.listener(|t, _: &act::SelectWordRight, _, cx| {
                t.motion(cx, |b| b.select_to(b.next_word(b.cursor())));
            }))
            .on_action(cx.listener(|t, _: &act::Up, _, cx| t.on_up(false, cx)))
            .on_action(cx.listener(|t, _: &act::Down, _, cx| t.on_down(false, cx)))
            .on_action(cx.listener(|t, _: &act::SelectUp, _, cx| t.on_up(true, cx)))
            .on_action(cx.listener(|t, _: &act::SelectDown, _, cx| t.on_down(true, cx)))
            .on_action(cx.listener(|t, _: &act::Home, _, cx| {
                let multi = t.multiline;
                t.motion(cx, |b| {
                    b.move_to(if multi { b.line_start(b.cursor()) } else { 0 })
                });
            }))
            .on_action(cx.listener(|t, _: &act::End, _, cx| {
                let multi = t.multiline;
                t.motion(cx, |b| {
                    b.move_to(if multi {
                        b.line_end(b.cursor())
                    } else {
                        b.text.len()
                    })
                });
            }))
            .on_action(cx.listener(|t, _: &act::SelectHome, _, cx| {
                let multi = t.multiline;
                t.motion(cx, |b| {
                    b.select_to(if multi { b.line_start(b.cursor()) } else { 0 })
                });
            }))
            .on_action(cx.listener(|t, _: &act::SelectEnd, _, cx| {
                let multi = t.multiline;
                t.motion(cx, |b| {
                    b.select_to(if multi {
                        b.line_end(b.cursor())
                    } else {
                        b.text.len()
                    })
                });
            }))
            .on_action(cx.listener(|t, _: &act::DocStart, _, cx| t.motion(cx, |b| b.move_to(0))))
            .on_action(
                cx.listener(|t, _: &act::DocEnd, _, cx| t.motion(cx, |b| b.move_to(b.text.len()))),
            )
            .on_action(
                cx.listener(|t, _: &act::SelectAll, _, cx| t.motion(cx, TextBuf::select_all)),
            )
            .on_action(cx.listener(Self::on_copy))
            .on_action(cx.listener(Self::on_cut))
            .on_action(cx.listener(Self::on_paste))
            .on_action(cx.listener(Self::on_enter))
            .on_action(cx.listener(Self::on_shift_enter))
            .on_action(cx.listener(|t, _: &act::CtrlEnter, _, cx| {
                if t.capture_nav && !t.multiline {
                    cx.emit(TextFieldAlt::SubmitAlt);
                } else {
                    cx.emit(TextFieldEvent::Submit);
                }
            }))
            .on_action(cx.listener(|_, _: &act::Cancel, _, cx| cx.emit(TextFieldEvent::Cancel)))
            .on_action(cx.listener(|t, _: &act::TabKey, window, cx| {
                if t.capture_nav {
                    cx.emit(TextFieldEvent::Nav(Nav::Tab));
                } else {
                    window.focus_next();
                }
            }))
            .on_action(cx.listener(|t, _: &act::BackTab, window, cx| {
                if t.capture_nav && !t.multiline {
                    cx.emit(TextFieldAlt::BackTab);
                } else {
                    window.focus_prev();
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll_wheel(cx.listener(Self::on_scroll))
            .font_family(if self.mono {
                ty.mono_family
            } else {
                ty.ui_family
            })
            .text_color(text_color);

        field = if multiline {
            let default_font = if is_lg {
                type_scale::BODY_LARGE.size
            } else {
                ty.ui_size_body
            };
            let fs = self.font_size.unwrap_or(default_font);
            let lh = if let Some(h) = self.line_height {
                h
            } else if is_lg && self.font_size.is_none() {
                type_scale::BODY_LARGE.line_height
            } else {
                (fs * 1.5).round()
            };
            field
                .w_full()
                .text_size(px(fs))
                .line_height(px(lh))
                .when(self.chrome, |d| {
                    d.px(px(pad_x))
                        .py(px(if is_lg { 10.0 } else { 8.0 }))
                        .rounded(px(radius))
                        .bg(bg)
                        .border_2()
                        .border_color(border_color)
                })
                .child(element::AreaElement { input: cx.entity() })
        } else {
            let h = if is_lg { 44.0 } else { 32.0 };
            let default_font = if is_lg {
                type_scale::BODY_LARGE.size
            } else {
                ty.ui_size_md
            };
            let fs = self.font_size.unwrap_or(default_font);
            let lh = if let Some(h) = self.line_height {
                h
            } else if is_lg && self.font_size.is_none() {
                type_scale::BODY_LARGE.line_height
            } else {
                (fs * 1.38).round().max(18.0)
            };
            field
                .w_full()
                .h(px(h))
                .flex()
                .items_center()
                .text_size(px(fs))
                .line_height(px(lh))
                .when(self.chrome, |d| {
                    d.px(px(pad_x))
                        .rounded(px(radius))
                        .bg(bg)
                        .border_2()
                        .border_color(border_color)
                })
                .child(
                    div()
                        .w_full()
                        .child(element::LineElement { input: cx.entity() }),
                )
        };

        let field = crate::layout_probe::mark(
            field,
            crate::layout_probe::BoxKind::Field,
            String::new(),
            false,
        );
        let field = crate::motion::shake_with(
            field,
            self.shook_at,
            crate::motion::SHAKE_FIELD_AMPLITUDE,
            crate::motion::SHAKE_FIELD_DURATION,
        )
        .w_full();
        let error = self.chrome.then(|| self.error.clone()).flatten();
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .when(!multiline, |d| d.flex_1().min_w(px(0.0)))
            .when(multiline, |d| d.w_full())
            .when(self.disabled, |d| d.opacity(crate::DISABLED_OPACITY))
            .child(field)
            .when_some(error, |d, msg| {
                d.child(
                    div()
                        .px(px(4.0))
                        .font_family(ty.ui_family)
                        .text_size(px(ty.ui_size_sm))
                        .text_color(c.error)
                        .child(msg),
                )
            })
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod ring_motion_tests {
    use std::time::Duration;

    use gpui::{Context, Entity, IntoElement, Render, TestAppContext, Window, div, px};
    use mk_theme::Theme;

    use super::*;
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing;

    struct RingHost(Entity<TextField>);

    impl Render for RingHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(300.0)).p(px(12.0)).child(self.0.clone())
        }
    }

    #[gpui::test]
    fn focus_ring_and_bg_ease_smoothly_and_settle_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = testing::open_window(cx, |_, cx| {
            RingHost(cx.new(|cx| TextField::new(Theme::dark(), cx)))
        });
        assert_idle(vcx);

        let field = view.read_with(vcx, |h, _| h.0.clone());
        field.update_in(vcx, |f, window, _| f.focus(window));
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "focusing eases the 2 px ring");

        advance(Duration::from_millis(100));
        render_frame(vcx);
        settle(vcx);
        assert_idle(vcx);

        // Reduced motion skips ring transition.
        let _rm = reduced_motion_override(true);
        field.update(vcx, |f, cx| f.set_invalid(true, cx));
        assert_idle(vcx);
    }
}
