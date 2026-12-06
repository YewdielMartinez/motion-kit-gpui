//! `CommandPalette`: modal fuzzy command launcher (`Ctrl+K` / `Cmd+K` pattern) with pure Unicode
//! subsequence matching, grouped results, keyboard navigation, `Esc` / scrim dismissal, and focus
//! restoration.
//!
//! # Parity notes vs web (`components/command-search`)
//!
//! - Motion (`engine.ts`): the panel grows out of the control that opened it
//!   ([`CommandPalette::origin`], `morphOpen` 0.7 s, the opener's colour handing over in 0.3 s)
//!   and folds back into it on close (`morphClose` 0.5 s); it stays mounted until the fold lands.
//!   Without an origin it scales from .92. The backdrop tints in 500 ms and fades in 300 ms linear.
//!   The rows grow with the panel (no entrance of their own on open, none while typing); rows that
//!   appear when the items change under the same query rise in (`blurIn`: 20 px, 350 ms
//!   `power2.out`, 25 ms apart, first 12). The pill under the active row glides in 300 ms on
//!   `EASE.swatch`.
//! - Surface (`command-search.css`): 512 px wide, at most 448 px tall, 12 % of the window from the
//!   top, 24 px corners, shadow `0 30 60 -20 / .35`; in dark modes Melonmind's near-black glass
//!   (`rgb(14 15 17 / .92)`, text `#eceef1`, muted `#8b919b`, pill white 8 %, marks `#f5d76e`),
//!   in light mode `surface_2` at 92 %. The field is a 14 px-rounded well; a footer lists the keys.
//!   GPUI has no `backdrop-filter`, so neither the glass nor the backdrop blur.
//! - The active row is the web's pill (`text` 8 %), a highlight that follows the keyboard and the
//!   pointer, not a selection.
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
    AnyElement, App, BorderStyle, Bounds, Corner, Corners, Edges, ElementId, Entity, EntityId,
    FocusHandle, Focusable, FontWeight, Global, HighlightStyle, IntoElement, MouseButton,
    ParentElement, Pixels, RenderOnce, ScrollHandle, SharedString, StyledText, Subscription,
    Window, actions, anchored, canvas, deferred, div, point, prelude::*, px, quad, size,
    transparent_black,
};
use mk_icons::{Icon, icon};
use mk_theme::{Mode, Rgba, Theme, motion::ease};

use crate::focus::{FocusNext, FocusPrev};
use crate::layout_probe::{self, BoxKind};
use crate::motion::{
    self, DISABLED_OPACITY, Enter, IndicatorMotion, Morph, SlideIndicator, Stagger, Tween,
    reduced_motion,
};
use crate::overlay::esc_watch::{EscFn, watch_escape};
use crate::overlay::focus_restore::restore_focus_if_inside;
use crate::overlay::morph_surface::{content_origin, morph_radii};
use crate::overlay::shadow;
use crate::popover::Placement;
use crate::scroll_area::ScrollArea;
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

/// Default maximum height of the whole panel (`max-height: min(28rem, 100dvh - 4rem)`).
const DEFAULT_MAX_HEIGHT: f32 = 448.0;
/// Panel width before viewport clamping (`width: min(32rem, 100vw - 2rem)`).
const PANEL_MAX_WIDTH: f32 = 512.0;
const VIEWPORT_MARGIN: f32 = 32.0;
/// Room kept below the panel (`100dvh - 4rem`).
const VIEWPORT_V_MARGIN: f32 = 64.0;
/// Height of a single-line command row (`min-height: 2.5rem`).
const ROW_HEIGHT: f32 = 40.0;
/// Height of a two-line command row (with description).
const ROW_HEIGHT_WITH_DESC: f32 = 52.0;
/// Height of a group title (`padding: .75rem .65rem .35rem`, 12 px text).
const GROUP_HEADER_HEIGHT: f32 = 34.0;
/// Bottom padding of the results (`padding: 0 .6rem .6rem`).
const LIST_PAD_Y: f32 = 9.6;
/// Field: `margin: .6rem`, input `min-height: 2.75rem`.
const FIELD_MARGIN: f32 = 9.6;
const FIELD_HEIGHT: f32 = 44.0;
/// Footer row (`padding: .6rem .9rem`, 24 px keys) plus its 1 px rule.
const FOOTER_HEIGHT: f32 = 44.2;
/// Panel corner radius (`border-radius: 24px`).
const PANEL_RADIUS: f32 = 24.0;
/// Rows that rise in when they appear (`rows.slice(0, 12)`).
const STAGGER_CAP: usize = 12;
/// `blurIn(rows, { stagger: 0.025, duration: 0.35 })`.
const ROWS_IN: Stagger = Stagger::new(
    Duration::from_millis(350),
    Duration::from_millis(25),
    Duration::ZERO,
);
/// Backdrop: `fadeBackdrop` in (`TIMING.dialog.backdrop` on the signature curve), 300 ms linear
/// out.
const BACKDROP_IN: Duration = Duration::from_millis(500);
const BACKDROP_OUT: Duration = Duration::from_millis(300);
/// The pill under the active row (`duration: 0.3, ease: EASE.swatch`).
const PILL_DURATION: Duration = Duration::from_millis(300);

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
    /// Byte offsets of the label characters to mark (used by [`CommandPalette::filtered_externally`],
    /// where the palette does not match by itself).
    pub match_positions: Vec<usize>,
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
            match_positions: Vec::new(),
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

    /// Byte offset of each label character to mark, for lists the caller filtered itself
    /// ([`CommandPalette::filtered_externally`]); ignored while the palette filters by itself.
    /// Offsets that are not on a character boundary are skipped.
    pub fn match_positions(mut self, positions: impl IntoIterator<Item = usize>) -> Self {
        self.match_positions = positions.into_iter().collect();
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

fn build_display_entries(items: Vec<CommandItem>, query: &str, filter: bool) -> Vec<DisplayEntry> {
    let trimmed = query.trim();
    let mut scored: Vec<ScoredItem> = if !filter {
        // Already filtered and ordered by the caller: keep every row and its order, and mark
        // the positions the caller gave.
        items
            .into_iter()
            .enumerate()
            .map(|(order, item)| ScoredItem {
                positions: item.match_positions.clone(),
                item,
                score: 0,
                order,
            })
            .collect()
    } else if trimmed.is_empty() {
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
    /// Grows out of the opener and folds back into it (`morphOpen` / `morphClose`).
    morph: Morph,
    backdrop: Tween<f32>,
    /// Ids of the rows shown last frame (rows new under the same query rise in).
    shown_ids: Vec<SharedString>,
    /// Rows rising in: id -> order among the new rows, and when they started.
    rising: HashMap<SharedString, usize>,
    rising_at: Option<Instant>,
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
                duration: PILL_DURATION,
                ease: ease::SWATCH,
            }),
            morph: Morph::new()
                .with_durations(motion::DIALOG_OPEN_DURATION, motion::DIALOG_CLOSE_DURATION),
            backdrop: Tween::new(0.0),
            shown_ids: Vec::new(),
            rising: HashMap::new(),
            rising_at: None,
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
    origin: Option<Bounds<Pixels>>,
    origin_color: Option<Rgba>,
    origin_radius: Option<f32>,
    on_dismiss: Option<CommandDismissFn>,
    external_filter: bool,
    anchor: Option<Bounds<Pixels>>,
    placement: Placement,
    width: Option<Pixels>,
    scrim: Option<bool>,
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
            origin: None,
            origin_color: None,
            origin_radius: None,
            on_dismiss: None,
            external_filter: false,
            anchor: None,
            placement: Placement::BottomStart,
            width: None,
            scrim: None,
        }
    }

    /// The control the panel grows out of and folds back into, in window coordinates (web
    /// `open(origin)`); `None` scales it in from .92.
    pub fn origin(mut self, origin: Option<Bounds<Pixels>>) -> Self {
        self.origin = origin;
        self
    }

    /// The opener's fill, handed over to the panel's while it grows.
    pub fn origin_color(mut self, color: Option<Rgba>) -> Self {
        self.origin_color = color;
        self
    }

    /// The opener's corner radius (default: a pill of its height).
    pub fn origin_radius(mut self, radius: Option<f32>) -> Self {
        self.origin_radius = radius;
        self
    }

    /// Anchors the palette to a control (a popover instead of the centred modal): the panel opens
    /// below it, left edges aligned (see [`placement`](Self::placement)), flips above when there is
    /// no room, stays inside the window and caps its height to the room it has. `bounds` is the
    /// control's rectangle in window coordinates; the panel also grows out of it unless
    /// [`origin`](Self::origin) says otherwise. The backdrop is then invisible (a click outside
    /// still dismisses it; see [`scrim`](Self::scrim)).
    ///
    /// ```ignore
    /// CommandPalette::new("panels", &theme)
    ///     .open(self.picker_open)
    ///     .anchor_to(self.picker_button_bounds)   // measured with `canvas` / `MeasuredWidth`
    ///     .placement(Placement::BottomEnd)
    ///     .width(px(360.0))
    /// ```
    pub fn anchor_to(mut self, bounds: Bounds<Pixels>) -> Self {
        self.anchor = Some(bounds);
        self
    }

    /// Which side of the anchor and which edge to align (default [`Placement::BottomStart`]);
    /// only with [`anchor_to`](Self::anchor_to).
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// Panel width (default `512 px`, capped to the window).
    pub fn width(mut self, width: Pixels) -> Self {
        self.width = Some(width.max(px(160.0)));
        self
    }

    /// Whether the backdrop is tinted: `true` by default for the centred modal, `false` when
    /// [`anchor_to`](Self::anchor_to) is set. Either way a click on it dismisses the palette.
    pub fn scrim(mut self, tinted: bool) -> Self {
        self.scrim = Some(tinted);
        self
    }

    /// The caller filters and orders the rows (a search of its own, a remote index): the palette
    /// shows every item it is given, in that order, without matching again. Rows still group by
    /// [`CommandItem::group`] (first-seen order) and may mark their match with
    /// [`CommandItem::match_positions`]. Rows that change under the same query keep the active
    /// one by id.
    pub fn filtered_externally(mut self, external: bool) -> Self {
        self.external_filter = external;
        self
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

    /// Overrides the instant from which rows that appear rise in (`None` disables it).
    pub fn opened_at(mut self, opened_at: Option<Instant>) -> Self {
        self.opened_at_override = Some(opened_at);
        self
    }

    /// Maximum height of the whole panel in pixels (default `448 px`, web `28rem`).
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

/// Colours of the palette: Melonmind's near-black glass in the dark modes, `surface_2` at 92 %
/// in light mode (`command-search.css`).
#[derive(Clone, Copy)]
struct PaletteLook {
    bg: Rgba,
    text: Rgba,
    muted: Rgba,
    line: Rgba,
    pill: Rgba,
    mark: Rgba,
    mark_bg: Rgba,
}

fn hex(v: u32, a: f32) -> Rgba {
    Rgba { a, ..gpui::rgb(v) }
}

impl PaletteLook {
    fn of(theme: &Theme) -> Self {
        let c = theme.colors;
        match theme.mode {
            Mode::Light => Self {
                bg: Rgba {
                    a: c.surface_2.a * 0.92,
                    ..c.surface_2
                },
                text: c.text,
                muted: c.muted,
                line: c.outline_soft,
                pill: Rgba { a: 0.07, ..c.text },
                mark: hex(0x8a_5a_00, 1.0),
                mark_bg: hex(0xf5_d7_6e, 0.16),
            },
            Mode::Dark | Mode::Oled => Self {
                bg: hex(0x0e_0f_11, 0.92),
                text: hex(0xec_ee_f1, 1.0),
                muted: hex(0x8b_91_9b, 1.0),
                line: hex(0xff_ff_ff, 0.07),
                pill: hex(0xff_ff_ff, 0.08),
                mark: hex(0xf5_d7_6e, 1.0),
                mark_bg: hex(0xf5_d7_6e, 0.16),
            },
        }
    }
}

impl RenderOnce for CommandPalette {
    #[expect(
        clippy::too_many_lines,
        reason = "one modal: state sync, field, rows, footer, morph"
    )]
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

        let entries: Rc<[DisplayEntry]> =
            build_display_entries(self.items, &query, !self.external_filter).into();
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

        let at = motion::now();
        let ids: Vec<SharedString> = entries
            .iter()
            .filter_map(|e| match e {
                DisplayEntry::Item { item, .. } => Some(item.id.clone()),
                DisplayEntry::Header(_) => None,
            })
            .collect();
        let currently_focused = window.focused(cx);
        let (
            highlighted,
            keyboard_nav,
            pending_confirm,
            panel_focus,
            prev_focus_cell,
            scroll,
            pill,
            morph,
            backdrop,
            rising,
            rising_at,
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
                s.opened_at = Some(at);
                s.last_query = query.to_string();
                s.highlighted = first_selectable(&entries);
                s.keyboard_nav = false;
                s.pending_confirm.set(None);
                s.pill.select(None);
                s.scroll.set_offset(point(px(0.0), px(0.0)));
                s.morph.open_at(at);
                s.backdrop.to_at(1.0, BACKDROP_IN, ease::SIGNATURE, at);
                s.rising.clear();
                s.rising_at = None;
                s.shown_ids.clone_from(&ids);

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
                s.keyboard_nav = false;
                s.pending_confirm.set(None);
                s.morph.close_at(at);
                s.backdrop
                    .to_at(0.0, BACKDROP_OUT, motion::Ease::Linear(LINEAR), at);
                restore_focus_if_inside(
                    &[Some(&s.focus), input_focus.as_ref()],
                    &s.prev_focus,
                    window,
                    cx,
                );
            } else if self.open {
                if query.as_ref() != s.last_query {
                    // A new query starts again at the top, without an entrance.
                    s.last_query = query.to_string();
                    s.highlighted = first_selectable(&entries);
                    s.pending_confirm.set(None);
                    s.pill.select(None);
                    s.scroll.set_offset(point(px(0.0), px(0.0)));
                    s.rising.clear();
                    s.rising_at = None;
                } else {
                    // Same query, other items (`setItems`): the active row stays by id and only
                    // the rows that are new rise in.
                    let fresh: Vec<&SharedString> =
                        ids.iter().filter(|id| !s.shown_ids.contains(id)).collect();
                    if !fresh.is_empty() && !s.shown_ids.is_empty() {
                        s.rising = fresh
                            .into_iter()
                            .take(STAGGER_CAP)
                            .enumerate()
                            .map(|(order, id)| (id.clone(), order))
                            .collect();
                        s.rising_at = Some(at);
                    }
                    if !s
                        .highlighted
                        .is_some_and(|ix| entries.get(ix).is_some_and(DisplayEntry::is_selectable))
                    {
                        s.highlighted = first_selectable(&entries);
                    }
                }
                s.shown_ids.clone_from(&ids);
            }
            if s.rising_at
                .is_some_and(|t| ROWS_IN.is_done(at.saturating_duration_since(t), s.rising.len()))
            {
                s.rising.clear();
                s.rising_at = None;
            }

            (
                s.highlighted,
                s.keyboard_nav,
                s.pending_confirm.clone(),
                s.focus.clone(),
                s.prev_focus.clone(),
                s.scroll.clone(),
                s.pill.clone(),
                s.morph,
                s.backdrop,
                s.rising.clone(),
                s.rising_at,
            )
        });

        let open = self.open;
        let visible = open || morph.is_visible_at(at) || backdrop.is_running_at(at);
        #[cfg(test)]
        crate::render_log::note(&base_id.to_string(), visible);
        if !visible {
            return div().into_any_element();
        }
        // `opened_at(None)` turns the rising rows off.
        let rising_at = match self.opened_at_override {
            Some(None) => None,
            _ => rising_at,
        };

        // Window-level Esc interceptor while open.
        if open {
            let dismiss = self.on_dismiss.clone();
            let pf = panel_focus.clone();
            let inf = input_focus.clone();
            let prev = prev_focus_cell.clone();
            let on_escape: EscFn = Rc::new(move |window, cx| {
                restore_focus_if_inside(&[Some(&pf), inf.as_ref()], &prev, window, cx);
                if let Some(f) = &dismiss {
                    f(window, cx);
                }
            });
            watch_escape(
                ElementId::NamedChild(Box::new(base_id.clone()), "esc".into()),
                Some(on_escape),
                window,
                cx,
            );
        }

        let theme = self.theme;
        let look = PaletteLook::of(&theme);
        let ty = theme.typography;
        let vp = window.viewport_size();
        let vp_w = f32::from(vp.width);
        let vp_h = f32::from(vp.height);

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
                    restore_focus_if_inside(&[Some(&pf), inf.as_ref()], &prev, window, cx);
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
                restore_focus_if_inside(&[Some(&pf), inf.as_ref()], &prev, window, cx);
                if let Some(d) = &on_dismiss {
                    d(window, cx);
                }
            })
        };

        // Geometry: centred, 12 % of the window from the top (`margin: 12vh auto auto`), or next
        // to the control it is anchored to.
        let panel_w = f32::from(self.width.unwrap_or(px(PANEL_MAX_WIDTH)))
            .min((vp_w - VIEWPORT_MARGIN).max(0.0));
        let anchor_room = self.anchor.map(|a| {
            anchored_room(
                a,
                self.placement,
                vp_w,
                vp_h,
                panel_w,
                f32::from(self.max_height),
            )
        });
        let top_y = (vp_h * 0.12).round();
        let max_panel_h = match anchor_room {
            Some(room) => room.max_height,
            None => f32::from(self.max_height)
                .min((vp_h - VIEWPORT_V_MARGIN).max(0.0))
                .min((vp_h - top_y - 8.0).max(0.0)),
        };
        let field_h = FIELD_HEIGHT + FIELD_MARGIN * 2.0;
        let max_list_h = (max_panel_h - field_h - FOOTER_HEIGHT).max(72.0);

        let input_slot: AnyElement = match self.input {
            Some(tf) => div()
                .flex_1()
                .min_w_0()
                .text_size(px(16.0))
                .child(tf)
                .into_any_element(),
            None => {
                let (text, color) = if query.is_empty() {
                    (self.placeholder, look.muted)
                } else {
                    (query, look.text)
                };
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .font_family(ty.ui_family)
                    .text_size(px(16.0))
                    .line_height(px(22.0))
                    .text_color(color)
                    .child(text)
                    .into_any_element()
            }
        };

        // The field: a 14 px-rounded well with a hairline ring.
        let field = div()
            .flex_none()
            .m(px(FIELD_MARGIN))
            .h(px(FIELD_HEIGHT))
            .px(px(13.6))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(9.6))
            .rounded(px(14.0))
            .bg(Rgba {
                a: 0.05,
                ..look.text
            })
            .border_1()
            .border_color(look.line)
            .child(
                div()
                    .size(px(18.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(Icon::Search, 16.0, look.muted)),
            )
            .child(input_slot);

        let any_icon = entries
            .iter()
            .any(|e| matches!(e, DisplayEntry::Item { item, .. } if item.icon.is_some()));
        let hl_style = HighlightStyle {
            color: Some(look.mark.into()),
            background_color: Some(look.mark_bg.into()),
            ..Default::default()
        };
        let ring_color = theme.focus_ring();
        let has_input = input_focus.is_some();
        let rows_running = rising_at
            .is_some_and(|t| !ROWS_IN.is_done(at.saturating_duration_since(t), rising.len()));

        let (body, list_h): (AnyElement, f32) = if entries.is_empty() {
            let empty_box = div()
                .w_full()
                .px(px(16.0))
                .py(px(32.0))
                .flex()
                .justify_center()
                .text_color(look.muted)
                .text_size(px(ty.ui_size_md))
                .whitespace_nowrap()
                .child(self.empty_label);
            (
                layout_probe::mark(
                    empty_box,
                    BoxKind::Widget,
                    format!("{base_id}-empty"),
                    false,
                )
                .into_any_element(),
                86.0,
            )
        } else {
            let content_h: f32 = entries.iter().map(DisplayEntry::height).sum::<f32>() + LIST_PAD_Y;
            let list_h = content_h.min(max_list_h);
            let cmd_count = ids.len();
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
                        children.push(
                            div()
                                .w_full()
                                .h(px(GROUP_HEADER_HEIGHT))
                                .flex_none()
                                .px(px(10.4))
                                .pt(px(12.0))
                                .pb(px(5.6))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(look.muted)
                                .child(title.clone())
                                .into_any_element(),
                        );
                    }
                    DisplayEntry::Item {
                        item,
                        positions,
                        cmd_row_ix,
                    } => {
                        let enabled = !item.disabled;
                        let is_selected = enabled && highlighted == Some(ix);
                        let show_ring = is_selected && keyboard_nav && !has_input;
                        let fg = look.text;
                        let icon_fg = if is_selected { look.text } else { look.muted };
                        let press_bg = Rgba {
                            a: 0.12,
                            ..look.text
                        };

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
                                        .text_size(px(12.0))
                                        .line_height(px(16.0))
                                        .text_color(look.muted)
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
                            .px(px(10.4))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(9.6))
                            .rounded(px(12.0))
                            .font_family(ty.ui_family)
                            .text_size(px(15.0))
                            .text_color(fg)
                            .when(!enabled, |d| d.opacity(DISABLED_OPACITY))
                            .child(pill.item(*cmd_row_ix))
                            .when(enabled && open, |d| {
                                let state_hover = state.clone();
                                let exec = execute_index.clone();
                                d.cursor_pointer()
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
                                // The active row's glyph steps 2 px right (`translate: 2px 0`).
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
                                        .text_size(px(12.0))
                                        .line_height(px(16.0))
                                        .text_color(look.muted)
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
                                            Corners::all(px(12.0)),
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

                        let rise = rising.get(&item.id).copied();
                        let animated_row: AnyElement = match (rise, rising_at) {
                            (Some(order), Some(t)) => {
                                motion::enter_with(row, Enter::Rise, None, order, ROWS_IN, Some(t))
                                    .w_full()
                                    .flex_none()
                                    .into_any_element()
                            }
                            _ => row.into_any_element(),
                        };
                        children.push(animated_row);
                    }
                }
            }

            let scroll_id = ElementId::NamedChild(Box::new(base_id.clone()), "scroll".into());
            (
                ScrollArea::new(scroll_id, &theme)
                    .track_scroll(scroll)
                    .fade_edges(true)
                    .fade_color(look.bg)
                    .w_full()
                    .h(px(list_h))
                    .px(px(9.6))
                    .pb(px(LIST_PAD_Y))
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .flex()
                            .flex_col()
                            .child(pill.layer(look.pill, px(12.0)))
                            .children(children),
                    )
                    .into_any_element(),
                list_h,
            )
        };

        // Footer with the keys (`↑ ↓ Navegar ↵ Seleccionar`).
        let kbd = |glyph: &'static str| {
            div()
                .flex_none()
                .min_w(px(24.0))
                .h(px(24.0))
                .px(px(4.8))
                .rounded(px(6.0))
                .bg(Rgba {
                    a: 0.07,
                    ..look.text
                })
                .flex()
                .items_center()
                .justify_center()
                .text_color(look.text)
                .text_size(px(12.0))
                .child(glyph)
        };
        let footer = div()
            .flex_none()
            .h(px(FOOTER_HEIGHT))
            .px(px(14.4))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.4))
            .border_t_1()
            .border_color(look.line)
            .text_size(px(12.0))
            .text_color(look.muted)
            .whitespace_nowrap()
            .child(kbd("↑"))
            .child(kbd("↓"))
            .child(div().mr(px(9.6)).child("Navegar"))
            .child(kbd("↵"))
            .child(div().child("Seleccionar"));

        let panel_h = field_h + list_h + FOOTER_HEIGHT;
        let (left_x, top_y) = match anchor_room {
            Some(room) => room.origin(panel_w, panel_h),
            None => (((vp_w - panel_w) * 0.5).max(0.0).round(), top_y),
        };
        let final_bounds =
            Bounds::new(point(px(left_x), px(top_y)), size(px(panel_w), px(panel_h)));
        // Anchored, the panel grows out of its control by default.
        let morph_origin = self.origin.or(self.anchor);
        let frame = morph.surface_tick(window, morph_origin, final_bounds);
        let (rect, progress, face_opacity, surface_opacity, content_opacity) = match frame {
            Some(f) => (
                f.rect,
                f.progress,
                f.face_opacity,
                f.surface_opacity,
                f.content_opacity,
            ),
            None => (final_bounds, 1.0, 0.0, 1.0, 1.0),
        };
        let rect = Bounds::new(
            point(rect.origin.x.round(), rect.origin.y.round()),
            size(rect.size.width.round(), rect.size.height.round()),
        );
        let radii = morph_radii(
            morph_origin,
            self.origin_radius,
            PANEL_RADIUS,
            progress,
            rect.size,
        );
        let inner_origin = content_origin(morph_origin, final_bounds, rect, progress);
        let surface_bg = Rgba {
            a: look.bg.a * surface_opacity,
            ..look.bg
        };

        let trap_target_next = input_focus.clone().unwrap_or_else(|| panel_focus.clone());
        let trap_target_prev = trap_target_next.clone();
        let trap_tf_next = trap_target_next.clone();
        let trap_tf_prev = trap_target_next.clone();
        let panel_sel = base_id.to_string();

        // The content, at its final size, placed inside the travelling shape.
        let content = div()
            .id(base_id.clone())
            .debug_selector(move || panel_sel)
            .absolute()
            .left(inner_origin.x - rect.origin.x)
            .top(inner_origin.y - rect.origin.y)
            .w(px(panel_w))
            .h(px(panel_h))
            .opacity(content_opacity)
            .flex()
            .flex_col()
            .font_family(ty.ui_family)
            .text_color(look.text)
            .key_context(CONTEXT)
            .track_focus(&panel_focus)
            .when(open, |d| {
                d.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            })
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
            .child(field)
            .child(body)
            .child(footer);

        let mut shape = div()
            .absolute()
            .left(rect.origin.x)
            .top(rect.origin.y)
            .w(rect.size.width)
            .h(rect.size.height)
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_br(radii.bottom_right)
            .rounded_bl(radii.bottom_left)
            .bg(surface_bg)
            .shadow(shadow::COMMAND.layers((progress * surface_opacity).clamp(0.0, 1.0)))
            .overflow_hidden()
            .occlude()
            .child(content)
            .when_some(
                self.origin_color.filter(|_| face_opacity > 0.001),
                |d, fc| {
                    d.child(div().absolute().inset_0().bg(Rgba {
                        a: fc.a * face_opacity * surface_opacity,
                        ..fc
                    }))
                },
            );
        if rows_running {
            shape = shape.child(
                canvas(
                    |_, _, _| (),
                    |_, (), window, _| motion::request_frame(window),
                )
                .absolute()
                .size_0(),
            );
        }
        let marked_panel = layout_probe::mark(shape, BoxKind::Region, base_id.to_string(), false);

        // `::backdrop`: the scrim at 28 %.
        let tinted = self.scrim.unwrap_or(self.anchor.is_none());
        let scrim_alpha = if tinted { 0.28 } else { 0.0 } * backdrop.tick(window).clamp(0.0, 1.0);
        let backdrop_id = ElementId::NamedChild(Box::new(base_id), "backdrop".into());
        let backdrop_sel = backdrop_id.to_string();
        let backdrop_el = div()
            .id(backdrop_id)
            .debug_selector(move || backdrop_sel)
            .absolute()
            .inset_0()
            .bg(Rgba {
                a: scrim_alpha,
                ..theme.colors.scrim
            })
            .when(open, |d| {
                d.occlude()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        dismiss_now(window, cx);
                        cx.stop_propagation();
                    })
            });

        let overlay = div()
            .absolute()
            .top_0()
            .left_0()
            .w(vp.width)
            .h(vp.height)
            .child(backdrop_el)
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

/// Gap between an anchored palette and its control, px.
const ANCHOR_GAP: f32 = 6.0;
/// Clearance kept to the window edges, px.
const ANCHOR_MARGIN: f32 = 8.0;
/// The shortest anchored panel worth opening on a side (field + 2 rows + footer).
const ANCHOR_MIN_HEIGHT: f32 = 220.0;

/// Where an anchored palette sits: which side of its control, the room there, and the alignment.
#[derive(Clone, Copy, Debug, PartialEq)]
struct AnchorRoom {
    anchor: Bounds<Pixels>,
    below: bool,
    align_end: bool,
    vp_w: f32,
    vp_h: f32,
    /// Tallest the panel can be on the chosen side.
    max_height: f32,
}

impl AnchorRoom {
    /// Top-left of a `w` x `h` panel: next to the anchor, edges aligned, inside the window.
    fn origin(self, w: f32, h: f32) -> (f32, f32) {
        let a = self.anchor;
        let x = if self.align_end {
            f32::from(a.right()) - w
        } else {
            f32::from(a.left())
        };
        let x = x.clamp(
            ANCHOR_MARGIN,
            (self.vp_w - w - ANCHOR_MARGIN).max(ANCHOR_MARGIN),
        );
        let y = if self.below {
            f32::from(a.bottom()) + ANCHOR_GAP
        } else {
            f32::from(a.top()) - ANCHOR_GAP - h
        };
        let y = y.clamp(
            ANCHOR_MARGIN,
            (self.vp_h - h - ANCHOR_MARGIN).max(ANCHOR_MARGIN),
        );
        (x.round(), y.round())
    }
}

/// Picks the side of `anchor` the palette opens on: the preferred one if its room fits a useful
/// panel (`wanted` px or at least 220), else the roomier one, and the height that side allows.
fn anchored_room(
    anchor: Bounds<Pixels>,
    placement: Placement,
    vp_w: f32,
    vp_h: f32,
    _panel_w: f32,
    wanted: f32,
) -> AnchorRoom {
    let below_room = (vp_h - f32::from(anchor.bottom()) - ANCHOR_GAP - ANCHOR_MARGIN).max(0.0);
    let above_room = (f32::from(anchor.top()) - ANCHOR_GAP - ANCHOR_MARGIN).max(0.0);
    let prefers_below = matches!(placement, Placement::BottomStart | Placement::BottomEnd);
    let (pref, other) = if prefers_below {
        (below_room, above_room)
    } else {
        (above_room, below_room)
    };
    let need = wanted.min(ANCHOR_MIN_HEIGHT);
    let use_pref = pref >= need || pref >= other;
    let below = prefers_below == use_pref;
    let room = if use_pref { pref } else { other };
    AnchorRoom {
        anchor,
        below,
        align_end: matches!(placement, Placement::BottomEnd | Placement::TopEnd),
        vp_w,
        vp_h,
        max_height: wanted.min(room),
    }
}

/// Linear progress (the backdrop's 300 ms fade out).
const LINEAR: motion::LinearEase = motion::LinearEase::new(&[(0.0, 0.0), (1.0, 1.0)]);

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
        // The panel folds back into its trigger before it unmounts (web `morphClose`).
        assert!(crate::render_log::visible("cmd-pal"), "still folding");
        settle(vcx);
        assert!(!crate::render_log::visible("cmd-pal"), "gone once folded");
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
        settle(vcx);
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
        settle(vcx);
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

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    #[test]
    fn anchored_room_prefers_its_side_flips_when_cramped_and_stays_inside() {
        // Plenty of room below a button at the top left.
        let r = anchored_room(
            rect(20.0, 20.0, 80.0, 28.0),
            Placement::BottomStart,
            1000.0,
            800.0,
            400.0,
            448.0,
        );
        assert!(r.below && !r.align_end);
        assert_eq!(r.max_height, 448.0);
        let (x, y) = r.origin(400.0, 300.0);
        assert_eq!(
            (x, y),
            (20.0, 54.0),
            "left edges aligned, 6 px under the button"
        );

        // A button near the bottom: flips above and caps the height to the room there.
        let r = anchored_room(
            rect(20.0, 760.0, 80.0, 28.0),
            Placement::BottomStart,
            1000.0,
            800.0,
            400.0,
            448.0,
        );
        assert!(!r.below);
        assert!((r.max_height - 448.0).abs() < 0.01);
        let (_, y) = r.origin(400.0, 300.0);
        assert_eq!(y, 454.0, "panel bottom sits 6 px over the button");

        // Little room on both sides: the roomier one wins and the height shrinks to it.
        let r = anchored_room(
            rect(20.0, 150.0, 80.0, 28.0),
            Placement::BottomStart,
            1000.0,
            330.0,
            400.0,
            448.0,
        );
        assert!(r.below, "152 below vs 136 above");
        assert!((r.max_height - 138.0).abs() < 0.01, "{}", r.max_height);

        // End alignment and clamping to the window's right edge.
        let r = anchored_room(
            rect(950.0, 20.0, 40.0, 28.0),
            Placement::BottomEnd,
            1000.0,
            800.0,
            400.0,
            448.0,
        );
        assert!(r.align_end);
        let (x, _) = r.origin(400.0, 300.0);
        assert_eq!(x, 590.0, "right edges aligned");
        let r = anchored_room(
            rect(950.0, 20.0, 40.0, 28.0),
            Placement::BottomStart,
            1000.0,
            800.0,
            400.0,
            448.0,
        );
        let (x, _) = r.origin(400.0, 300.0);
        assert_eq!(x, 592.0, "clamped 8 px from the window edge");

        // A preferred top placement opens above when it can.
        let r = anchored_room(
            rect(20.0, 600.0, 80.0, 28.0),
            Placement::TopStart,
            1000.0,
            800.0,
            400.0,
            448.0,
        );
        assert!(!r.below);
    }

    #[test]
    fn external_filter_keeps_every_row_in_order_and_marks_given_positions() {
        let items = vec![
            CommandItem::new("b", "Zeta").match_positions([0]),
            CommandItem::new("a", "Alfa"),
            CommandItem::new("c", "Zebra").group("G"),
        ];
        // A query that matches nothing by itself: the palette must not drop rows.
        let own = build_display_entries(items.clone(), "qqq", true);
        assert!(own.is_empty(), "own filtering drops what does not match");
        let ext = build_display_entries(items, "qqq", false);
        let ids: Vec<String> = ext
            .iter()
            .map(|e| match e {
                DisplayEntry::Item { item, .. } => item.id.to_string(),
                DisplayEntry::Header(t) => format!("#{t}"),
            })
            .collect();
        assert_eq!(
            ids,
            ["b", "a", "#G", "c"],
            "caller's order, ungrouped first"
        );
        match &ext[0] {
            DisplayEntry::Item { positions, .. } => assert_eq!(positions, &vec![0]),
            DisplayEntry::Header(_) => unreachable!(),
        }
    }

    struct ModeHarness {
        anchored: bool,
        external: bool,
        selected: Rc<RefCell<Vec<&'static str>>>,
    }

    impl Render for ModeHarness {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let sel = self.selected.clone();
            let mut palette = CommandPalette::new("cmd-mode", &t)
                .open(true)
                .query("zzz")
                .width(px(360.0))
                .items([
                    CommandItem::new("one", "Uno").on_select({
                        let s = sel.clone();
                        move |_, _| s.borrow_mut().push("one")
                    }),
                    CommandItem::new("two", "Dos")
                        .on_select(move |_, _| sel.borrow_mut().push("two")),
                ])
                .filtered_externally(self.external);
            if self.anchored {
                palette = palette
                    .anchor_to(Bounds::new(
                        point(px(500.0), px(20.0)),
                        size(px(40.0), px(28.0)),
                    ))
                    .placement(Placement::BottomEnd);
            }
            div().size_full().child(palette)
        }
    }

    #[gpui::test]
    fn an_anchored_palette_opens_next_to_its_control_without_a_visible_scrim(
        cx: &mut TestAppContext,
    ) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(true);
        let (_view, vcx) = testing::open_window(cx, |_, _| ModeHarness {
            anchored: true,
            external: true,
            selected: Rc::default(),
        });
        let _ = measure(vcx, 800.0, 600.0);
        let b = testing::bounds_of(vcx, "cmd-mode").expect("panel");
        assert_eq!(f32::from(b.size.width), 360.0);
        assert!(
            (f32::from(b.right()) - 540.0).abs() < 1.0,
            "right edge under the button's right edge: {b:?}"
        );
        assert!(
            (f32::from(b.top()) - 54.0).abs() < 1.0,
            "6 px under the button: {b:?}"
        );
        // Centred modal for comparison: 12 % from the top.
        let (_v2, vcx2) = testing::open_window(cx, |_, _| ModeHarness {
            anchored: false,
            external: true,
            selected: Rc::default(),
        });
        let _ = measure(vcx2, 800.0, 600.0);
        let c = testing::bounds_of(vcx2, "cmd-mode").expect("panel");
        assert!((f32::from(c.top()) - 72.0).abs() < 1.0, "{c:?}");
    }

    #[gpui::test]
    fn a_palette_filtered_externally_shows_and_runs_rows_that_match_nothing(
        cx: &mut TestAppContext,
    ) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(true);
        let selected: Rc<RefCell<Vec<&'static str>>> = Rc::default();
        let sel = selected.clone();
        let (_view, vcx) = testing::open_window(cx, move |_, _| ModeHarness {
            anchored: false,
            external: true,
            selected: sel.clone(),
        });
        vcx.run_until_parked();
        // The query "zzz" matches neither label, yet both rows are there.
        assert!(testing::bounds_of(vcx, "cmd-mode-one").is_some());
        assert!(testing::bounds_of(vcx, "cmd-mode-two").is_some());
        testing::click_id(vcx, "cmd-mode-two");
        assert_eq!(selected.borrow().as_slice(), ["two"]);
    }
}
