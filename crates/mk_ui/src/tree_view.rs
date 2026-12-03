//! `TreeView`: virtualized hierarchical tree with expandable branches, 3-state checkboxes,
//! case-insensitive search filtering, and full keyboard navigation.
//!
//! Renders visible rows through [`VirtualList`](crate::VirtualList) (default `28 px` row height),
//! rotating `Icon::ChevronRight` (`0° → 90°` in `250 ms` on `ease::SIGNATURE`), subtle vertical
//! indent guides, active selection in `theme.selected_fill()` / `theme.on_selected()`, and
//! keyboard-only focus rings in `theme.focus_ring()`.
//!
//! ```ignore
//! TreeView::new("project-tree", &theme, nodes)
//!     .expanded(expanded)
//!     .selected(selected)
//!     .checkable(true)
//!     .checked(checked)
//!     .on_toggle(|id, open, _, cx| { /* update expanded */ })
//!     .on_select(|id, _, cx| { /* update selected */ })
//!     .on_check(|id, checked, _, cx| { /* update checked */ })
//!     .h(px(280.0))
//! ```

use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ContentMask, Div, ElementId, FontWeight, HighlightStyle, IntoElement,
    KeyDownEvent, ParentElement, RenderOnce, SharedString, StyleRefinement, Styled, StyledText,
    Transformation, UniformListScrollHandle, Window, canvas, div, fill, point, prelude::*, px,
    radians, size,
};
use mk_icons::{FileIcon, Icon, file_icon, icon};
use mk_theme::Theme;

use crate::checkbox::Checkbox;
use crate::disclosure::{DISCLOSURE_CHEVRON_DURATION, disclosure_chevron_radians_at};
use crate::empty_state::EmptyState;
use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::list::VirtualList;
use crate::motion::{self, DISABLED_OPACITY, Tween};

const PILL_DURATION: Duration = Duration::from_millis(300);
const BRANCH_ENTER_DURATION: Duration = Duration::from_millis(240);
const BRANCH_ENTER_STAGGER: Duration = Duration::from_millis(25);
const BRANCH_ENTER_MAX_STAGGER_INDEX: usize = 14;
const BRANCH_ENTER_OFFSET_PX: f32 = 10.0;

type ToggleFn = Rc<dyn Fn(SharedString, bool, &mut Window, &mut App) + 'static>;
type SelectFn = Rc<dyn Fn(SharedString, &mut Window, &mut App) + 'static>;
type CheckFn = Rc<dyn Fn(SharedString, bool, &mut Window, &mut App) + 'static>;

/// Three-state checkbox resolution for a tree node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CheckState {
    #[default]
    Unchecked,
    Indeterminate,
    Checked,
}

/// One node in a [`TreeView`].
#[derive(Clone, Debug)]
pub struct TreeNode {
    pub id: SharedString,
    pub label: SharedString,
    pub icon: Option<Icon>,
    pub file_icon: Option<FileIcon>,
    pub badge: Option<SharedString>,
    pub meta: Option<SharedString>,
    pub disabled: bool,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            file_icon: None,
            badge: None,
            meta: None,
            disabled: false,
            children: Vec::new(),
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn file_icon(mut self, file_icon: FileIcon) -> Self {
        self.file_icon = Some(file_icon);
        self
    }

    pub fn badge(mut self, badge: impl Into<SharedString>) -> Self {
        self.badge = Some(badge.into());
        self
    }

    pub fn meta(mut self, meta: impl Into<SharedString>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn children(mut self, children: Vec<TreeNode>) -> Self {
        self.children = children;
        self
    }
}

/// Flattened visible row produced by [`flatten_tree`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlatTreeRow {
    pub id: SharedString,
    pub label: SharedString,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
    pub selected: bool,
    pub check: CheckState,
    pub disabled: bool,
    pub badge: Option<SharedString>,
    pub meta: Option<SharedString>,
    pub icon: Option<Icon>,
    pub file_icon: Option<FileIcon>,
    pub parent_id: Option<SharedString>,
}

fn is_combining_mark(ch: char) -> bool {
    matches!(
        ch,
        '\u{0300}'..='\u{036F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}'
    )
}

fn fold_latin(ch: char) -> char {
    match ch {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'Á' | 'À' | 'Â' | 'Ä' | 'Ã' | 'Å' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' | 'Ó' | 'Ò' | 'Ô' | 'Ö' | 'Õ' | 'Ø' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
        'ñ' | 'Ñ' => 'n',
        'ç' | 'Ç' => 'c',
        'ý' | 'ÿ' | 'Ý' | 'Ÿ' => 'y',
        'ž' | 'Ž' => 'z',
        'š' | 'Š' => 's',
        'č' | 'Č' => 'c',
        'ř' | 'Ř' => 'r',
        'ď' | 'Ď' => 'd',
        'ť' | 'Ť' => 't',
        'ň' | 'Ň' => 'n',
        other => other,
    }
}

/// Folds `s` to lowercase without combining diacritics or common Latin accents (`"Guía"` → `"guia"`).
pub(crate) fn fold_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if is_combining_mark(ch) {
            continue;
        }
        for lc in fold_latin(ch).to_lowercase() {
            out.push(lc);
        }
    }
    out
}

/// Returns non-overlapping UTF-8 byte ranges of `text` matching `query` (case- and accent-insensitive).
pub(crate) fn highlight_match_ranges(text: &str, query: &str) -> Vec<Range<usize>> {
    let needle: Vec<char> = fold_text(query.trim()).chars().collect();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut hay: Vec<(usize, usize, char)> = Vec::with_capacity(text.len());
    for (idx, ch) in text.char_indices() {
        let end = idx + ch.len_utf8();
        if is_combining_mark(ch) {
            if let Some(last) = hay.last_mut() {
                last.1 = end;
            }
            continue;
        }
        for lc in fold_latin(ch).to_lowercase() {
            hay.push((idx, end, lc));
        }
    }
    if needle.len() > hay.len() {
        return Vec::new();
    }
    let mut ranges = Vec::new();
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        if hay[i..i + needle.len()]
            .iter()
            .zip(needle.iter())
            .all(|((_, _, hc), &nc)| *hc == nc)
        {
            let start_b = hay[i].0;
            let end_b = hay[i + needle.len() - 1].1;
            ranges.push(start_b..end_b);
            i += needle.len();
        } else {
            i += 1;
        }
    }
    ranges
}

fn node_matches(node: &TreeNode, query_folded: &str) -> bool {
    if query_folded.is_empty() {
        return true;
    }
    if fold_text(node.label.as_ref()).contains(query_folded) {
        return true;
    }
    if node
        .meta
        .as_ref()
        .is_some_and(|m| fold_text(m.as_ref()).contains(query_folded))
    {
        return true;
    }
    node.children.iter().any(|c| node_matches(c, query_folded))
}

fn resolve_check_state(node: &TreeNode, checked: &HashSet<SharedString>) -> CheckState {
    if node.children.is_empty() {
        return if checked.contains(&node.id) {
            CheckState::Checked
        } else {
            CheckState::Unchecked
        };
    }
    let mut total = 0usize;
    let mut all_checked = 0usize;
    let mut any_checked_or_indet = false;
    for child in &node.children {
        if child.disabled {
            continue;
        }
        total += 1;
        match resolve_check_state(child, checked) {
            CheckState::Checked => {
                all_checked += 1;
                any_checked_or_indet = true;
            }
            CheckState::Indeterminate => {
                any_checked_or_indet = true;
            }
            CheckState::Unchecked => {}
        }
    }
    if total == 0 {
        return if checked.contains(&node.id) {
            CheckState::Checked
        } else {
            CheckState::Unchecked
        };
    }
    if all_checked == total {
        CheckState::Checked
    } else if any_checked_or_indet {
        CheckState::Indeterminate
    } else {
        CheckState::Unchecked
    }
}

#[allow(clippy::too_many_arguments)]
fn flatten_rec(
    nodes: &[TreeNode],
    depth: usize,
    parent_id: Option<SharedString>,
    expanded: &HashSet<SharedString>,
    selected: Option<&str>,
    checked: &HashSet<SharedString>,
    query_lower: &str,
    out: &mut Vec<FlatTreeRow>,
) {
    for node in nodes {
        if !node_matches(node, query_lower) {
            continue;
        }
        let has_children = !node.children.is_empty();
        let is_expanded = has_children && (!query_lower.is_empty() || expanded.contains(&node.id));
        let check = resolve_check_state(node, checked);
        out.push(FlatTreeRow {
            id: node.id.clone(),
            label: node.label.clone(),
            depth,
            has_children,
            expanded: is_expanded,
            selected: selected.is_some_and(|s| s == node.id.as_ref()),
            check,
            disabled: node.disabled,
            badge: node.badge.clone(),
            meta: node.meta.clone(),
            icon: node.icon,
            file_icon: node.file_icon,
            parent_id: parent_id.clone(),
        });
        if is_expanded {
            flatten_rec(
                &node.children,
                depth + 1,
                Some(node.id.clone()),
                expanded,
                selected,
                checked,
                query_lower,
                out,
            );
        }
    }
}

/// Flattens visible tree branches in display order, resolving 3-state checkboxes and optional
/// case-insensitive search filtering (matching nodes auto-expand their ancestors).
///
/// ```
/// use std::collections::HashSet;
/// use gpui::SharedString;
/// use mk_ui::tree_view::{CheckState, TreeNode, flatten_tree};
///
/// let tree = vec![TreeNode::new("src", "src").children(vec![
///     TreeNode::new("src/a.rs", "a.rs"),
///     TreeNode::new("src/b.rs", "b.rs"),
/// ])];
/// let mut expanded = HashSet::new();
/// expanded.insert(SharedString::from("src"));
/// let mut checked = HashSet::new();
/// checked.insert(SharedString::from("src/a.rs"));
///
/// let rows = flatten_tree(&tree, &expanded, Some("src/a.rs"), &checked, "");
/// assert_eq!(rows.len(), 3);
/// assert_eq!(rows[0].check, CheckState::Indeterminate);
/// assert!(rows[1].selected);
/// ```
pub fn flatten_tree(
    nodes: &[TreeNode],
    expanded: &HashSet<SharedString>,
    selected: Option<&str>,
    checked: &HashSet<SharedString>,
    query: &str,
) -> Vec<FlatTreeRow> {
    let query_folded = fold_text(query.trim());
    let mut out = Vec::new();
    flatten_rec(
        nodes,
        0,
        None,
        expanded,
        selected,
        checked,
        &query_folded,
        &mut out,
    );
    out
}

fn find_node<'a>(nodes: &'a [TreeNode], target_id: &str) -> Option<&'a TreeNode> {
    for node in nodes {
        if node.id.as_ref() == target_id {
            return Some(node);
        }
        if let Some(found) = find_node(&node.children, target_id) {
            return Some(found);
        }
    }
    None
}

fn collect_enabled_ids(node: &TreeNode, out: &mut Vec<SharedString>) {
    if node.disabled {
        return;
    }
    out.push(node.id.clone());
    for child in &node.children {
        collect_enabled_ids(child, out);
    }
}

/// Toggles `target_id` and all of its enabled descendants in `checked`: unchecks the whole subtree
/// when it is currently fully [`CheckState::Checked`], otherwise checks every enabled node in it.
///
/// ```
/// use std::collections::HashSet;
/// use gpui::SharedString;
/// use mk_ui::tree_view::{TreeNode, toggle_check_subtree};
///
/// let tree = vec![TreeNode::new("src", "src").children(vec![
///     TreeNode::new("a", "a.rs"),
///     TreeNode::new("b", "b.rs"),
/// ])];
/// let mut checked = HashSet::new();
/// toggle_check_subtree(&tree, "src", &mut checked);
/// assert!(checked.contains(&SharedString::from("a")));
/// assert!(checked.contains(&SharedString::from("b")));
/// toggle_check_subtree(&tree, "src", &mut checked);
/// assert!(checked.is_empty());
/// ```
pub fn toggle_check_subtree(
    nodes: &[TreeNode],
    target_id: &str,
    checked: &mut HashSet<SharedString>,
) {
    let Some(target) = find_node(nodes, target_id) else {
        return;
    };
    if target.disabled {
        return;
    }
    let currently_full = resolve_check_state(target, checked) == CheckState::Checked;
    let mut ids = Vec::new();
    collect_enabled_ids(target, &mut ids);
    if currently_full {
        for id in ids {
            checked.remove(&id);
        }
    } else {
        for id in ids {
            checked.insert(id);
        }
    }
}

/// Virtualized tree view with expandable branches, optional 3-state checkboxes, search filter,
/// and keyboard navigation.
#[derive(IntoElement)]
pub struct TreeView {
    base: Div,
    id: ElementId,
    theme: Theme,
    nodes: Vec<TreeNode>,
    expanded: HashSet<SharedString>,
    selected: Option<SharedString>,
    checkable: bool,
    checked: HashSet<SharedString>,
    query: SharedString,
    row_height: f32,
    indent: f32,
    mono: bool,
    toggled_at: Option<Instant>,
    toggled_id: Option<SharedString>,
    scroll: Option<UniformListScrollHandle>,
    focusable: bool,
    empty_label: SharedString,
    on_toggle: Option<ToggleFn>,
    on_select: Option<SelectFn>,
    on_check: Option<CheckFn>,
}

impl TreeView {
    pub fn new(id: impl Into<ElementId>, theme: &Theme, nodes: Vec<TreeNode>) -> Self {
        Self {
            base: div().flex().flex_col().min_h_0(),
            id: id.into(),
            theme: *theme,
            nodes,
            expanded: HashSet::new(),
            selected: None,
            checkable: false,
            checked: HashSet::new(),
            query: SharedString::default(),
            row_height: 28.0,
            indent: 16.0,
            mono: false,
            toggled_at: None,
            toggled_id: None,
            scroll: None,
            focusable: true,
            empty_label: SharedString::new_static("Sin elementos"),
            on_toggle: None,
            on_select: None,
            on_check: None,
        }
    }

    pub fn expanded(mut self, expanded: HashSet<SharedString>) -> Self {
        self.expanded = expanded;
        self
    }

    pub fn selected(mut self, selected: Option<SharedString>) -> Self {
        self.selected = selected;
        self
    }

    pub fn checkable(mut self, checkable: bool) -> Self {
        self.checkable = checkable;
        self
    }

    pub fn checked(mut self, checked: HashSet<SharedString>) -> Self {
        self.checked = checked;
        self
    }

    pub fn query(mut self, query: impl Into<SharedString>) -> Self {
        self.query = query.into();
        self
    }

    pub fn row_height(mut self, height: f32) -> Self {
        self.row_height = height.max(20.0);
        self
    }

    pub fn indent(mut self, indent: f32) -> Self {
        self.indent = indent.max(8.0);
        self
    }

    /// Uses `Geist Mono` (`theme.typography.mono_family`) for row labels.
    pub fn mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }

    /// Animates the chevron rotation of `node_id` starting at `at` (`250 ms` `SIGNATURE`).
    pub fn toggled_at(mut self, at: Option<Instant>, node_id: Option<SharedString>) -> Self {
        self.toggled_at = at;
        self.toggled_id = node_id;
        self
    }

    pub fn track_scroll(mut self, handle: UniformListScrollHandle) -> Self {
        self.scroll = Some(handle);
        self
    }

    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn empty_label(mut self, label: impl Into<SharedString>) -> Self {
        self.empty_label = label.into();
        self
    }

    pub fn on_toggle(
        mut self,
        f: impl Fn(SharedString, bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    pub fn on_select(mut self, f: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn on_check(
        mut self,
        f: impl Fn(SharedString, bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_check = Some(Rc::new(f));
        self
    }
}

impl Styled for TreeView {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

struct TreeViewState {
    scroll_handle: UniformListScrollHandle,
    pill_y: Tween<f32>,
    pill_h: Tween<f32>,
    pill_visible: bool,
    last_selected: Option<SharedString>,
    interactive_toggle: Option<(Instant, SharedString, bool)>,
}

impl TreeViewState {
    fn new(row_height: f32) -> Self {
        Self {
            scroll_handle: UniformListScrollHandle::new(),
            pill_y: Tween::new(0.0),
            pill_h: Tween::new(row_height),
            pill_visible: false,
            last_selected: None,
            interactive_toggle: None,
        }
    }
}

/// Computes `(offset_x_px, opacity)` for a staggered child row entering a newly expanded branch
/// (`10 px -> 0` and `0 -> 1` in `240 ms` `ease::SIGNATURE`, `25 ms` between rows).
pub(crate) fn branch_enter_pose_at(rel: usize, started: Instant, at: Instant) -> (f32, f32) {
    if motion::reduced_motion() {
        return (0.0, 1.0);
    }
    let delay = BRANCH_ENTER_STAGGER * (rel.min(BRANCH_ENTER_MAX_STAGGER_INDEX) as u32);
    let elapsed = at.saturating_duration_since(started);
    if elapsed <= delay {
        return (BRANCH_ENTER_OFFSET_PX, 0.0);
    }
    if elapsed >= delay + BRANCH_ENTER_DURATION {
        return (0.0, 1.0);
    }
    let p = ((elapsed - delay).as_secs_f32() / BRANCH_ENTER_DURATION.as_secs_f32()).clamp(0.0, 1.0);
    let e = motion::ease::SIGNATURE.solve(p).clamp(0.0, 1.0);
    (BRANCH_ENTER_OFFSET_PX * (1.0 - e), e)
}

impl RenderOnce for TreeView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let t = self.theme;
        let c = t.colors;
        let ty = t.typography;
        let rows = flatten_tree(
            &self.nodes,
            &self.expanded,
            self.selected.as_ref().map(|s| s.as_ref()),
            &self.checked,
            self.query.as_ref(),
        );
        let at = motion::now();
        let state_id = ElementId::NamedChild(
            Box::new(self.id.clone()),
            SharedString::new_static("tv-state"),
        );
        let state_entity =
            window.use_keyed_state(state_id, cx, |_, _| TreeViewState::new(self.row_height));

        let max_branch_dur =
            BRANCH_ENTER_STAGGER * (BRANCH_ENTER_MAX_STAGGER_INDEX as u32) + BRANCH_ENTER_DURATION;
        let max_toggle_dur = max_branch_dur.max(DISCLOSURE_CHEVRON_DURATION);

        let selected_ix = self
            .selected
            .as_ref()
            .and_then(|sel| rows.iter().position(|r| &r.id == sel));

        let (
            (eff_toggled_at, eff_toggled_id),
            (pill_visible, pill_y_val, pill_h_val),
            default_scroll,
        ) = state_entity.update(cx, |st, _| {
            let eff_toggle = if self.toggled_at.is_some() && self.toggled_id.is_some() {
                st.interactive_toggle = None;
                (self.toggled_at, self.toggled_id.clone())
            } else if let Some((t0, id, open)) = st.interactive_toggle.clone()
                && self.expanded.contains(&id) == open
                && at.saturating_duration_since(t0) < max_toggle_dur
            {
                (Some(t0), Some(id))
            } else {
                st.interactive_toggle = None;
                (None, None)
            };

            match (selected_ix, &self.selected) {
                (Some(ix), Some(sel_id)) => {
                    let target_y = ix as f32 * self.row_height;
                    let target_h = self.row_height;
                    if !st.pill_visible {
                        st.pill_y.set(target_y);
                        st.pill_h.set(target_h);
                        st.pill_visible = true;
                        st.last_selected = Some(sel_id.clone());
                    } else if st.last_selected.as_ref() != Some(sel_id) {
                        st.pill_y
                            .to_at(target_y, PILL_DURATION, motion::ease::SWATCH, at);
                        st.pill_h
                            .to_at(target_h, PILL_DURATION, motion::ease::SWATCH, at);
                        st.last_selected = Some(sel_id.clone());
                    } else {
                        if st.pill_y.target() != target_y {
                            st.pill_y.set(target_y);
                        }
                        if st.pill_h.target() != target_h {
                            st.pill_h.set(target_h);
                        }
                    }
                }
                _ => {
                    st.pill_visible = false;
                    st.last_selected = None;
                    st.pill_y.set(0.0);
                    st.pill_h.set(self.row_height);
                }
            }

            let pill_out = if st.pill_visible {
                (true, st.pill_y.tick(window), st.pill_h.tick(window))
            } else {
                (false, 0.0, self.row_height)
            };

            (eff_toggle, pill_out, st.scroll_handle.clone())
        });

        let mut desc_ord: Vec<Option<usize>> = vec![None; rows.len()];
        if let (Some(start), Some(tid)) = (eff_toggled_at, eff_toggled_id.as_ref())
            && let Some(parent_ix) = rows.iter().position(|r| r.id == *tid && r.expanded)
        {
            let parent_depth = rows[parent_ix].depth;
            let mut ord = 0usize;
            for (ix, r) in rows.iter().enumerate().skip(parent_ix + 1) {
                if r.depth > parent_depth {
                    desc_ord[ix] = Some(ord);
                    ord += 1;
                } else {
                    break;
                }
            }
            if ord > 0 && !motion::reduced_motion() {
                let max_rel = (ord - 1).min(BRANCH_ENTER_MAX_STAGGER_INDEX) as u32;
                let total_dur = BRANCH_ENTER_STAGGER * max_rel + BRANCH_ENTER_DURATION;
                if at.saturating_duration_since(start) < total_dur {
                    motion::request_frame(window);
                }
            }
        }

        let chevron_animating = eff_toggled_at.is_some_and(|start| {
            !motion::reduced_motion()
                && at.saturating_duration_since(start) < DISCLOSURE_CHEVRON_DURATION
        });
        if chevron_animating {
            motion::request_frame(window);
        }

        let handle = if self.focusable {
            Some(focus::handle(window, cx, &self.id))
        } else {
            None
        };

        let key_rows = Rc::new(rows);
        let key_select = self.on_select.clone();
        let key_toggle = self.on_toggle.clone();
        let key_check = self.on_check.clone();
        let checkable = self.checkable;
        let selected_id = self.selected.clone();
        let active_scroll = self.scroll.unwrap_or(default_scroll);
        let state_for_key = state_entity.clone();

        let body = if key_rows.is_empty() {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    EmptyState::new(&t, self.empty_label)
                        .icon(Icon::Search)
                        .padding_y(16.0),
                )
                .into_any_element()
        } else {
            let rows_ref = key_rows.clone();
            let desc_ord_ref = Rc::new(desc_ord);
            let row_h = self.row_height;
            let indent = self.indent;
            let mono = self.mono;
            let query = self.query.clone();
            let on_select = self.on_select.clone();
            let on_toggle = self.on_toggle.clone();
            let on_check = self.on_check.clone();
            let state_for_rows = state_entity.clone();
            let list_id =
                ElementId::NamedChild(Box::new(self.id.clone()), SharedString::new_static("list"));

            let hl_style = HighlightStyle {
                color: Some(t.focus_ring().into()),
                font_weight: Some(FontWeight::SEMIBOLD),
                ..Default::default()
            };

            let list = VirtualList::new(list_id, rows_ref.len(), row_h, move |range, _, _| {
                range
                    .map(|ix| {
                        let row = &rows_ref[ix];
                        let is_selected = row.selected;
                        let is_disabled = row.disabled;
                        let fg = if is_selected { t.on_selected() } else { c.text };
                        let hover_bg = gpui::Rgba {
                            a: motion::HOVER_LAYER,
                            ..fg
                        };

                        let row_id_str = row.id.clone();
                        let row_el_id =
                            ElementId::Name(SharedString::from(format!("tv-row-{ix}-{}", row.id)));
                        let is_toggled_row = eff_toggled_id
                            .as_ref()
                            .is_some_and(|tid| tid.as_ref() == row.id.as_ref());
                        let angle = disclosure_chevron_radians_at(
                            row.expanded,
                            if is_toggled_row { eff_toggled_at } else { None },
                            at,
                        );

                        let mut el = div()
                            .id(row_el_id)
                            .w_full()
                            .h(px(row_h))
                            .px(px(6.0))
                            .rounded(px(6.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .text_color(fg)
                            .font_family(if mono { ty.mono_family } else { ty.ui_family })
                            .text_size(px(if mono { ty.mono_size } else { ty.ui_size_sm }))
                            .when(is_disabled, |d| d.opacity(DISABLED_OPACITY))
                            .when(!is_disabled, |d| {
                                d.cursor_pointer().hover(move |s| s.bg(hover_bg))
                            });

                        if let (Some(rel), Some(start)) = (desc_ord_ref[ix], eff_toggled_at) {
                            let (offset_x, opacity) = branch_enter_pose_at(rel, start, at);
                            if offset_x.abs() > f32::EPSILON || opacity < 1.0 {
                                el = el.relative().left(px(offset_x)).opacity(opacity);
                            }
                        }

                        if row.depth > 0 {
                            el = el.children((0..row.depth).map(|_| {
                                div()
                                    .w(px(indent))
                                    .h_full()
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(div().w(px(1.0)).h_full().bg(gpui::Rgba {
                                        a: c.outline_soft.a * 0.45,
                                        ..c.outline_soft
                                    }))
                            }));
                        }

                        let chev_slot = if row.has_children {
                            let tid = row.id.clone();
                            let next_open = !row.expanded;
                            let on_tog = on_toggle.clone();
                            let st_tog = state_for_rows.clone();
                            div()
                                .id(ElementId::Name(SharedString::from(format!(
                                    "tv-chev-{ix}-{}",
                                    row.id
                                ))))
                                .size(px(18.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(4.0))
                                .child(
                                    icon(Icon::ChevronRight, 12.0, c.muted).with_transformation(
                                        Transformation::rotate(radians(angle)),
                                    ),
                                )
                                .when(!is_disabled, |d| {
                                    d.cursor_pointer().on_click(move |_, window, cx| {
                                        st_tog.update(cx, |st, _| {
                                            st.interactive_toggle =
                                                Some((motion::now(), tid.clone(), next_open));
                                        });
                                        if let Some(f) = &on_tog {
                                            f(tid.clone(), next_open, window, cx);
                                        }
                                        cx.stop_propagation();
                                    })
                                })
                                .into_any_element()
                        } else {
                            div().size(px(18.0)).flex_none().into_any_element()
                        };
                        el = el.child(chev_slot);

                        if checkable {
                            let cid = row.id.clone();
                            let on_chk = on_check.clone();
                            let mut cb = Checkbox::new(
                                SharedString::from(format!("tv-chk-{ix}-{}", row.id)),
                                &t,
                            )
                            .checked(row.check == CheckState::Checked)
                            .indeterminate(row.check == CheckState::Indeterminate)
                            .disabled(is_disabled)
                            .focusable(false);
                            if let Some(f) = on_chk {
                                cb = cb.on_change(move |val, window, cx| {
                                    f(cid.clone(), val, window, cx);
                                });
                            }
                            el = el.child(cb);
                        }

                        if let Some(fi) = row.file_icon {
                            el = el.child(div().flex_none().child(file_icon(fi, 14.0, fg)));
                        } else if let Some(ic) = row.icon {
                            let ic_color = if is_selected { fg } else { c.muted };
                            el = el.child(div().flex_none().child(icon(ic, 14.0, ic_color)));
                        }

                        let ranges = if query.is_empty() {
                            Vec::new()
                        } else {
                            highlight_match_ranges(row.label.as_ref(), query.as_ref())
                        };
                        let label_el = if ranges.is_empty() {
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .when(is_selected, |d| d.font_weight(FontWeight::MEDIUM))
                                .child(row.label.clone())
                        } else {
                            let st = StyledText::new(row.label.clone())
                                .with_highlights(ranges.into_iter().map(|r| (r, hl_style)));
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .when(is_selected, |d| d.font_weight(FontWeight::MEDIUM))
                                .child(st)
                        };
                        el = el.child(label_el);

                        if let Some(meta) = &row.meta {
                            el = el.child(
                                div()
                                    .flex_none()
                                    .text_size(px(11.0))
                                    .text_color(if is_selected { fg } else { c.muted })
                                    .whitespace_nowrap()
                                    .child(meta.clone()),
                            );
                        }

                        if let Some(badge) = &row.badge {
                            el = el.child(
                                div()
                                    .flex_none()
                                    .px(px(6.0))
                                    .py(px(1.0))
                                    .rounded_full()
                                    .bg(c.surface_3)
                                    .text_size(px(10.0))
                                    .text_color(c.muted)
                                    .whitespace_nowrap()
                                    .child(badge.clone()),
                            );
                        }

                        if !is_disabled {
                            let on_sel = on_select.clone();
                            let on_tog = on_toggle.clone();
                            let st_tog = state_for_rows.clone();
                            let has_kids = row.has_children;
                            let next_open = !row.expanded;
                            el = el.on_click(move |ev, window, cx| {
                                if let Some(f) = &on_sel {
                                    f(row_id_str.clone(), window, cx);
                                }
                                if ev.click_count() >= 2 && has_kids {
                                    st_tog.update(cx, |st, _| {
                                        st.interactive_toggle =
                                            Some((motion::now(), row_id_str.clone(), next_open));
                                    });
                                    if let Some(f) = &on_tog {
                                        f(row_id_str.clone(), next_open, window, cx);
                                    }
                                }
                            });
                        }

                        el.into_any_element()
                    })
                    .collect()
            })
            .track_scroll(active_scroll.clone())
            .flex_1()
            .w_full();

            let pill_fill = t.selected_fill();
            let scroll_for_pill = active_scroll;
            let pill_layer = canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    if !pill_visible || pill_h_val <= 0.0 {
                        return;
                    }
                    let scroll_y = f32::from(scroll_for_pill.0.borrow().base_handle.offset().y);
                    let y = bounds.origin.y + px(pill_y_val + scroll_y);
                    let pill_bounds = Bounds::new(
                        point(bounds.origin.x, y),
                        size(bounds.size.width, px(pill_h_val)),
                    );
                    window.with_content_mask(Some(ContentMask { bounds }), |window| {
                        window.paint_quad(fill(pill_bounds, pill_fill).corner_radii(px(6.0)));
                    });
                },
            )
            .absolute()
            .inset_0();

            div()
                .relative()
                .flex_1()
                .w_full()
                .min_h_0()
                .overflow_hidden()
                .child(pill_layer)
                .child(list)
                .into_any_element()
        };

        let container = layout_probe::mark(
            self.base
                .id(self.id.clone())
                .rounded(px(10.0))
                .bg(c.surface_1)
                .p(px(4.0))
                .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                    let rows = &*key_rows;
                    let enabled_indices: Vec<usize> = rows
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| !r.disabled)
                        .map(|(i, _)| i)
                        .collect();
                    if enabled_indices.is_empty() {
                        return;
                    }
                    let cur_pos = selected_id
                        .as_ref()
                        .and_then(|sel| rows.iter().position(|r| &r.id == sel))
                        .and_then(|ri| enabled_indices.iter().position(|&e| e == ri));

                    match ev.keystroke.key.as_str() {
                        "down" => {
                            let next_pos = cur_pos
                                .map(|p| (p + 1).min(enabled_indices.len() - 1))
                                .unwrap_or(0);
                            if let Some(f) = &key_select {
                                f(rows[enabled_indices[next_pos]].id.clone(), window, cx);
                            }
                            cx.stop_propagation();
                        }
                        "up" => {
                            let prev_pos = cur_pos
                                .map(|p| p.saturating_sub(1))
                                .unwrap_or(enabled_indices.len() - 1);
                            if let Some(f) = &key_select {
                                f(rows[enabled_indices[prev_pos]].id.clone(), window, cx);
                            }
                            cx.stop_propagation();
                        }
                        "home" => {
                            if let Some(f) = &key_select {
                                f(rows[enabled_indices[0]].id.clone(), window, cx);
                            }
                            cx.stop_propagation();
                        }
                        "end" => {
                            if let Some(&last) = enabled_indices.last()
                                && let Some(f) = &key_select
                            {
                                f(rows[last].id.clone(), window, cx);
                            }
                            cx.stop_propagation();
                        }
                        "right" => {
                            if let Some(p) = cur_pos {
                                let row = &rows[enabled_indices[p]];
                                if row.has_children && !row.expanded {
                                    state_for_key.update(cx, |st, _| {
                                        st.interactive_toggle =
                                            Some((motion::now(), row.id.clone(), true));
                                    });
                                    if let Some(f) = &key_toggle {
                                        f(row.id.clone(), true, window, cx);
                                    }
                                } else if row.has_children
                                    && row.expanded
                                    && p + 1 < enabled_indices.len()
                                    && let Some(f) = &key_select
                                {
                                    f(rows[enabled_indices[p + 1]].id.clone(), window, cx);
                                }
                            }
                            cx.stop_propagation();
                        }
                        "left" => {
                            if let Some(p) = cur_pos {
                                let row = &rows[enabled_indices[p]];
                                if row.has_children && row.expanded {
                                    state_for_key.update(cx, |st, _| {
                                        st.interactive_toggle =
                                            Some((motion::now(), row.id.clone(), false));
                                    });
                                    if let Some(f) = &key_toggle {
                                        f(row.id.clone(), false, window, cx);
                                    }
                                } else if let Some(parent) = &row.parent_id
                                    && let Some(f) = &key_select
                                {
                                    f(parent.clone(), window, cx);
                                }
                            }
                            cx.stop_propagation();
                        }
                        "enter" => {
                            if let Some(p) = cur_pos {
                                let row = &rows[enabled_indices[p]];
                                if row.has_children {
                                    let next_open = !row.expanded;
                                    state_for_key.update(cx, |st, _| {
                                        st.interactive_toggle =
                                            Some((motion::now(), row.id.clone(), next_open));
                                    });
                                    if let Some(f) = &key_toggle {
                                        f(row.id.clone(), next_open, window, cx);
                                    }
                                } else if let Some(f) = &key_select {
                                    f(row.id.clone(), window, cx);
                                }
                            }
                            cx.stop_propagation();
                        }
                        "space" => {
                            if let Some(p) = cur_pos {
                                let row = &rows[enabled_indices[p]];
                                if checkable {
                                    if let Some(f) = &key_check {
                                        let next = row.check != CheckState::Checked;
                                        f(row.id.clone(), next, window, cx);
                                    }
                                } else if let Some(f) = &key_select {
                                    f(row.id.clone(), window, cx);
                                }
                            }
                            cx.stop_propagation();
                        }
                        _ => {}
                    }
                })
                .child(body),
            BoxKind::Region,
            "tree_view",
            false,
        );

        focus::wire(container, handle, &self.id, 10.0, t.focus_ring())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::time::Duration;

    use gpui::{Context, TestAppContext};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
    };
    use crate::testing::{open_window, press};

    fn sample_tree() -> Vec<TreeNode> {
        vec![
            TreeNode::new("crates", "crates")
                .icon(Icon::Folder)
                .children(vec![
                    TreeNode::new("crates/mk_ui", "mk_ui")
                        .icon(Icon::Folder)
                        .children(vec![
                            TreeNode::new("crates/mk_ui/lib.rs", "lib.rs")
                                .file_icon(FileIcon::Rust)
                                .meta("4.2 KB"),
                            TreeNode::new("crates/mk_ui/tree.rs", "tree.rs")
                                .file_icon(FileIcon::Rust)
                                .disabled(true),
                        ]),
                ]),
            TreeNode::new("README.md", "README.md")
                .file_icon(FileIcon::Markdown)
                .badge("docs"),
        ]
    }

    #[test]
    fn flatten_tree_handles_expansion_query_and_three_state_checks() {
        let tree = sample_tree();
        let mut expanded = HashSet::new();
        let mut checked = HashSet::new();

        let collapsed = flatten_tree(&tree, &expanded, None, &checked, "");
        assert_eq!(collapsed.len(), 2);
        assert_eq!(collapsed[0].id.as_ref(), "crates");
        assert_eq!(collapsed[0].check, CheckState::Unchecked);

        let filtered = flatten_tree(&tree, &expanded, None, &checked, "lib.rs");
        assert_eq!(filtered.len(), 3);
        assert_eq!(filtered[2].id.as_ref(), "crates/mk_ui/lib.rs");

        expanded.insert(SharedString::from("crates"));
        expanded.insert(SharedString::from("crates/mk_ui"));
        toggle_check_subtree(&tree, "crates/mk_ui/lib.rs", &mut checked);
        let rows = flatten_tree(&tree, &expanded, Some("crates/mk_ui/lib.rs"), &checked, "");
        assert_eq!(rows[0].check, CheckState::Checked);
        assert!(rows[2].selected);
    }

    #[test]
    fn toggle_check_subtree_checks_and_unchecks_enabled_nodes() {
        let tree = vec![
            TreeNode::new("root", "root")
                .children(vec![TreeNode::new("a", "a"), TreeNode::new("b", "b")]),
        ];
        let mut checked = HashSet::new();
        checked.insert(SharedString::from("a"));
        let rows = flatten_tree(&tree, &HashSet::new(), None, &checked, "");
        assert_eq!(rows[0].check, CheckState::Indeterminate);

        toggle_check_subtree(&tree, "root", &mut checked);
        assert!(checked.contains(&SharedString::from("a")));
        assert!(checked.contains(&SharedString::from("b")));

        toggle_check_subtree(&tree, "root", &mut checked);
        assert!(checked.is_empty());
    }

    struct TreeHarness {
        expanded: HashSet<SharedString>,
        selected: Option<SharedString>,
        checked: HashSet<SharedString>,
        query: SharedString,
        toggled_at: Option<Instant>,
        toggled_id: Option<SharedString>,
        log: Rc<RefCell<Vec<String>>>,
    }

    impl gpui::Render for TreeHarness {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            let this_sel = cx.entity();
            let this_tog = cx.entity();
            let this_chk = cx.entity();
            let log_sel = self.log.clone();
            let log_tog = self.log.clone();
            let log_chk = self.log.clone();
            layout_probe::mark(
                div().size_full().p(px(12.0)).child(
                    TreeView::new("tv-test", &theme, sample_tree())
                        .h(px(220.0))
                        .expanded(self.expanded.clone())
                        .selected(self.selected.clone())
                        .checkable(true)
                        .checked(self.checked.clone())
                        .query(self.query.clone())
                        .toggled_at(self.toggled_at, self.toggled_id.clone())
                        .on_select(move |id, _, cx| {
                            log_sel.borrow_mut().push(format!("select:{id}"));
                            this_sel.update(cx, |s, cx| {
                                s.selected = Some(id);
                                cx.notify();
                            });
                        })
                        .on_toggle(move |id, open, _, cx| {
                            log_tog.borrow_mut().push(format!("toggle:{id}:{open}"));
                            this_tog.update(cx, |s, cx| {
                                if open {
                                    s.expanded.insert(id.clone());
                                } else {
                                    s.expanded.remove(&id);
                                }
                                s.toggled_at = Some(motion::now());
                                s.toggled_id = Some(id);
                                cx.notify();
                            });
                        })
                        .on_check(move |id, on, _, cx| {
                            log_chk.borrow_mut().push(format!("check:{id}:{on}"));
                            this_chk.update(cx, |s, cx| {
                                if on {
                                    s.checked.insert(id);
                                } else {
                                    s.checked.remove(&id);
                                }
                                cx.notify();
                            });
                        }),
                ),
                BoxKind::Region,
                "root",
                false,
            )
        }
    }

    #[gpui::test]
    fn keyboard_navigation_and_idle_at_rest(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let log = Rc::new(RefCell::new(Vec::new()));
        let (_, vcx) = open_window(cx, |_, _| TreeHarness {
            expanded: HashSet::new(),
            selected: Some(SharedString::from("crates")),
            checked: HashSet::new(),
            query: SharedString::default(),
            toggled_at: None,
            toggled_id: None,
            log: log.clone(),
        });

        assert_idle(vcx);

        press(vcx, "tab right");
        assert!(log.borrow().iter().any(|e| e == "toggle:crates:true"));

        advance(Duration::from_millis(300));
        assert_idle(vcx);

        press(vcx, "down");
        assert!(log.borrow().iter().any(|e| e == "select:crates/mk_ui"));
        advance(Duration::from_millis(300));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_and_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let mut expanded = HashSet::new();
        expanded.insert(SharedString::from("crates"));
        let (_, vcx) = open_window(cx, |_, _| TreeHarness {
            expanded,
            selected: Some(SharedString::from("crates")),
            checked: HashSet::new(),
            query: SharedString::default(),
            toggled_at: Some(motion::now()),
            toggled_id: Some(SharedString::from("crates")),
            log: Rc::new(RefCell::new(Vec::new())),
        });

        assert_idle(vcx);

        let frame = measure(vcx, 560.0, 320.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "layout issues: {bad:?}");
    }

    #[test]
    fn highlight_match_ranges_ignores_case_and_accents() {
        assert_eq!(highlight_match_ranges("Canción", "cancion"), vec![0..8]);
        assert_eq!(highlight_match_ranges("Guía-rápida.md", "guia"), vec![0..5]);
        assert_eq!(
            highlight_match_ranges("Cancio\u{0301}n", "cion"),
            vec![3..9]
        );
        assert_eq!(
            highlight_match_ranges("foo_bar_foo", "FOO"),
            vec![0..3, 8..11]
        );
        assert!(highlight_match_ranges("tree_view.rs", "   ").is_empty());

        let nodes = vec![TreeNode::new("guia", "Guía-rápida.md")];
        let rows = flatten_tree(&nodes, &HashSet::new(), None, &HashSet::new(), "guia");
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn branch_enter_pose_staggers_and_respects_reduced_motion() {
        let _clock = freeze_clock();
        let _r = reduced_motion_override(false);
        let t0 = motion::now();

        assert_eq!(branch_enter_pose_at(0, t0, t0), (10.0, 0.0));
        assert_eq!(
            branch_enter_pose_at(1, t0, t0 + Duration::from_millis(25)),
            (10.0, 0.0)
        );
        let (x_mid, op_mid) = branch_enter_pose_at(1, t0, t0 + Duration::from_millis(145));
        assert!(x_mid > 0.0 && x_mid < 10.0);
        assert!(op_mid > 0.0 && op_mid < 1.0);
        assert_eq!(
            branch_enter_pose_at(1, t0, t0 + Duration::from_millis(265)),
            (0.0, 1.0)
        );

        let _r2 = reduced_motion_override(true);
        assert_eq!(branch_enter_pose_at(0, t0, t0), (0.0, 1.0));
    }

    #[gpui::test]
    fn sliding_pill_animates_between_rows_and_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let mut expanded = HashSet::new();
        expanded.insert(SharedString::from("crates"));
        let (view, vcx) = open_window(cx, |_, _| TreeHarness {
            expanded,
            selected: Some(SharedString::from("crates")),
            checked: HashSet::new(),
            query: SharedString::default(),
            toggled_at: None,
            toggled_id: None,
            log: Rc::new(RefCell::new(Vec::new())),
        });
        assert_idle(vcx);

        let probe = FrameProbe::start();
        view.update(vcx, |s, cx| {
            s.selected = Some(SharedString::from("README.md"));
            cx.notify();
        });
        vcx.run_until_parked();
        assert!(probe.requested() > 0, "pill slide must request frames");

        advance(Duration::from_millis(150));
        let mid_probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            mid_probe.requested() > 0,
            "pill slide still running at 150 ms"
        );

        advance(Duration::from_millis(160));
        assert_idle(vcx);

        // Under reduced motion, selection jumps with 0 frames.
        let _r_off = reduced_motion_override(true);
        let red_probe = FrameProbe::start();
        view.update(vcx, |s, cx| {
            s.selected = Some(SharedString::from("crates"));
            cx.notify();
        });
        vcx.run_until_parked();
        red_probe.assert_none("sliding pill under reduced motion");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn branch_expansion_staggers_children_and_search_highlight_passes_audit(
        cx: &mut TestAppContext,
    ) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let mut expanded = HashSet::new();
        expanded.insert(SharedString::from("crates"));
        let (view, vcx) = open_window(cx, |_, _| TreeHarness {
            expanded,
            selected: Some(SharedString::from("crates/mk_ui")),
            checked: HashSet::new(),
            query: SharedString::default(),
            toggled_at: None,
            toggled_id: None,
            log: Rc::new(RefCell::new(Vec::new())),
        });
        assert_idle(vcx);

        // Expand `crates/mk_ui` (has 2 children: 25 ms stagger + 240 ms duration = 265 ms).
        let probe = FrameProbe::start();
        press(vcx, "tab right");
        assert!(probe.requested() > 0, "branch expand must request frames");

        advance(Duration::from_millis(270));
        assert_idle(vcx);

        // Set a search query to exercise StyledText::with_highlights + layout_audit.
        view.update(vcx, |s, cx| {
            s.query = SharedString::from("lib");
            cx.notify();
        });
        vcx.run_until_parked();
        advance(Duration::from_millis(310));
        assert_idle(vcx);

        let frame = measure(vcx, 560.0, 320.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "search highlight layout issues: {bad:?}");
    }
}
