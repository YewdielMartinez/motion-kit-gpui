//! Generic grouped undo/redo stack ([`UndoHistory`]) and browser-style navigation history
//! ([`History`]), plus [`EditIntent`] for coalescing text edits.
//!
//! Design reference: `docs/referencia-gpui-kit.md` (§2.2) / `longbridge/gpui-kit`
//! (`undo_history.rs`, `history.rs`, `undo_manager.rs`). Rewritten cleanly for `mk_ui` using
//! [`crate::motion::now`] so tests can freeze and step the clock deterministically.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Default maximum number of undo transactions kept by [`UndoHistory`].
pub const DEFAULT_MAX_UNDOS: usize = 256;

/// Default time window within which consecutive edits may coalesce into one undo transaction.
pub const DEFAULT_GROUP_INTERVAL: Duration = Duration::from_millis(300);

/// Intent of an editing operation, used by text inputs to decide whether consecutive edits
/// coalesce into a single undo transaction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EditIntent {
    /// Character-by-character text insertion.
    Typing,
    /// Backward single-character deletion (`Backspace`).
    Backspace,
    /// Forward single-character deletion (`Delete`).
    DeleteForward,
    /// Self-contained edit that must never coalesce with neighbors (paste, cut, word delete,
    /// newline, IME composition commit, programmatic replace).
    #[default]
    Atomic,
}

/// A generic undo/redo stack that groups rapid or explicitly bracketed edits into transactions.
///
/// Each transaction holds one or more items `T` in chronological order. Calling [`UndoHistory::undo`]
/// pops the latest transaction and returns its items **newest-to-oldest** so the caller can
/// revert them in order; [`UndoHistory::redo`] pops from the redo stack and returns items
/// **oldest-to-newest** to replay them forward.
///
/// ```
/// use std::time::{Duration, Instant};
/// use mk_ui::undo_history::UndoHistory;
///
/// let t0 = Instant::now();
/// let mut hist = UndoHistory::new();
/// hist.push_at("a", t0);
/// hist.push_at("b", t0 + Duration::from_millis(50));
/// assert_eq!(hist.undo_len(), 1);
/// assert_eq!(hist.undo(), Some(vec!["b", "a"]));
/// assert_eq!(hist.redo(), Some(vec!["a", "b"]));
/// ```
#[derive(Clone, Debug)]
pub struct UndoHistory<T> {
    undos: VecDeque<Vec<T>>,
    redos: Vec<Vec<T>>,
    max_undos: usize,
    group_interval: Duration,
    grouping_depth: usize,
    explicit_has_items: bool,
    last_pushed_at: Option<Instant>,
    ignoring: bool,
}

impl<T> Default for UndoHistory<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> UndoHistory<T> {
    /// Creates an empty [`UndoHistory`] with `max_undos = 256` and `group_interval = 300 ms`.
    pub fn new() -> Self {
        Self {
            undos: VecDeque::new(),
            redos: Vec::new(),
            max_undos: DEFAULT_MAX_UNDOS,
            group_interval: DEFAULT_GROUP_INTERVAL,
            grouping_depth: 0,
            explicit_has_items: false,
            last_pushed_at: None,
            ignoring: false,
        }
    }

    /// Sets the maximum number of undo transactions retained (oldest transactions are evicted).
    pub fn max_undos(mut self, max: usize) -> Self {
        self.max_undos = max;
        while self.undos.len() > self.max_undos {
            self.undos.pop_front();
        }
        self
    }

    /// Sets the maximum elapsed time between two pushes for automatic grouping.
    ///
    /// Passing [`Duration::ZERO`] disables automatic time-based grouping (explicit
    /// [`UndoHistory::start_grouping`] / [`UndoHistory::end_grouping`] still applies).
    pub fn group_interval(mut self, interval: Duration) -> Self {
        self.group_interval = interval;
        self
    }

    /// Records `item` using the motion clock ([`crate::motion::now`]).
    pub fn push(&mut self, item: T) {
        self.push_at(item, crate::motion::now());
    }

    /// Records `item` at an explicit timestamp `at`.
    ///
    /// Does nothing while [`UndoHistory::is_ignoring`] is `true`. Otherwise clears any pending redo
    /// transactions and either appends to the active transaction (inside an explicit group or within
    /// `group_interval`) or starts a new transaction.
    pub fn push_at(&mut self, item: T, at: Instant) {
        if self.ignoring {
            return;
        }
        self.redos.clear();
        if self.max_undos == 0 {
            return;
        }

        if self.grouping_depth > 0 {
            if self.explicit_has_items
                && let Some(last) = self.undos.back_mut()
            {
                last.push(item);
            } else {
                self.undos.push_back(vec![item]);
                self.explicit_has_items = true;
            }
        } else {
            let within_interval = self.last_pushed_at.is_some_and(|prev| {
                !self.group_interval.is_zero()
                    && at.saturating_duration_since(prev) <= self.group_interval
            });
            if within_interval && let Some(last) = self.undos.back_mut() {
                last.push(item);
            } else {
                self.undos.push_back(vec![item]);
            }
            self.last_pushed_at = Some(at);
        }

        while self.undos.len() > self.max_undos {
            self.undos.pop_front();
        }
    }

    /// Begins an explicit undo group: all items pushed until the matching
    /// [`UndoHistory::end_grouping`] land in one transaction regardless of `group_interval`.
    ///
    /// Calls may be nested; the group closes when the outermost call ends.
    pub fn start_grouping(&mut self) {
        if self.grouping_depth == 0 {
            self.explicit_has_items = false;
            self.last_pushed_at = None;
        }
        self.grouping_depth += 1;
    }

    /// Ends the current explicit undo group started by [`UndoHistory::start_grouping`].
    pub fn end_grouping(&mut self) {
        if self.grouping_depth == 0 {
            return;
        }
        self.grouping_depth -= 1;
        if self.grouping_depth == 0 {
            self.explicit_has_items = false;
            self.last_pushed_at = None;
        }
    }

    /// Forces the next push to start a fresh transaction instead of merging with the previous one.
    pub fn break_group(&mut self) {
        self.last_pushed_at = None;
        self.explicit_has_items = false;
    }

    /// Suppresses recording pushes while `ignoring` is `true` (e.g. while applying undo/redo).
    pub fn set_ignoring(&mut self, ignoring: bool) {
        self.ignoring = ignoring;
    }

    /// Returns whether pushes are currently ignored.
    pub fn is_ignoring(&self) -> bool {
        self.ignoring
    }

    /// Returns `true` if at least one transaction can be undone.
    pub fn can_undo(&self) -> bool {
        !self.undos.is_empty()
    }

    /// Returns `true` if at least one transaction can be redone.
    pub fn can_redo(&self) -> bool {
        !self.redos.is_empty()
    }

    /// Removes all undo and redo transactions and resets grouping state.
    pub fn clear(&mut self) {
        self.undos.clear();
        self.redos.clear();
        self.grouping_depth = 0;
        self.explicit_has_items = false;
        self.last_pushed_at = None;
    }

    /// Number of transactions currently on the undo stack.
    pub fn undo_len(&self) -> usize {
        self.undos.len()
    }

    /// Number of transactions currently on the redo stack.
    pub fn redo_len(&self) -> usize {
        self.redos.len()
    }
}

impl<T: Clone> UndoHistory<T> {
    /// Pops the most recent transaction and moves it onto the redo stack, returning its items
    /// ordered **newest-to-oldest** so the caller can undo them sequentially.
    pub fn undo(&mut self) -> Option<Vec<T>> {
        let tx = self.undos.pop_back()?;
        self.last_pushed_at = None;
        self.explicit_has_items = false;
        let mut reversed = tx.clone();
        reversed.reverse();
        self.redos.push(tx);
        Some(reversed)
    }

    /// Pops the most recently undone transaction and moves it back onto the undo stack, returning
    /// its items ordered **oldest-to-newest** so the caller can replay them sequentially.
    pub fn redo(&mut self) -> Option<Vec<T>> {
        let tx = self.redos.pop()?;
        self.last_pushed_at = None;
        self.explicit_has_items = false;
        let out = tx.clone();
        if self.max_undos > 0 {
            self.undos.push_back(tx);
            while self.undos.len() > self.max_undos {
                self.undos.pop_front();
            }
        }
        Some(out)
    }
}

/// Browser-style linear navigation history (`back` / `forward`).
///
/// Pushing a new entry while positioned in the middle of the stack discards all forward entries.
///
/// ```
/// use mk_ui::undo_history::History;
///
/// let mut nav = History::new();
/// nav.push("home");
/// nav.push("settings");
/// assert_eq!(nav.back(), Some(&"home"));
/// assert_eq!(nav.forward(), Some(&"settings"));
/// ```
#[derive(Clone, Debug)]
pub struct History<T> {
    items: Vec<T>,
    index: Option<usize>,
}

impl<T> Default for History<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> History<T> {
    /// Creates an empty navigation history.
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            index: None,
        }
    }

    /// Appends `item` after the current position, discarding any forward entries.
    pub fn push(&mut self, item: T) {
        match self.index {
            Some(i) => self.items.truncate(i + 1),
            None => self.items.clear(),
        }
        self.items.push(item);
        self.index = Some(self.items.len() - 1);
    }

    /// Moves one step backward and returns the new current item, or `None` if at the beginning.
    pub fn back(&mut self) -> Option<&T> {
        let i = self.index?;
        if i == 0 {
            return None;
        }
        let next = i - 1;
        self.index = Some(next);
        self.items.get(next)
    }

    /// Moves one step forward and returns the new current item, or `None` if at the end.
    pub fn forward(&mut self) -> Option<&T> {
        let i = self.index?;
        let next = i + 1;
        if next >= self.items.len() {
            return None;
        }
        self.index = Some(next);
        self.items.get(next)
    }

    /// Returns the item at the current cursor, or `None` when empty.
    pub fn current(&self) -> Option<&T> {
        self.index.and_then(|i| self.items.get(i))
    }

    /// Returns `true` if [`History::back`] can move backward.
    pub fn can_back(&self) -> bool {
        self.index.is_some_and(|i| i > 0)
    }

    /// Returns `true` if [`History::forward`] can move forward.
    pub fn can_forward(&self) -> bool {
        self.index.is_some_and(|i| i + 1 < self.items.len())
    }

    /// Clears all recorded entries.
    pub fn clear(&mut self) {
        self.items.clear();
        self.index = None;
    }

    /// Total number of stored entries (past, current, and forward).
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns `true` when no entries are stored.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn undo_and_redo_preserve_chronological_and_reverse_order() {
        let t0 = Instant::now();
        let mut h = UndoHistory::new();
        h.push_at(1, t0);
        h.push_at(2, t0 + ms(50));
        h.push_at(3, t0 + ms(100));
        h.push_at(4, t0 + ms(500));

        assert_eq!(h.undo_len(), 2);
        assert_eq!(h.redo_len(), 0);
        assert!(h.can_undo());
        assert!(!h.can_redo());

        assert_eq!(h.undo(), Some(vec![4]));
        assert_eq!(h.undo(), Some(vec![3, 2, 1]));
        assert_eq!(h.undo(), None);
        assert!(!h.can_undo());
        assert_eq!(h.redo_len(), 2);

        assert_eq!(h.redo(), Some(vec![1, 2, 3]));
        assert_eq!(h.redo(), Some(vec![4]));
        assert_eq!(h.redo(), None);
        assert_eq!(h.undo_len(), 2);
    }

    #[test]
    fn break_group_and_zero_interval_split_transactions() {
        let t0 = Instant::now();
        let mut h = UndoHistory::new();
        h.push_at("a", t0);
        h.break_group();
        h.push_at("b", t0);
        assert_eq!(h.undo_len(), 2);

        let mut no_time_group = UndoHistory::new().group_interval(Duration::ZERO);
        no_time_group.push_at("x", t0);
        no_time_group.push_at("y", t0);
        assert_eq!(no_time_group.undo_len(), 2);
    }

    #[test]
    fn explicit_grouping_ignores_interval_and_supports_nesting() {
        let t0 = Instant::now();
        let mut h = UndoHistory::new().group_interval(ms(10));
        h.push_at("before", t0);

        h.start_grouping();
        h.push_at("g1", t0 + ms(1));
        h.start_grouping();
        h.push_at("g2", t0 + ms(1000));
        h.end_grouping();
        h.push_at("g3", t0 + ms(2000));
        h.end_grouping();

        h.push_at("after", t0 + ms(2001));

        assert_eq!(h.undo_len(), 3);
        assert_eq!(h.undo(), Some(vec!["after"]));
        assert_eq!(h.undo(), Some(vec!["g3", "g2", "g1"]));
        assert_eq!(h.undo(), Some(vec!["before"]));
    }

    #[test]
    fn max_undos_evicts_oldest_and_ignoring_skips_pushes() {
        let t0 = Instant::now();
        let mut h = UndoHistory::new()
            .max_undos(2)
            .group_interval(Duration::ZERO);
        h.push_at(1, t0);
        h.push_at(2, t0);
        h.push_at(3, t0);
        assert_eq!(h.undo_len(), 2);
        assert_eq!(h.undo(), Some(vec![3]));
        assert_eq!(h.undo(), Some(vec![2]));
        assert_eq!(h.undo(), None);

        h.set_ignoring(true);
        assert!(h.is_ignoring());
        h.push_at(99, t0);
        assert!(!h.can_undo());
        h.set_ignoring(false);
        h.push_at(10, t0);
        assert_eq!(h.undo_len(), 1);
    }

    #[test]
    fn new_push_clears_redo_stack_and_clear_resets_all() {
        let t0 = Instant::now();
        let mut h = UndoHistory::new().group_interval(Duration::ZERO);
        h.push_at("a", t0);
        h.push_at("b", t0);
        assert_eq!(h.undo(), Some(vec!["b"]));
        assert!(h.can_redo());

        h.push_at("c", t0);
        assert!(!h.can_redo());
        assert_eq!(h.redo_len(), 0);

        h.clear();
        assert_eq!(h.undo_len(), 0);
        assert_eq!(h.redo_len(), 0);
    }

    #[test]
    fn push_uses_motion_clock() {
        let _clock = crate::motion::testing::freeze_clock();
        let mut h = UndoHistory::new();
        h.push("a");
        h.push("b");
        assert_eq!(h.undo_len(), 1);
        crate::motion::testing::advance(ms(500));
        h.push("c");
        assert_eq!(h.undo_len(), 2);
    }

    #[test]
    fn navigation_history_back_forward_and_truncate() {
        let mut nav = History::new();
        assert!(nav.is_empty());
        assert_eq!(nav.current(), None);
        assert!(!nav.can_back());
        assert!(!nav.can_forward());

        nav.push("a");
        nav.push("b");
        nav.push("c");
        assert_eq!(nav.len(), 3);
        assert_eq!(nav.current(), Some(&"c"));
        assert!(nav.can_back());
        assert!(!nav.can_forward());

        assert_eq!(nav.back(), Some(&"b"));
        assert_eq!(nav.back(), Some(&"a"));
        assert_eq!(nav.back(), None);
        assert_eq!(nav.current(), Some(&"a"));
        assert!(!nav.can_back());
        assert!(nav.can_forward());

        assert_eq!(nav.forward(), Some(&"b"));
        nav.push("d");
        assert_eq!(nav.current(), Some(&"d"));
        assert!(!nav.can_forward());
        assert_eq!(nav.len(), 3);
        assert_eq!(nav.back(), Some(&"b"));

        nav.clear();
        assert!(nav.is_empty());
        assert_eq!(nav.current(), None);
    }
}
