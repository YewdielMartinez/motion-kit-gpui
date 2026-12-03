//! `CommandPalette`: modal fuzzy command launcher (`Ctrl+K` / `Cmd+K` pattern) with pure Unicode
//! subsequence matching, grouped results, staggered `Enter::Rise` entrance, keyboard navigation,
//! `Esc` / scrim dismissal, and focus restoration.
//!
//! # Parity notes vs web (`command-search/`)
//!
//! - Web uses native `<dialog>` with `backdrop-filter: blur(24px)` and container morphing from
//!   `[data-mk-command-open]`; GPUI has no per-element backdrop blur, so the modal renders over
//!   `theme.colors.scrim` (`c.surface_2`, 1 px `c.outline_soft`, `Radius::MD` 16 px,
//!   `elevation::shadow`) with a `duration::FAST` `POP` entrance and `Enter::Rise` + `Stagger::MENU`
//!   staggered across the first 12 rows.
//! - Web draws an animated pill gliding behind the active item and marks letters with `<mark>`;
//!   GPUI highlights the active row with `theme.selected_fill()` + `theme.on_selected()` and
//!   marks matched characters in `c.accent` (`FontWeight::SEMIBOLD`) via [`StyledText`].
//!
//! ```ignore
//! CommandPalette::new("cmd-palette", &theme)
//!     .open(self.open)
//!     .input(self.search_field.clone())
//!     .on_dismiss(cx.listener(|this, _, cx| { this.open = false; cx.notify(); }))
//!     .groups([
//!         CommandGroup::new("Navegación", [
//!             CommandItem::new("files", "Abrir archivos").icon(Icon::Files).shortcut("Ctrl+P"),
//!         ]),
//!     ])
//! ```

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, BorderStyle, Corner, Corners, Edges, ElementId, Entity, EntityId, FocusHandle,
    Focusable, FontWeight, Global, HighlightStyle, IntoElement, Modifiers, MouseButton,
    ParentElement, Pixels, RenderOnce, ScrollHandle, SharedString, StyledText, Subscription,
    Window, actions, anchored, canvas, deferred, div, point, prelude::*, px, quad,
    transparent_black,
};
use mk_icons::{Icon, icon};
use mk_theme::{Radius, Rgba, Theme, motion::ease};

use crate::empty_state::EmptyState;
use crate::focus::{FocusNext, FocusPrev};
use crate::layout_probe::{self, BoxKind};
use crate::motion::{
    self, DISABLED_OPACITY, Enter, IndicatorMotion, Interaction, SlideIndicator, Stagger,
    elevation, reduced_motion, state_layer,
};
use crate::scroll_area::ScrollArea;
use crate::surface::SectionLabel;
use crate::text_field::{TextField, TextFieldEvent, act as tf_act};

actions!(
    mk_command_palette,
    [
        /// Move selection to the next enabled command (`Down`).
        CommandNext,
        /// Move selection to the previous enabled command (`Up`).
        CommandPrev,
        /// Jump to the first enabled command (`Home`).
        CommandFirst,
        /// Jump to the last enabled command (`End`).
        CommandLast,
        /// Execute the selected command and dismiss (`Enter`).
        CommandConfirm,
        /// Dismiss the command palette (`Esc`).
        CommandCancel,
    ]
);

/// Key context of the command palette modal surface.
pub const CONTEXT: &str = "MkCommandPalette";

/// Default maximum height of the scrollable results list in logical px.
const DEFAULT_MAX_HEIGHT: f32 = 380.0;
/// Maximum panel width in logical px before viewport clamping (`viewport.width - 32`).
const PANEL_MAX_WIDTH: f32 = 560.0;
const VIEWPORT_MARGIN: f32 = 32.0;
/// Height of a single-line command row in logical px.
const ROW_HEIGHT: f32 = 36.0;
/// Height of a two-line command row (with description) in logical px.
const ROW_HEIGHT_WITH_DESC: f32 = 48.0;
/// Height of a group section header in logical px.
const GROUP_HEADER_HEIGHT: f32 = 26.0;
/// Vertical padding around the results list inside [`ScrollArea`].
const LIST_PAD_Y: f32 = 6.0;
/// Maximum number of rows that participate in the opening stagger.
const STAGGER_CAP: usize = 12;
/// Duration of the panel entrance fade/slide (`250 ms`).
const PANEL_OPEN_DURATION: Duration = motion::duration::FAST;
/// Vertical travel (px) of the panel on open.
const PANEL_TRAVEL: f32 = 10.0;

struct CommandPaletteKeysReady;
impl Global for CommandPaletteKeysReady {}

/// Registers the [`CONTEXT`] (`"MkCommandPalette"`) key bindings. Idempotent.
pub(crate) fn bind_keys(cx: &mut App) {
    if cx.has_global::<CommandPaletteKeysReady>() {
        return;
    }
    cx.set_global(CommandPaletteKeysReady);
    use gpui::KeyBinding;
    let c = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("down", CommandNext, c),
        KeyBinding::new("up", CommandPrev, c),
        KeyBinding::new("home", CommandFirst, c),
        KeyBinding::new("end", CommandLast, c),
        KeyBinding::new("enter", CommandConfirm, c),
        KeyBinding::new("escape", CommandCancel, c),
    ]);
}

/// Callback invoked when an enabled [`CommandItem`] is executed.
pub type CommandSelectFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;
/// Callback invoked when [`CommandPalette`] is dismissed.
pub type CommandDismissFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

// ---------------------------------------------------------------------------------------------
// Pure fuzzy search engine
// ---------------------------------------------------------------------------------------------

/// Result of a fuzzy match from [`fuzzy_match`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FuzzyMatch {
    /// Match score (higher is better). `0` for an empty or whitespace-only query.
    pub score: i32,
    /// UTF-8 byte start offsets of each matched character in `candidate`, sorted ascending.
    ///
    /// Every offset lies on a valid UTF-8 `char` boundary in `candidate`.
    pub positions: Vec<usize>,
}

#[derive(Clone, Copy)]
struct HayChar {
    byte_idx: usize,
    folded: char,
    word_start: bool,
}

fn is_separator(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '-' | '_' | '/' | '.' | ':' | '\\')
}

/// Matches `query` against `candidate` using case-insensitive Unicode subsequence matching.
///
/// Bonuses are awarded for prefix matches, word-start hits (after separators or camelCase
/// transitions), contiguous runs, and direct substring matches; shorter candidates break ties
/// ahead of longer ones.
///
/// An empty or whitespace-only `query` returns `Some(FuzzyMatch { score: 0, positions: Vec::new() })`.
/// Returns `None` when the characters of `query` do not appear in order in `candidate`.
///
/// `FuzzyMatch::positions` contains UTF-8 byte start offsets in `candidate`.
///
/// ```
/// use mk_ui::command_palette::fuzzy_match;
///
/// assert_eq!(fuzzy_match("   ", "Abrir").map(|m| (m.score, m.positions)), Some((0, vec![])));
/// let prefix = fuzzy_match("abr", "Abrir archivo").unwrap();
/// let middle = fuzzy_match("abr", "Reabrir archivo").unwrap();
/// assert!(prefix.score > middle.score);
/// assert!(fuzzy_match("xyz", "Abrir").is_none());
/// ```
pub fn fuzzy_match(query: &str, candidate: &str) -> Option<FuzzyMatch> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Some(FuzzyMatch {
            score: 0,
            positions: Vec::new(),
        });
    }

    let mut hay: Vec<HayChar> = Vec::with_capacity(candidate.len());
    let mut prev_ch: Option<char> = None;
    for (byte_idx, ch) in candidate.char_indices() {
        let word_start = match prev_ch {
            None => true,
            Some(p) => is_separator(p) || (p.is_lowercase() && ch.is_uppercase()),
        };
        for lc in ch.to_lowercase() {
            hay.push(HayChar {
                byte_idx,
                folded: lc,
                word_start,
            });
        }
        prev_ch = Some(ch);
    }

    let needle_full: Vec<char> = trimmed.chars().flat_map(char::to_lowercase).collect();
    if needle_full.is_empty() {
        return Some(FuzzyMatch {
            score: 0,
            positions: Vec::new(),
        });
    }

    // 1. Direct contiguous substring match (best occurrence wins, e.g. prefix/word-start over mid-word).
    if needle_full.len() <= hay.len() {
        let mut best_direct: Option<(i32, usize)> = None;
        for start in 0..=(hay.len() - needle_full.len()) {
            let matches_here = hay[start..start + needle_full.len()]
                .iter()
                .zip(needle_full.iter())
                .all(|(h, &n)| h.folded == n);
            if !matches_here {
                continue;
            }
            let boundary_bonus = if start == 0 {
                40
            } else if hay[start].word_start {
                25
            } else {
                0
            };
            let pos_penalty = ((start as i32) * 2).min(40);
            let len_penalty = (hay.len() as i32) / 3;
            let score = 100 + boundary_bonus - pos_penalty - len_penalty;
            if best_direct.is_none_or(|(best_s, _)| score > best_s) {
                best_direct = Some((score, start));
            }
        }
        if let Some((score, start)) = best_direct {
            let mut positions = Vec::with_capacity(needle_full.len());
            for h in &hay[start..start + needle_full.len()] {
                if positions.last() != Some(&h.byte_idx) {
                    positions.push(h.byte_idx);
                }
            }
            return Some(FuzzyMatch { score, positions });
        }
    }

    // 2. Subsequence match (ignoring internal whitespace in query).
    let needle: Vec<char> = needle_full
        .into_iter()
        .filter(|c| !c.is_whitespace())
        .collect();
    if needle.is_empty() {
        return Some(FuzzyMatch {
            score: 0,
            positions: Vec::new(),
        });
    }

    let mut score: i32 = 0;
    let mut at = 0_usize;
    let mut prev_idx: Option<usize> = None;
    let mut positions = Vec::with_capacity(needle.len());

    for &nc in &needle {
        let found = (at..hay.len()).find(|&i| hay[i].folded == nc)?;
        let hc = hay[found];
        score += 10;
        if found == 0 {
            score += 25;
        } else if hc.word_start {
            score += 18;
        }
        match prev_idx {
            None => {
                score -= (found as i32).min(20);
            }
            Some(p) if found == p + 1 => {
                score += 15;
            }
            Some(p) => {
                score -= (((found - p - 1) as i32) * 2).min(16);
            }
        }
        if positions.last() != Some(&hc.byte_idx) {
            positions.push(hc.byte_idx);
        }
        prev_idx = Some(found);
        at = found + 1;
    }

    score -= (hay.len() as i32) / 4;
    Some(FuzzyMatch { score, positions })
}

/// Converts UTF-8 byte start offsets from [`FuzzyMatch::positions`] into sorted, merged,
/// non-overlapping byte `Range<usize>` values guaranteed to lie on UTF-8 `char` boundaries of `text`.
fn highlight_ranges(text: &str, positions: &[usize]) -> Vec<Range<usize>> {
    let mut ranges: Vec<Range<usize>> = Vec::with_capacity(positions.len());
    for &pos in positions {
        let Some(ch) = text.get(pos..).and_then(|s| s.chars().next()) else {
            continue;
        };
        let end = pos + ch.len_utf8();
        if let Some(last) = ranges.last_mut() {
            if last.end == pos {
                last.end = end;
                continue;
            }
            if pos < last.end {
                continue;
            }
        }
        ranges.push(pos..end);
    }
    ranges
}

// ---------------------------------------------------------------------------------------------
// Command data model
// ---------------------------------------------------------------------------------------------

/// One executable command entry in a [`CommandPalette`].
#[derive(Clone)]
pub struct CommandItem {
    pub id: SharedString,
    pub label: SharedString,
    pub group: SharedString,
    pub description: Option<SharedString>,
    pub icon: Option<Icon>,
    pub shortcut: Option<SharedString>,
    pub keywords: Option<SharedString>,
    pub disabled: bool,
    pub on_select: Option<CommandSelectFn>,
}

impl fmt::Debug for CommandItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommandItem")
            .field("id", &self.id)
            .field("label", &self.label)
            .field("group", &self.group)
            .field("description", &self.description)
            .field("icon", &self.icon)
            .field("shortcut", &self.shortcut)
            .field("keywords", &self.keywords)
            .field("disabled", &self.disabled)
            .field("on_select", &self.on_select.is_some())
            .finish()
    }
}

impl CommandItem {
    /// Creates an enabled command with `id` and `label`.
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            group: SharedString::default(),
            description: None,
            icon: None,
            shortcut: None,
            keywords: None,
            disabled: false,
            on_select: None,
        }
    }

    /// Assigns a section group title (defaults to `""`, ungrouped).
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = group.into();
        self
    }

    /// Sets optional secondary description text shown under the label.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Sets the leading 16 px icon.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Sets the right-aligned keyboard shortcut hint.
    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// Sets extra search keywords matched when the label itself does not match.
    pub fn keywords(mut self, keywords: impl Into<SharedString>) -> Self {
        self.keywords = Some(keywords.into());
        self
    }

    /// Disables selection and dims the row to [`DISABLED_OPACITY`].
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Callback invoked when the command is activated by `Enter` or pointer click.
    pub fn on_select(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

/// A titled group of [`CommandItem`] entries for [`CommandPalette::groups`].
#[derive(Clone, Debug)]
pub struct CommandGroup {
    pub title: SharedString,
    pub items: Vec<CommandItem>,
}

impl CommandGroup {
    /// Creates a group with `title` and `items`.
    pub fn new(
        title: impl Into<SharedString>,
        items: impl IntoIterator<Item = CommandItem>,
    ) -> Self {
        Self {
            title: title.into(),
            items: items.into_iter().collect(),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Filtering, grouping & keyboard stepping
// ---------------------------------------------------------------------------------------------

enum DisplayEntry {
    Header(SharedString),
    Item {
        item: CommandItem,
        positions: Vec<usize>,
        cmd_row_ix: usize,
    },
}

impl DisplayEntry {
    fn is_selectable(&self) -> bool {
        matches!(self, Self::Item { item, .. } if !item.disabled)
    }

    fn height(&self) -> f32 {
        match self {
            Self::Header(_) => GROUP_HEADER_HEIGHT,
            Self::Item { item, .. } => {
                if item.description.is_some() {
                    ROW_HEIGHT_WITH_DESC
                } else {
                    ROW_HEIGHT
                }
            }
        }
    }
}

struct ScoredItem {
    item: CommandItem,
    positions: Vec<usize>,
    score: i32,
    order: usize,
}

fn build_display_entries(items: Vec<CommandItem>, query: &str) -> Vec<DisplayEntry> {
    let trimmed = query.trim();
    let mut scored: Vec<ScoredItem> = if trimmed.is_empty() {
        items
            .into_iter()
            .enumerate()
            .map(|(order, item)| ScoredItem {
                item,
                positions: Vec::new(),
                score: 0,
                order,
            })
            .collect()
    } else {
        let mut matched: Vec<ScoredItem> = items
            .into_iter()
            .enumerate()
            .filter_map(|(order, item)| {
                if let Some(m) = fuzzy_match(trimmed, &item.label) {
                    return Some(ScoredItem {
                        item,
                        positions: m.positions,
                        score: m.score,
                        order,
                    });
                }
                let extra = item
                    .description
                    .as_deref()
                    .and_then(|d| fuzzy_match(trimmed, d))
                    .or_else(|| {
                        item.keywords
                            .as_deref()
                            .and_then(|k| fuzzy_match(trimmed, k))
                    })
                    .or_else(|| {
                        (!item.group.is_empty())
                            .then(|| fuzzy_match(trimmed, &item.group))
                            .flatten()
                    });
                extra.map(|m| ScoredItem {
                    item,
                    positions: Vec::new(),
                    score: m.score - 20,
                    order,
                })
            })
            .collect();
        matched.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.order.cmp(&b.order)));
        matched
    };

    // Bucket by group in first-seen order so group headers never repeat.
    struct GroupBucket {
        title: SharedString,
        rows: Vec<(CommandItem, Vec<usize>)>,
    }
    let mut group_indices: HashMap<SharedString, usize> = HashMap::new();
    let mut buckets: Vec<GroupBucket> = Vec::new();
    for entry in scored.drain(..) {
        let gname = entry.item.group.clone();
        if let Some(&bucket_ix) = group_indices.get(&gname) {
            buckets[bucket_ix].rows.push((entry.item, entry.positions));
        } else {
            let bucket_ix = buckets.len();
            group_indices.insert(gname.clone(), bucket_ix);
            buckets.push(GroupBucket {
                title: gname,
                rows: vec![(entry.item, entry.positions)],
            });
        }
    }

    let mut out = Vec::new();
    let mut cmd_row_ix = 0_usize;
    for bucket in buckets {
        if !bucket.title.is_empty() {
            out.push(DisplayEntry::Header(bucket.title));
        }
        for (item, positions) in bucket.rows {
            out.push(DisplayEntry::Item {
                item,
                positions,
                cmd_row_ix,
            });
            cmd_row_ix += 1;
        }
    }
    out
}

fn first_selectable(entries: &[DisplayEntry]) -> Option<usize> {
    entries.iter().position(DisplayEntry::is_selectable)
}

fn last_selectable(entries: &[DisplayEntry]) -> Option<usize> {
    entries.iter().rposition(DisplayEntry::is_selectable)
}

fn step_selectable(entries: &[DisplayEntry], from: Option<usize>, dir: i32) -> Option<usize> {
    let n = entries.len();
    if n == 0 {
        return None;
    }
    if dir == 0 {
        return from.filter(|&i| entries.get(i).is_some_and(DisplayEntry::is_selectable));
    }
    let step = if dir > 0 { 1_isize } else { -1_isize };
    match from.filter(|&i| i < n) {
        None => {
            if step > 0 {
                first_selectable(entries)
            } else {
                last_selectable(entries)
            }
        }
        Some(f) => (1..=n).find_map(|k| {
            let idx = (f as isize + step * k as isize).rem_euclid(n as isize) as usize;
            entries[idx].is_selectable().then_some(idx)
        }),
    }
}

fn scroll_target_for_entry(entries: &[DisplayEntry], ix: usize) -> usize {
    if Some(ix) == first_selectable(entries) && ix > 0 {
        // Include the leading group header when jumping to the very first selectable row.
        if matches!(entries.get(ix - 1), Some(DisplayEntry::Header(_))) {
            return ix - 1;
        }
    }
    ix
}

// ---------------------------------------------------------------------------------------------
// Internal state & Esc interceptor
// ---------------------------------------------------------------------------------------------

struct CommandEscWatch {
    dismiss: Rc<RefCell<Option<CommandDismissFn>>>,
    panel_focus: Rc<RefCell<Option<FocusHandle>>>,
    input_focus: Rc<RefCell<Option<FocusHandle>>>,
    prev_focus: Rc<RefCell<Option<FocusHandle>>>,
    _sub: Subscription,
}

impl CommandEscWatch {
    fn new(cx: &mut Context<Self>) -> Self {
        let dismiss: Rc<RefCell<Option<CommandDismissFn>>> = Rc::new(RefCell::new(None));
        let panel_focus: Rc<RefCell<Option<FocusHandle>>> = Rc::new(RefCell::new(None));
        let input_focus: Rc<RefCell<Option<FocusHandle>>> = Rc::new(RefCell::new(None));
        let prev_focus: Rc<RefCell<Option<FocusHandle>>> = Rc::new(RefCell::new(None));

        let d = dismiss.clone();
        let pf = panel_focus.clone();
        let inf = input_focus.clone();
        let prev = prev_focus.clone();
        let sub = cx.intercept_keystrokes(move |ev, window, cx| {
            if ev.keystroke.key == "escape" && ev.keystroke.modifiers == Modifiers::default() {
                restore_focus_if_inside(
                    pf.borrow().as_ref(),
                    inf.borrow().as_ref(),
                    &prev,
                    window,
                    cx,
                );
                if let Some(f) = d.borrow().clone() {
                    f(window, cx);
                }
                cx.stop_propagation();
            }
        });

        Self {
            dismiss,
            panel_focus,
            input_focus,
            prev_focus,
            _sub: sub,
        }
    }
}

fn is_focus_inside(
    panel_focus: Option<&FocusHandle>,
    input_focus: Option<&FocusHandle>,
    window: &Window,
    cx: &App,
) -> bool {
    let p_in = panel_focus.is_some_and(|h| h.contains_focused(window, cx));
    let i_in = input_focus.is_some_and(|h| h.contains_focused(window, cx));
    p_in || i_in
}

fn restore_focus_if_inside(
    panel_focus: Option<&FocusHandle>,
    input_focus: Option<&FocusHandle>,
    prev_focus: &Rc<RefCell<Option<FocusHandle>>>,
    window: &mut Window,
    cx: &App,
) {
    let prev = prev_focus.borrow_mut().take();
    if is_focus_inside(panel_focus, input_focus, window, cx) {
        if let Some(p) = prev {
            window.focus(&p);
        } else {
            window.blur();
        }
    }
}

struct CommandPaletteState {
    was_open: bool,
    opened_at: Option<Instant>,
    last_query: String,
    highlighted: Option<usize>,
    keyboard_nav: bool,
    pending_confirm: Rc<Cell<Option<usize>>>,
    focus: FocusHandle,
    prev_focus: Rc<RefCell<Option<FocusHandle>>>,
    scroll: ScrollHandle,
    observed_input_id: Option<EntityId>,
    _input_sub: Option<Subscription>,
    open_flag: Rc<Cell<bool>>,
    active_input_focus: Rc<RefCell<Option<FocusHandle>>>,
    _focus_out: Option<Subscription>,
    pill: SlideIndicator,
}

impl CommandPaletteState {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(false);
        let open_flag = Rc::new(Cell::new(false));
        let active_input_focus: Rc<RefCell<Option<FocusHandle>>> = Rc::new(RefCell::new(None));

        let open_ref = open_flag.clone();
        let trap_handle = focus.clone();
        let input_ref = active_input_focus.clone();
        let focus_out = window.on_focus_out(&focus, cx, move |_, window, cx| {
            if open_ref.get()
                && window.focused(cx).is_some()
                && !trap_handle.contains_focused(window, cx)
            {
                let target = input_ref.borrow().clone().unwrap_or(trap_handle.clone());
                window.focus(&target);
            }
        });

        Self {
            was_open: false,
            opened_at: None,
            last_query: String::new(),
            highlighted: None,
            keyboard_nav: false,
            pending_confirm: Rc::new(Cell::new(None)),
            focus,
            prev_focus: Rc::new(RefCell::new(None)),
            scroll: ScrollHandle::new(),
            observed_input_id: None,
            _input_sub: None,
            open_flag,
            active_input_focus,
            _focus_out: Some(focus_out),
            pill: SlideIndicator::with_motion(IndicatorMotion::Tween {
                duration: Duration::from_millis(250),
                ease: ease::SWATCH,
            }),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// CommandPalette element
// ---------------------------------------------------------------------------------------------

/// Modal fuzzy command palette overlay with grouped results, staggered `Enter::Rise` rows,
/// keyboard navigation (`Down` / `Up` / `Home` / `End` / `Enter` / `Esc`), and focus restoration.
#[derive(IntoElement)]
pub struct CommandPalette {
    id: ElementId,
    theme: Theme,
    open: bool,
    query: Option<SharedString>,
    input: Option<Entity<TextField>>,
    items: Vec<CommandItem>,
    placeholder: SharedString,
    empty_label: SharedString,
    opened_at_override: Option<Option<Instant>>,
    max_height: Pixels,
    on_dismiss: Option<CommandDismissFn>,
}

impl CommandPalette {
    /// Creates a closed command palette with `id` and `theme`.
    pub fn new(id: impl Into<ElementId>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            open: false,
            query: None,
            input: None,
            items: Vec::new(),
            placeholder: SharedString::new_static("Buscar comando…"),
            empty_label: SharedString::new_static("Sin resultados"),
            opened_at_override: None,
            max_height: px(DEFAULT_MAX_HEIGHT),
            on_dismiss: None,
        }
    }

    /// Whether the palette modal is currently open.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Overrides the filter query string (when omitted and [`CommandPalette::input`] is set, reads
    /// `input.read(cx).text()`).
    pub fn query(mut self, query: impl Into<SharedString>) -> Self {
        self.query = Some(query.into());
        self
    }

    /// Optional embedded [`TextField`] placed in the search header.
    ///
    /// When provided without [`CommandPalette::query`], its text drives the fuzzy filter; when the
    /// palette opens, focus moves automatically into the field while keeping `Down`, `Up`, `Home`,
    /// `End`, `Enter`, and `Esc` active for list navigation and execution.
    pub fn input(mut self, input: Entity<TextField>) -> Self {
        self.input = Some(input);
        self
    }

    /// Appends individual [`CommandItem`] entries.
    pub fn items(mut self, items: impl IntoIterator<Item = CommandItem>) -> Self {
        self.items.extend(items);
        self
    }

    /// Appends titled [`CommandGroup`] sections (each item receives the group's title).
    pub fn groups(mut self, groups: impl IntoIterator<Item = CommandGroup>) -> Self {
        for group in groups {
            let title = group.title;
            for mut item in group.items {
                item.group = title.clone();
                self.items.push(item);
            }
        }
        self
    }

    /// Placeholder shown when there is no [`TextField`] input and the query is empty.
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// Title shown in [`EmptyState`] when no command matches the query.
    pub fn empty_label(mut self, empty_label: impl Into<SharedString>) -> Self {
        self.empty_label = empty_label.into();
        self
    }

    /// Overrides the opening timestamp used by the entrance animation (`None` disables animation).
    pub fn opened_at(mut self, opened_at: Option<Instant>) -> Self {
        self.opened_at_override = Some(opened_at);
        self
    }

    /// Maximum height of the scrollable results area in pixels (default `380 px`).
    pub fn max_height(mut self, max_height: Pixels) -> Self {
        self.max_height = max_height.max(px(0.0));
        self
    }

    /// Callback invoked on `Esc`, scrim click, or after executing an item.
    pub fn on_dismiss(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for CommandPalette {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        bind_keys(cx);

        let base_id = self.id.clone();
        let state_id = ElementId::NamedChild(Box::new(base_id.clone()), "state".into());
        let state = window.use_keyed_state(state_id, cx, CommandPaletteState::new);

        let query: SharedString = match (&self.query, &self.input) {
            (Some(q), _) => q.clone(),
            (None, Some(tf)) => tf.read(cx).text().to_string().into(),
            (None, None) => SharedString::default(),
        };

        let entries: Rc<[DisplayEntry]> = build_display_entries(self.items, &query).into();
        let input_focus = self.input.as_ref().map(|tf| tf.read(cx).focus_handle(cx));

        // Subscribe to embedded TextField edits so typing immediately re-filters the list.
        let sub_to_install = self.input.as_ref().and_then(|tf| {
            let needs_sub = state.read(cx).observed_input_id != Some(tf.entity_id());
            needs_sub.then(|| {
                let id = tf.entity_id();
                let sub = window.subscribe(tf, cx, |_, ev: &TextFieldEvent, window, _| {
                    if *ev == TextFieldEvent::Changed {
                        window.refresh();
                    }
                });
                (id, sub)
            })
        });

        let currently_focused = window.focused(cx);
        let (
            state_opened_at,
            highlighted,
            keyboard_nav,
            pending_confirm,
            panel_focus,
            prev_focus_cell,
            scroll,
            pill,
        ) = state.update(cx, |s, cx| {
            s.open_flag.set(self.open);
            *s.active_input_focus.borrow_mut() = input_focus.clone();

            if let Some((id, sub)) = sub_to_install {
                s.observed_input_id = Some(id);
                s._input_sub = Some(sub);
            } else if self.input.is_none() {
                s.observed_input_id = None;
                s._input_sub = None;
            }

            if self.open && !s.was_open {
                s.was_open = true;
                s.opened_at = Some(motion::now());
                s.last_query = query.to_string();
                s.highlighted = first_selectable(&entries);
                s.keyboard_nav = false;
                s.pending_confirm.set(None);
                s.pill.select(None);
                s.scroll.set_offset(point(px(0.0), px(0.0)));

                let is_inside = currently_focused.as_ref().is_some_and(|h| {
                    h == &s.focus
                        || s.focus.contains_focused(window, cx)
                        || input_focus.as_ref().is_some_and(|ih| ih == h)
                });
                if !is_inside {
                    *s.prev_focus.borrow_mut() = currently_focused;
                }
                let target = input_focus.as_ref().unwrap_or(&s.focus);
                window.focus(target);
            } else if !self.open && s.was_open {
                s.was_open = false;
                s.opened_at = None;
                s.highlighted = None;
                s.keyboard_nav = false;
                s.pending_confirm.set(None);
                s.pill.select(None);
                restore_focus_if_inside(
                    Some(&s.focus),
                    input_focus.as_ref(),
                    &s.prev_focus,
                    window,
                    cx,
                );
            } else if self.open {
                if query.as_ref() != s.last_query {
                    s.last_query = query.to_string();
                    s.highlighted = first_selectable(&entries);
                    s.pending_confirm.set(None);
                    s.pill.select(None);
                    s.scroll.set_offset(point(px(0.0), px(0.0)));
                } else if !s
                    .highlighted
                    .is_some_and(|ix| entries.get(ix).is_some_and(DisplayEntry::is_selectable))
                {
                    s.highlighted = first_selectable(&entries);
                }
            }

            (
                s.opened_at,
                s.highlighted,
                s.keyboard_nav,
                s.pending_confirm.clone(),
                s.focus.clone(),
                s.prev_focus.clone(),
                s.scroll.clone(),
                s.pill.clone(),
            )
        });

        #[cfg(test)]
        crate::render_log::note(&base_id.to_string(), self.open);
        if !self.open {
            return div().into_any_element();
        }

        // Window-level Esc interceptor while open.
        let esc_id = ElementId::NamedChild(Box::new(base_id.clone()), "esc".into());
        let watch = window.use_keyed_state(esc_id, cx, |_, cx| CommandEscWatch::new(cx));
        let dismiss_esc = self.on_dismiss.clone();
        let pf_esc = panel_focus.clone();
        let inf_esc = input_focus.clone();
        let prev_esc = prev_focus_cell.borrow().clone();
        watch.update(cx, |w, _| {
            *w.dismiss.borrow_mut() = dismiss_esc;
            *w.panel_focus.borrow_mut() = Some(pf_esc);
            *w.input_focus.borrow_mut() = inf_esc;
            *w.prev_focus.borrow_mut() = prev_esc;
        });

        let theme = self.theme;
        let c = theme.colors;
        let ty = theme.typography;
        let vp = window.viewport_size();
        let vp_w = f32::from(vp.width);
        let vp_h = f32::from(vp.height);

        let opened_at = match self.opened_at_override {
            Some(ov) => ov,
            None => state_opened_at,
        };
        let elapsed = opened_at.map(|t| motion::now().saturating_duration_since(t));
        let panel_p = match elapsed {
            Some(el) if !reduced_motion() && el < PANEL_OPEN_DURATION => {
                let raw = (el.as_secs_f32() / PANEL_OPEN_DURATION.as_secs_f32()).clamp(0.0, 1.0);
                ease::POP.solve(raw)
            }
            _ => 1.0,
        };
        let scrim_alpha = c.scrim.a * panel_p.clamp(0.0, 1.0);
        let panel_opacity = panel_p.clamp(0.0, 1.0);
        let panel_dy = -PANEL_TRAVEL * (1.0 - panel_p);

        let cmd_count = entries
            .iter()
            .filter(|e| matches!(e, DisplayEntry::Item { .. }))
            .count();
        let animated_rows = cmd_count.min(STAGGER_CAP);
        let total_anim = if animated_rows > 0 {
            Stagger::MENU.total(animated_rows).max(PANEL_OPEN_DURATION)
        } else {
            PANEL_OPEN_DURATION
        };
        let anim_running = !reduced_motion() && elapsed.is_some_and(|el| el < total_anim);

        // Shared callbacks for navigation, execution, and dismissal.
        let move_highlight = {
            let state = state.clone();
            let entries = entries.clone();
            Rc::new(move |dir: i32, edge: Option<bool>, cx: &mut App| {
                state.update(cx, |s, cx| {
                    let next = match edge {
                        Some(false) => first_selectable(&entries),
                        Some(true) => last_selectable(&entries),
                        None => step_selectable(&entries, s.highlighted, dir),
                    };
                    if s.highlighted != next || !s.keyboard_nav {
                        s.highlighted = next;
                        s.keyboard_nav = true;
                        if let Some(ix) = next {
                            s.scroll
                                .scroll_to_item(scroll_target_for_entry(&entries, ix));
                        }
                        cx.notify();
                    }
                });
            })
        };

        let execute_index = {
            let entries = entries.clone();
            let on_dismiss = self.on_dismiss.clone();
            let pf = panel_focus.clone();
            let inf = input_focus.clone();
            let prev = prev_focus_cell.clone();
            Rc::new(move |ix: usize, window: &mut Window, cx: &mut App| {
                let Some(DisplayEntry::Item { item, .. }) = entries.get(ix) else {
                    return;
                };
                if item.disabled {
                    return;
                }
                let before_focus = window.focused(cx);
                if let Some(cb) = &item.on_select {
                    cb(window, cx);
                }
                if window.focused(cx) == before_focus {
                    restore_focus_if_inside(Some(&pf), inf.as_ref(), &prev, window, cx);
                } else {
                    *prev.borrow_mut() = None;
                }
                if let Some(d) = &on_dismiss {
                    d(window, cx);
                }
            })
        };

        let dismiss_now: CommandDismissFn = {
            let on_dismiss = self.on_dismiss.clone();
            let pf = panel_focus.clone();
            let inf = input_focus.clone();
            let prev = prev_focus_cell;
            Rc::new(move |window, cx| {
                restore_focus_if_inside(Some(&pf), inf.as_ref(), &prev, window, cx);
                if let Some(d) = &on_dismiss {
                    d(window, cx);
                }
            })
        };

        // Geometry: centered horizontally in the upper third of the viewport.
        let panel_w = PANEL_MAX_WIDTH.min((vp_w - VIEWPORT_MARGIN).max(0.0));
        let top_y = (vp_h * 0.14).clamp(16.0, 120.0);
        let header_h = 48.0_f32;
        let max_body_h = (vp_h - top_y - 16.0 - header_h - 8.0).max(72.0);
        let max_list_h = f32::from(self.max_height).min(max_body_h);

        // Search header: Icon::Search + TextField (or static query/placeholder) + "Esc" chip.
        let esc_chip = div()
            .id(ElementId::NamedChild(
                Box::new(base_id.clone()),
                "esc-chip".into(),
            ))
            .flex_none()
            .px(px(6.0))
            .py(px(2.0))
            .rounded(px(Radius::XS))
            .bg(c.surface_3)
            .border_1()
            .border_color(c.outline_soft)
            .font_family(ty.mono_family)
            .text_size(px(11.0))
            .line_height(px(16.0))
            .text_color(c.muted)
            .whitespace_nowrap()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click({
                let dismiss = dismiss_now.clone();
                move |_, window, cx| dismiss(window, cx)
            })
            .child("Esc");

        let input_slot: AnyElement = match self.input {
            Some(tf) => div().flex_1().min_w_0().child(tf).into_any_element(),
            None => {
                let (text, color) = if query.is_empty() {
                    (self.placeholder, c.muted)
                } else {
                    (query, c.text)
                };
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .font_family(ty.ui_family)
                    .text_size(px(ty.ui_size_md))
                    .line_height(px(20.0))
                    .text_color(color)
                    .child(text)
                    .into_any_element()
            }
        };

        let header = div()
            .flex_none()
            .w_full()
            .h(px(header_h))
            .px(px(14.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .border_b_1()
            .border_color(c.outline_soft)
            .child(
                div()
                    .size(px(16.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(Icon::Search, 16.0, c.muted)),
            )
            .child(input_slot)
            .child(esc_chip);

        // Results area (ScrollArea with fade_edges) or EmptyState.
        let any_icon = entries
            .iter()
            .any(|e| matches!(e, DisplayEntry::Item { item, .. } if item.icon.is_some()));
        let hl_style = HighlightStyle {
            color: Some(c.accent.into()),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..Default::default()
        };
        let ring_color = theme.focus_ring();
        let has_input = input_focus.is_some();

        let body: AnyElement = if entries.is_empty() {
            let empty_box = div().w_full().px(px(8.0)).py(px(8.0)).child(
                EmptyState::new(&theme, self.empty_label)
                    .icon(Icon::Search)
                    .padding_y(24.0),
            );
            layout_probe::mark(
                empty_box,
                BoxKind::Widget,
                format!("{base_id}-empty"),
                false,
            )
            .into_any_element()
        } else {
            let content_h: f32 =
                entries.iter().map(DisplayEntry::height).sum::<f32>() + LIST_PAD_Y * 2.0;
            let list_h = content_h.min(max_list_h);
            let cmd_count = entries
                .iter()
                .filter(|e| matches!(e, DisplayEntry::Item { .. }))
                .count();
            let selected_cmd_row_ix = highlighted.and_then(|sel_ix| match entries.get(sel_ix) {
                Some(DisplayEntry::Item {
                    item, cmd_row_ix, ..
                }) if !item.disabled => Some(*cmd_row_ix),
                _ => None,
            });
            pill.truncate_items(cmd_count);
            pill.select(selected_cmd_row_ix);

            let mut children: Vec<AnyElement> = Vec::with_capacity(entries.len());
            for (ix, entry) in entries.iter().enumerate() {
                match entry {
                    DisplayEntry::Header(title) => {
                        let header_el = div()
                            .w_full()
                            .h(px(GROUP_HEADER_HEIGHT))
                            .flex_none()
                            .px(px(10.0))
                            .pt(px(6.0))
                            .pb(px(2.0))
                            .flex()
                            .items_center()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(SectionLabel::new(&theme, title.clone()));
                        children.push(header_el.into_any_element());
                    }
                    DisplayEntry::Item {
                        item,
                        positions,
                        cmd_row_ix,
                    } => {
                        let enabled = !item.disabled;
                        let is_selected = enabled && highlighted == Some(ix);
                        let show_ring = is_selected && keyboard_nav && !has_input;

                        let base_bg = if is_selected {
                            theme.selected_fill()
                        } else {
                            c.surface_2
                        };
                        let fg = if is_selected {
                            theme.on_selected()
                        } else {
                            c.text
                        };
                        let icon_fg = if is_selected {
                            theme.on_selected()
                        } else {
                            c.muted
                        };
                        let desc_fg = if is_selected {
                            Rgba {
                                a: 0.82,
                                ..theme.on_selected()
                            }
                        } else {
                            c.muted
                        };
                        let shortcut_fg = if is_selected {
                            theme.on_selected()
                        } else {
                            c.muted
                        };
                        let hover_bg = state_layer(fg, base_bg, Interaction::Hover);
                        let press_bg = state_layer(fg, base_bg, Interaction::Press);

                        let row_id =
                            ElementId::NamedChild(Box::new(base_id.clone()), item.id.clone());
                        let row_sel = row_id.to_string();

                        let ranges = highlight_ranges(&item.label, positions);
                        let label_el: AnyElement = if ranges.is_empty() {
                            div()
                                .w_full()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .line_height(px(20.0))
                                .child(item.label.clone())
                                .into_any_element()
                        } else {
                            let st = StyledText::new(item.label.clone())
                                .with_highlights(ranges.into_iter().map(|r| (r, hl_style)));
                            div()
                                .w_full()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .line_height(px(20.0))
                                .child(st)
                                .into_any_element()
                        };

                        let text_block: AnyElement = if let Some(desc) = &item.description {
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .justify_center()
                                .child(label_el)
                                .child(
                                    div()
                                        .w_full()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .text_size(px(ty.ui_size_xs))
                                        .line_height(px(16.0))
                                        .text_color(desc_fg)
                                        .child(desc.clone()),
                                )
                                .into_any_element()
                        } else {
                            div().flex_1().min_w_0().child(label_el).into_any_element()
                        };

                        let row_h = if item.description.is_some() {
                            ROW_HEIGHT_WITH_DESC
                        } else {
                            ROW_HEIGHT
                        };

                        let mut row = div()
                            .id(row_id)
                            .debug_selector(move || row_sel)
                            .relative()
                            .w_full()
                            .h(px(row_h))
                            .flex_none()
                            .px(px(10.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .rounded(px(Radius::SM))
                            .font_family(ty.ui_family)
                            .text_size(px(ty.ui_size_md))
                            .text_color(fg)
                            .when(!enabled, |d| d.opacity(DISABLED_OPACITY))
                            .child(pill.item(*cmd_row_ix))
                            .when(enabled, |d| {
                                let state_hover = state.clone();
                                let exec = execute_index.clone();
                                d.cursor_pointer()
                                    .when(!is_selected, |d| d.hover(move |s| s.bg(hover_bg)))
                                    .active(move |s| s.bg(press_bg))
                                    .on_hover(move |hovered, _, cx| {
                                        if *hovered {
                                            state_hover.update(cx, |s, cx| {
                                                if s.highlighted != Some(ix) || s.keyboard_nav {
                                                    s.highlighted = Some(ix);
                                                    s.keyboard_nav = false;
                                                    cx.notify();
                                                }
                                            });
                                        }
                                    })
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .on_click(move |_, window, cx| exec(ix, window, cx))
                            })
                            .when(any_icon, |d| {
                                let icon_shift = if is_selected && !reduced_motion() {
                                    2.0
                                } else {
                                    0.0
                                };
                                d.child(
                                    div()
                                        .relative()
                                        .left(px(icon_shift))
                                        .size(px(16.0))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .when_some(item.icon, |slot, ic| {
                                            slot.child(icon(ic, 16.0, icon_fg))
                                        }),
                                )
                            })
                            .child(text_block)
                            .when_some(item.shortcut.clone(), |d, sc| {
                                d.child(
                                    div()
                                        .flex_none()
                                        .whitespace_nowrap()
                                        .font_family(ty.mono_family)
                                        .text_size(px(ty.ui_size_xs))
                                        .line_height(px(16.0))
                                        .text_color(shortcut_fg)
                                        .child(sc),
                                )
                            });

                        if show_ring {
                            row = row.child(
                                canvas(
                                    |_, _, _| (),
                                    move |bounds, (), window, _| {
                                        window.paint_quad(quad(
                                            bounds,
                                            Corners::all(px(Radius::SM)),
                                            transparent_black(),
                                            Edges::all(px(2.0)),
                                            ring_color,
                                            BorderStyle::Solid,
                                        ));
                                    },
                                )
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full(),
                            );
                        }

                        let animated_row: AnyElement =
                            if *cmd_row_ix < STAGGER_CAP && elapsed.is_some() {
                                motion::enter_with(
                                    row,
                                    Enter::Rise,
                                    None,
                                    *cmd_row_ix,
                                    Stagger::MENU,
                                    opened_at,
                                )
                                .w_full()
                                .flex_none()
                                .into_any_element()
                            } else {
                                row.into_any_element()
                            };
                        children.push(animated_row);
                    }
                }
            }

            let scroll_id = ElementId::NamedChild(Box::new(base_id.clone()), "scroll".into());
            ScrollArea::new(scroll_id, &theme)
                .track_scroll(scroll)
                .fade_edges(true)
                .fade_color(c.surface_2)
                .w_full()
                .h(px(list_h))
                .px(px(6.0))
                .py(px(LIST_PAD_Y))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .flex()
                        .flex_col()
                        .child(pill.layer(theme.selected_fill(), px(Radius::SM)))
                        .children(children),
                )
                .into_any_element()
        };

        let panel_sel = base_id.to_string();
        let left_x = ((vp_w - panel_w) * 0.5).max(0.0);

        let trap_target_next = input_focus.clone().unwrap_or_else(|| panel_focus.clone());
        let trap_target_prev = trap_target_next.clone();
        let trap_tf_next = trap_target_next.clone();
        let trap_tf_prev = trap_target_next.clone();

        let mut panel = div()
            .id(base_id.clone())
            .debug_selector(move || panel_sel)
            .absolute()
            .top(px(top_y + panel_dy))
            .left(px(left_x))
            .w(px(panel_w))
            .bg(c.surface_2)
            .rounded(px(Radius::MD))
            .border_1()
            .border_color(c.outline_soft)
            .shadow(elevation::shadow(&theme))
            .opacity(panel_opacity)
            .overflow_hidden()
            .flex()
            .flex_col()
            .font_family(ty.ui_family)
            .text_color(c.text)
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .key_context(CONTEXT)
            .track_focus(&panel_focus)
            // Keep focus trapped inside the palette while open.
            .capture_action(move |_: &FocusNext, window, cx| {
                window.focus(&trap_target_next);
                cx.stop_propagation();
            })
            .capture_action(move |_: &FocusPrev, window, cx| {
                window.focus(&trap_target_prev);
                cx.stop_propagation();
            })
            .capture_action(move |_: &tf_act::TabKey, window, cx| {
                window.focus(&trap_tf_next);
                cx.stop_propagation();
            })
            .capture_action(move |_: &tf_act::BackTab, window, cx| {
                window.focus(&trap_tf_prev);
                cx.stop_propagation();
            })
            // Capture navigation/confirm/cancel even while the embedded TextField is focused.
            .capture_action({
                let mv = move_highlight.clone();
                move |_: &tf_act::Down, _, cx| {
                    mv(1, None, cx);
                    cx.stop_propagation();
                }
            })
            .capture_action({
                let mv = move_highlight.clone();
                move |_: &tf_act::Up, _, cx| {
                    mv(-1, None, cx);
                    cx.stop_propagation();
                }
            })
            .capture_action({
                let mv = move_highlight.clone();
                move |_: &tf_act::Home, _, cx| {
                    mv(0, Some(false), cx);
                    cx.stop_propagation();
                }
            })
            .capture_action({
                let mv = move_highlight.clone();
                move |_: &tf_act::End, _, cx| {
                    mv(0, Some(true), cx);
                    cx.stop_propagation();
                }
            })
            .capture_action({
                let pending = pending_confirm.clone();
                let entries = entries.clone();
                move |_: &tf_act::Enter, _, cx| {
                    if let Some(ix) = highlighted
                        && entries.get(ix).is_some_and(DisplayEntry::is_selectable)
                        && pending.get().is_none()
                    {
                        pending.set(Some(ix));
                    }
                    cx.stop_propagation();
                }
            })
            .capture_action({
                let dismiss = dismiss_now.clone();
                move |_: &tf_act::Cancel, window, cx| {
                    dismiss(window, cx);
                    cx.stop_propagation();
                }
            })
            // Standard MkCommandPalette actions (when palette_focus itself is focused).
            .on_action({
                let mv = move_highlight.clone();
                move |_: &CommandNext, _, cx| mv(1, None, cx)
            })
            .on_action({
                let mv = move_highlight.clone();
                move |_: &CommandPrev, _, cx| mv(-1, None, cx)
            })
            .on_action({
                let mv = move_highlight.clone();
                move |_: &CommandFirst, _, cx| mv(0, Some(false), cx)
            })
            .on_action(move |_: &CommandLast, _, cx| move_highlight(0, Some(true), cx))
            .on_action({
                let pending = pending_confirm.clone();
                let entries = entries.clone();
                move |_: &CommandConfirm, _, _| {
                    if let Some(ix) = highlighted
                        && entries.get(ix).is_some_and(DisplayEntry::is_selectable)
                        && pending.get().is_none()
                    {
                        pending.set(Some(ix));
                    }
                }
            })
            .on_key_up(move |ev: &gpui::KeyUpEvent, window, cx| {
                if ev.keystroke.key == "enter"
                    && let Some(ix) = pending_confirm.take()
                {
                    execute_index(ix, window, cx);
                }
            })
            .on_action({
                let dismiss = dismiss_now.clone();
                move |_: &CommandCancel, window, cx| dismiss(window, cx)
            })
            .child(header)
            .child(body);

        if anim_running {
            panel = panel.child(
                canvas(
                    |_, _, _| (),
                    |_, (), window, _| motion::request_frame(window),
                )
                .absolute()
                .w(px(0.0))
                .h(px(0.0)),
            );
        }

        let marked_panel = layout_probe::mark(panel, BoxKind::Region, base_id.to_string(), false);

        let backdrop_id = ElementId::NamedChild(Box::new(base_id), "backdrop".into());
        let backdrop_sel = backdrop_id.to_string();
        let backdrop = div()
            .id(backdrop_id)
            .debug_selector(move || backdrop_sel)
            .absolute()
            .inset_0()
            .bg(Rgba {
                a: scrim_alpha,
                ..c.scrim
            })
            .occlude()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                dismiss_now(window, cx);
                cx.stop_propagation();
            });

        let overlay = div()
            .absolute()
            .top_0()
            .left_0()
            .w(vp.width)
            .h(vp.height)
            .child(backdrop)
            .child(marked_panel);

        deferred(
            anchored()
                .position(point(px(0.0), px(0.0)))
                .anchor(Corner::TopLeft)
                .child(overlay),
        )
        .with_priority(10)
        .into_any_element()
    }
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gpui::{Context, Entity, FocusHandle, IntoElement, ParentElement, Render, TestAppContext};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{
        assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{self, press, type_text};

    #[test]
    fn fuzzy_match_empty_whitespace_and_no_match() {
        assert_eq!(
            fuzzy_match("", "Abrir archivo"),
            Some(FuzzyMatch {
                score: 0,
                positions: Vec::new()
            })
        );
        assert_eq!(
            fuzzy_match("   \t\n", "Abrir archivo"),
            Some(FuzzyMatch {
                score: 0,
                positions: Vec::new()
            })
        );
        assert_eq!(fuzzy_match("xyz", "Abrir archivo"), None);
        assert_eq!(fuzzy_match("ba", "abc"), None);
    }

    #[test]
    fn fuzzy_match_scoring_prefers_prefix_word_start_and_contiguous() {
        let prefix = fuzzy_match("open", "Open file").unwrap();
        let word = fuzzy_match("open", "File open").unwrap();
        let mid = fuzzy_match("open", "Reopen file").unwrap();
        assert!(prefix.score > word.score, "prefix should beat word start");
        assert!(word.score > mid.score, "word start should beat mid-word");

        let acronym = fuzzy_match("nf", "New File").unwrap();
        let partial_word = fuzzy_match("nf", "In file").unwrap();
        assert!(
            acronym.score > partial_word.score,
            "word starts should beat mid-word + word-start"
        );

        let contig = fuzzy_match("git", "Git branch").unwrap();
        let scattered = fuzzy_match("git", "G_i_t branch").unwrap();
        assert!(
            contig.score > scattered.score,
            "contiguous should beat gapped"
        );

        let exact = fuzzy_match("save", "Save").unwrap();
        let longer = fuzzy_match("save", "Save all open workspace buffers").unwrap();
        assert!(exact.score > longer.score, "shorter candidate breaks ties");
    }

    #[test]
    fn fuzzy_match_unicode_and_utf8_highlight_boundaries() {
        let m = fuzzy_match("café", "Café con leche").unwrap();
        assert_eq!(m.positions, vec![0, 1, 2, 3]);
        assert_eq!(highlight_ranges("Café con leche", &m.positions), vec![0..5]);

        let candidate = "Ñandú rápido";
        let m2 = fuzzy_match("ñú", candidate).unwrap();
        // 'Ñ' is 2 bytes (0..2), 'a'(2), 'n'(3), 'd'(4), 'ú' starts at byte 5 (5..7).
        assert_eq!(m2.positions, vec![0, 5]);
        let ranges = highlight_ranges(candidate, &m2.positions);
        assert_eq!(ranges, vec![0..2, 5..7]);
        for r in ranges {
            assert!(candidate.is_char_boundary(r.start));
            assert!(candidate.is_char_boundary(r.end));
        }

        // Case-insensitive accented uppercase query vs lowercase candidate.
        assert!(fuzzy_match("ÁR", "árbol").is_some());
    }

    struct PaletteHarness {
        open: bool,
        with_input: bool,
        query: SharedString,
        input: Entity<TextField>,
        trigger_focus: FocusHandle,
        selected: Rc<RefCell<Vec<&'static str>>>,
        dismiss_count: Rc<Cell<u32>>,
        items: Vec<CommandItem>,
    }

    impl PaletteHarness {
        fn new(with_input: bool, cx: &mut Context<Self>) -> Self {
            let t = Theme::dark();
            let input = cx.new(|cx| TextField::new(t, cx).bare().placeholder("Buscar comando…"));
            let selected: Rc<RefCell<Vec<&'static str>>> = Rc::default();
            let push = |name: &'static str| {
                let s = selected.clone();
                move |_: &mut Window, _: &mut App| s.borrow_mut().push(name)
            };
            let items = vec![
                CommandItem::new("new-file", "Nuevo archivo")
                    .group("Archivo")
                    .icon(Icon::Plus)
                    .shortcut("Ctrl+N")
                    .on_select(push("new-file")),
                CommandItem::new("locked", "Acción bloqueada")
                    .group("Archivo")
                    .icon(Icon::Settings)
                    .disabled(true)
                    .on_select(push("locked")),
                CommandItem::new("branch", "Cambiar rama Git")
                    .group("Git")
                    .description("Checkout o creación rápida de rama")
                    .icon(Icon::GitBranch)
                    .shortcut("Ctrl+B")
                    .keywords("checkout branch")
                    .on_select(push("branch")),
                CommandItem::new("terminal", "Abrir terminal")
                    .group("Vista")
                    .icon(Icon::Terminal)
                    .shortcut("Ctrl+`")
                    .on_select(push("terminal")),
            ];
            Self {
                open: false,
                with_input,
                query: SharedString::default(),
                input,
                trigger_focus: cx.focus_handle().tab_index(0).tab_stop(true),
                selected,
                dismiss_count: Rc::new(Cell::new(0)),
                items,
            }
        }
    }

    impl Render for PaletteHarness {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let this = cx.entity();
            let dismiss_count = self.dismiss_count.clone();

            let trigger = div()
                .id("cp-open-btn")
                .debug_selector(|| "cp-open-btn".to_string())
                .track_focus(&self.trigger_focus)
                .px(px(12.0))
                .py(px(6.0))
                .on_click(cx.listener(|h, _, _, cx| {
                    h.open = true;
                    cx.notify();
                }))
                .child("Open palette");

            let mut palette = CommandPalette::new("cmd-pal", &t)
                .open(self.open)
                .items(self.items.clone())
                .on_dismiss(move |_, cx| {
                    dismiss_count.set(dismiss_count.get() + 1);
                    this.update(cx, |h, cx| {
                        h.open = false;
                        cx.notify();
                    });
                });

            if self.with_input {
                palette = palette.input(self.input.clone());
            } else {
                palette = palette.query(self.query.clone());
            }

            div().size_full().p(px(16.0)).child(trigger).child(palette)
        }
    }

    #[gpui::test]
    fn keyboard_navigation_skips_disabled_and_restores_focus_on_esc(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(false);
        let (view, vcx) = testing::open_window(cx, |_, cx| PaletteHarness::new(false, cx));

        assert_idle(vcx);
        assert!(!crate::render_log::visible("cmd-pal"));

        let trigger_focus = view.read_with(vcx, |v, _| v.trigger_focus.clone());
        vcx.update(|w, _| w.focus(&trigger_focus));
        testing::click_id(vcx, "cp-open-btn");
        assert!(crate::render_log::visible("cmd-pal"));

        settle(vcx);
        assert_idle(vcx);

        // Initially on item 0 ("new-file"). Down skips disabled "locked" -> lands on "branch".
        press(vcx, "down");
        vcx.run_until_parked();
        // End jumps to "terminal", Up moves back to "branch", Home jumps to "new-file".
        press(vcx, "end");
        vcx.run_until_parked();
        press(vcx, "enter");
        vcx.run_until_parked();

        assert_eq!(
            view.read_with(vcx, |v, _| v.selected.borrow().clone()),
            vec!["terminal"]
        );
        assert!(!view.read_with(vcx, |v, _| v.open));
        assert!(testing::is_focused(vcx, &trigger_focus));
        assert_idle(vcx);

        // Re-open, navigate Home/Up (wraps to "terminal"), then Esc -> no execution, focus restored.
        testing::click_id(vcx, "cp-open-btn");
        settle(vcx);
        press(vcx, "down home up escape");
        vcx.run_until_parked();
        assert!(!view.read_with(vcx, |v, _| v.open));
        assert_eq!(
            view.read_with(vcx, |v, _| v.selected.borrow().clone()),
            vec!["terminal"]
        );
        assert!(testing::is_focused(vcx, &trigger_focus));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn embedded_text_field_focuses_filters_and_keeps_nav_keys_working(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(true);
        let (view, vcx) = testing::open_window(cx, |_, cx| PaletteHarness::new(true, cx));

        let trigger_focus = view.read_with(vcx, |v, _| v.trigger_focus.clone());
        let input_focus = view.read_with(vcx, |v, cx| v.input.read(cx).focus_handle(cx));
        vcx.update(|w, _| w.focus(&trigger_focus));

        testing::click_id(vcx, "cp-open-btn");
        assert!(testing::is_focused(vcx, &input_focus));
        assert_idle(vcx);

        // Typing filters via the embedded TextField; Down/Up/Home/End/Enter still drive the list.
        type_text(vcx, "ram");
        vcx.run_until_parked();
        assert_eq!(
            view.read_with(vcx, |v, cx| v.input.read(cx).text().to_string()),
            "ram"
        );
        press(vcx, "home end enter");
        vcx.run_until_parked();

        assert_eq!(
            view.read_with(vcx, |v, _| v.selected.borrow().clone()),
            vec!["branch"]
        );
        assert!(!view.read_with(vcx, |v, _| v.open));
        assert!(testing::is_focused(vcx, &trigger_focus));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_is_instant_and_idle(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(true);
        let (view, vcx) = testing::open_window(cx, |_, cx| PaletteHarness::new(false, cx));
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.open = true;
            cx.notify();
        });
        vcx.run_until_parked();
        assert!(testing::bounds_of(vcx, "cmd-pal").is_some());
        assert_idle(vcx);

        // Backdrop click closes immediately and stays idle.
        testing::click_at(vcx, point(px(4.0), px(4.0)));
        vcx.run_until_parked();
        assert!(!view.read_with(vcx, |v, _| v.open));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn layout_audit_passes_open_with_results_and_empty_state(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(false);
        let (view, vcx) = testing::open_window(cx, |_, cx| {
            let mut h = PaletteHarness::new(true, cx);
            h.open = true;
            h
        });
        settle(vcx);
        assert_idle(vcx);

        for (w, h) in [(800.0, 600.0), (420.0, 500.0)] {
            let frame = measure(vcx, w, h);
            let mut bad = Vec::new();
            let at = |what: &str| format!("{w}x{h} {what}");
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "cmd-pal", &["cmd-pal"], &mut bad);
            assert!(bad.is_empty(), "layout audit failed: {bad:?}");
        }

        // Switch to empty-state query and audit again.
        view.update(vcx, |h, cx| {
            h.input.update(cx, |f, cx| f.set_text("zzzzzz", cx));
            cx.notify();
        });
        render_frame(vcx);
        let frame = measure(vcx, 640.0, 500.0);
        let mut bad = Vec::new();
        let at = |what: &str| format!("empty {what}");
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "cmd-pal", &["cmd-pal"], &mut bad);
        assert!(bad.is_empty(), "empty state layout audit failed: {bad:?}");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn groups_keywords_tab_trap_and_long_list_settle_idle(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(false);
        let hits: Rc<RefCell<Vec<usize>>> = Rc::default();
        let open_flag = Rc::new(Cell::new(true));

        struct GroupHarness {
            open: Rc<Cell<bool>>,
            input: Entity<TextField>,
            hits: Rc<RefCell<Vec<usize>>>,
            outside_focus: FocusHandle,
        }

        impl Render for GroupHarness {
            fn render(
                &mut self,
                _window: &mut Window,
                _cx: &mut Context<Self>,
            ) -> impl IntoElement {
                let t = Theme::dark();
                let open = self.open.get();
                let open_ref = self.open.clone();
                let group_items = (0..18).map(|i| {
                    let hits = self.hits.clone();
                    CommandItem::new(format!("cmd-{i}"), format!("Comando {i}"))
                        .keywords(if i == 15 { "secret-keyword" } else { "" })
                        .on_select(move |_, _| hits.borrow_mut().push(i))
                });
                div()
                    .size_full()
                    .child(
                        div()
                            .id("outside")
                            .track_focus(&self.outside_focus)
                            .child("Outside"),
                    )
                    .child(
                        CommandPalette::new("grp-pal", &t)
                            .open(open)
                            .input(self.input.clone())
                            .groups([CommandGroup::new("Lote", group_items)])
                            .on_dismiss(move |window, _| {
                                open_ref.set(false);
                                window.refresh();
                            }),
                    )
            }
        }

        let (view, vcx) = testing::open_window(cx, |_, cx| {
            let t = Theme::dark();
            GroupHarness {
                open: open_flag.clone(),
                input: cx.new(|cx| TextField::new(t, cx).bare()),
                hits: hits.clone(),
                outside_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            }
        });

        let input_focus = view.read_with(vcx, |v, cx| v.input.read(cx).focus_handle(cx));
        let outside_focus = view.read_with(vcx, |v, _| v.outside_focus.clone());

        settle(vcx);
        assert_idle(vcx);
        assert!(testing::is_focused(vcx, &input_focus));

        // Tab / Shift+Tab stays trapped inside the open palette.
        press(vcx, "tab shift-tab");
        vcx.run_until_parked();
        assert!(!testing::is_focused(vcx, &outside_focus));
        assert!(testing::is_focused(vcx, &input_focus));

        // Typing a keyword matches item 15 even when its label does not match.
        type_text(vcx, "secret-keyword");
        vcx.run_until_parked();
        press(vcx, "enter");
        vcx.run_until_parked();

        assert_eq!(*hits.borrow(), vec![15]);
        assert!(!open_flag.get());
        assert_idle(vcx);
    }

    #[gpui::test]
    fn sliding_pill_animates_on_keyboard_navigation_and_idles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let hits = Rc::new(RefCell::new(Vec::new()));
        let hits_for_view = hits.clone();

        let (_view, vcx) = testing::open_window(cx, move |_, cx| {
            let t = Theme::dark();
            let input = cx.new(|cx| TextField::new(t, cx).bare());
            let items = (0..4)
                .map(|i| {
                    let h = hits_for_view.clone();
                    CommandItem::new(format!("nav-{i}"), format!("Comando {i}"))
                        .icon(Icon::Files)
                        .on_select(move |_, _| h.borrow_mut().push(i))
                })
                .collect::<Vec<_>>();
            struct NavHost {
                input: Entity<TextField>,
                items: Vec<CommandItem>,
            }
            impl Render for NavHost {
                fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                    let t = Theme::dark();
                    CommandPalette::new("pill-pal", &t)
                        .open(true)
                        .input(self.input.clone())
                        .groups([CommandGroup::new("Nav", self.items.clone())])
                }
            }
            NavHost { input, items }
        });

        settle(vcx);
        assert_idle(vcx);

        let probe = crate::motion::testing::FrameProbe::start();
        press(vcx, "down");
        vcx.run_until_parked();
        assert!(
            probe.requested() > 0,
            "sliding indicator should animate to next row"
        );
        settle(vcx);
        assert_idle(vcx);

        press(vcx, "enter");
        vcx.run_until_parked();
        assert_eq!(*hits.borrow(), vec![1]);
    }

    #[gpui::test]
    fn command_palette_offset_container_anchors_to_window_viewport(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();

        struct OffsetHost {
            input: Entity<TextField>,
            items: Vec<CommandItem>,
        }
        impl Render for OffsetHost {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let t = Theme::dark();
                div().size_full().pl(px(240.0)).pt(px(160.0)).child(
                    CommandPalette::new("offset-pal", &t)
                        .open(true)
                        .input(self.input.clone())
                        .groups([CommandGroup::new("Nav", self.items.clone())]),
                )
            }
        }

        let (_view, vcx) = testing::open_window(cx, |_, cx| {
            let t = Theme::dark();
            let input = cx.new(|cx| TextField::new(t, cx).bare());
            let items = vec![CommandItem::new("a", "Alpha").icon(Icon::Files)];
            OffsetHost { input, items }
        });
        vcx.simulate_resize(gpui::size(px(1024.0), px(768.0)));
        render_frame(vcx);

        let vp = vcx.update(|w, _| w.viewport_size());
        let vp_w = f32::from(vp.width);
        let vp_h = f32::from(vp.height);

        let backdrop = testing::bounds_of(vcx, "offset-pal-backdrop").unwrap();
        assert_eq!(f32::from(backdrop.origin.x), 0.0);
        assert_eq!(f32::from(backdrop.origin.y), 0.0);
        assert_eq!(f32::from(backdrop.size.width), vp_w);
        assert_eq!(f32::from(backdrop.size.height), vp_h);

        let panel = testing::bounds_of(vcx, "offset-pal").unwrap();
        let expected_left = ((vp_w - f32::from(panel.size.width)) * 0.5).max(0.0);
        assert!(
            (f32::from(panel.origin.x) - expected_left).abs() <= 0.5,
            "CommandPalette origin.x = {} (expected {expected_left})",
            f32::from(panel.origin.x)
        );
        assert_idle(vcx);
    }
}
