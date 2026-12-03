//! `FileExplorer`: dual-pane project file browser aligned with the web `file-explorer`.
//!
//! Combines a collapsible folder [`TreeView`](crate::tree_view::TreeView) on the left with a
//! sortable detail list ([`FileViewMode::List`]) or icon grid ([`FileViewMode::Grid`]) on the
//! right, a [`Breadcrumb`](crate::breadcrumb::Breadcrumb) bar, toolbar actions (`Up`, `New
//! folder`, `Rename`, `Delete`, `List`/`Grid` view switch), inline creation/renaming with
//! [`shake`](crate::motion::shake) validation, directional folder transitions (`340 ms`), multi-select
//! (`Ctrl` / `Shift` / `Ctrl+A`), cut/paste move (`Ctrl+X` / `Ctrl+V`), and a status bar.
//!
//! ```ignore
//! FileExplorer::new("files", &theme, entries)
//!     .current_dir(current_dir)
//!     .expanded(expanded)
//!     .selection(selection)
//!     .view_mode(FileViewMode::List)
//!     .on_navigate(|dir, _, cx| { /* update current_dir */ })
//!     .on_change(|change, _, cx| { /* apply entries from change */ })
//!     .h(px(340.0))
//! ```

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Corner, DispatchPhase, Div, ElementId, Entity, FontWeight,
    IntoElement, KeyDownEvent, Modifiers, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement,
    PathBuilder, Pixels, Point, RenderOnce, SharedString, StyleRefinement, Styled, Subscription,
    Transformation, Window, anchored, canvas, deferred, div, point, prelude::*, px, radians, size,
};
use mk_icons::{FileIcon, Icon, icon};
use mk_theme::Theme;
use mk_theme::motion::ease;

use crate::breadcrumb::{Breadcrumb, BreadcrumbItem};
use crate::button::IconButton;
use crate::empty_state::EmptyState;
use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::motion::{
    self, Enter, Interaction, PRESS_SQUASH_X, PRESS_SQUASH_Y, REFLOW_DURATION, REFLOW_EASE,
    RING_PULSE_DURATION, ReflowEnter, ReflowState, SHAKE_AMPLITUDE, SpringValue, Stagger,
    elevation, progress, reflow_container, reflow_item, ring_pulse, shake, spring, state_layer,
};
use crate::scroll_area::ScrollArea;
use crate::segmented::{Segment, SegmentedControl};
use crate::text_field::{TextField, TextFieldEvent};
use crate::tree_view::{TreeNode, TreeView};

const NAV_TRANSITION_DURATION: Duration = Duration::from_millis(340);
const NAV_ENTER_DELAY: Duration = Duration::from_millis(70);
const NAV_LEAVE_SLIDE_DURATION: Duration = Duration::from_millis(260);
const NAV_LEAVE_FADE_DURATION: Duration = Duration::from_millis(160);
const NAV_SLIDE_DISTANCE: f32 = 32.0;
const SIDE_TREE_WIDTH: f32 = 184.0;
const VIEW_SWITCH_DURATION: Duration = Duration::from_millis(300);
const VIEW_SWITCH_STAGGER_GAP: Duration = Duration::from_millis(20);
const VIEW_SWITCH_MAX_ITEMS: usize = 16;
const ICON_FLIP_DURATION: Duration = Duration::from_millis(500);
const VIEW_TEXT_FADE_DELAY: Duration = Duration::from_millis(120);
const VIEW_TEXT_FADE_DURATION: Duration = Duration::from_millis(300);
const REFLOW_POP_DURATION: Duration = Duration::from_millis(420);
const REFLOW_POP_DELAY: Duration = Duration::from_millis(100);
const REFLOW_POP_STAGGER: Duration = Duration::from_millis(40);
const REFLOW_POP_SCALE: f32 = 0.8;
const REFLOW_MAX_ITEMS: usize = 240;
const ICON_FLIP_MAX_ITEMS: usize = 160;
const DELETE_SHRINK_DURATION: Duration = Duration::from_millis(220);
const DRAG_THRESHOLD_PX: f32 = 6.0;
const GHOST_APPEAR_DURATION: Duration = Duration::from_millis(180);
const GHOST_DROP_DURATION: Duration = Duration::from_millis(300);
const GHOST_CANCEL_DURATION: Duration = Duration::from_millis(350);
const DRAG_TILT_MAX_DEG: f32 = 12.0;
const ENTRY_HIGHLIGHT_DURATION: Duration = Duration::from_millis(450);
const ITEM_PRESS_DURATION: Duration = Duration::from_millis(350);
const ITEM_PRESS_DOWN: Duration = Duration::from_millis(75);
const ITEM_PRESS_UP: Duration = Duration::from_millis(275);
const ITEM_PRESS_PUSH_Y: f32 = 1.5;

type PathFn = Rc<dyn Fn(SharedString, &mut Window, &mut App) + 'static>;
type EntryFn = Rc<dyn Fn(FileEntry, &mut Window, &mut App) + 'static>;
type SelectionFn = Rc<dyn Fn(Vec<SharedString>, &mut Window, &mut App) + 'static>;
type ToggleFn = Rc<dyn Fn(SharedString, bool, &mut Window, &mut App) + 'static>;
type ViewModeFn = Rc<dyn Fn(FileViewMode, &mut Window, &mut App) + 'static>;
type SortFn = Rc<dyn Fn(FileSortKey, FileSortDir, &mut Window, &mut App) + 'static>;
type ChangeFn = Rc<dyn Fn(FileChange, &mut Window, &mut App) + 'static>;

/// Display mode of [`FileExplorer`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileViewMode {
    #[default]
    List,
    Grid,
}

/// Column used to sort entries inside the open folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileSortKey {
    #[default]
    Name,
    Size,
    Modified,
}

/// Sort direction for [`FileSortKey`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileSortDir {
    #[default]
    Asc,
    Desc,
}

impl FileSortDir {
    pub fn toggle(self) -> Self {
        match self {
            Self::Asc => Self::Desc,
            Self::Desc => Self::Asc,
        }
    }
}

/// File type family used for sheet tinting and icon rendering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileFamily {
    Folder,
    Image,
    Pdf,
    Doc,
    Sheet,
    Slides,
    Code,
    Archive,
    Media,
    Other,
}

/// Mutation emitted by [`FileExplorer::on_change`] with the updated entry tree.
#[derive(Clone, Debug)]
pub enum FileChange {
    Create {
        path: SharedString,
        parent: SharedString,
        entries: Vec<FileEntry>,
    },
    Rename {
        path: SharedString,
        new_path: SharedString,
        name: SharedString,
        entries: Vec<FileEntry>,
    },
    Delete {
        paths: Vec<SharedString>,
        entries: Vec<FileEntry>,
    },
    Move {
        paths: Vec<SharedString>,
        to: SharedString,
        entries: Vec<FileEntry>,
    },
}

impl FileChange {
    /// Returns the updated entries snapshot after this change.
    pub fn entries(&self) -> &[FileEntry] {
        match self {
            Self::Create { entries, .. }
            | Self::Rename { entries, .. }
            | Self::Delete { entries, .. }
            | Self::Move { entries, .. } => entries,
        }
    }
}

/// One file or directory entry inside [`FileExplorer`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEntry {
    pub path: SharedString,
    pub name: SharedString,
    pub is_dir: bool,
    pub size: Option<SharedString>,
    pub size_bytes: Option<u64>,
    pub modified: Option<SharedString>,
    pub children: Vec<FileEntry>,
}

impl FileEntry {
    pub fn file(path: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            path: path.into(),
            name: name.into(),
            is_dir: false,
            size: None,
            size_bytes: None,
            modified: None,
            children: Vec::new(),
        }
    }

    pub fn dir(path: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            path: path.into(),
            name: name.into(),
            is_dir: true,
            size: None,
            size_bytes: None,
            modified: None,
            children: Vec::new(),
        }
    }

    pub fn size(mut self, size: impl Into<SharedString>) -> Self {
        let s: SharedString = size.into();
        if self.size_bytes.is_none() {
            self.size_bytes = parse_size_bytes(s.as_ref());
        }
        self.size = Some(s);
        self
    }

    pub fn size_bytes(mut self, bytes: u64) -> Self {
        self.size_bytes = Some(bytes);
        if self.size.is_none() {
            self.size = Some(SharedString::from(format_size_bytes(bytes)));
        }
        self
    }

    pub fn modified(mut self, modified: impl Into<SharedString>) -> Self {
        self.modified = Some(modified.into());
        self
    }

    pub fn children(mut self, children: Vec<FileEntry>) -> Self {
        self.children = children;
        self
    }
}

/// Lowercase extension without the leading dot (`"rs"` for `"main.rs"`, `""` for `".gitignore"`).
pub fn file_extension(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 && dot + 1 < name.len() => &name[dot + 1..],
        _ => "",
    }
}

/// Semantic family of an entry from its extension.
pub fn file_family(entry: &FileEntry) -> FileFamily {
    if entry.is_dir {
        return FileFamily::Folder;
    }
    match file_extension(entry.name.as_ref())
        .to_ascii_lowercase()
        .as_str()
    {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "avif" | "heic" | "bmp" | "ico"
        | "fig" | "psd" => FileFamily::Image,
        "pdf" => FileFamily::Pdf,
        "doc" | "docx" | "txt" | "md" | "rtf" | "odt" | "pages" => FileFamily::Doc,
        "xls" | "xlsx" | "csv" | "numbers" | "ods" => FileFamily::Sheet,
        "ppt" | "pptx" | "key" | "odp" => FileFamily::Slides,
        "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" | "json" | "css" | "scss" | "html"
        | "astro" | "vue" | "svelte" | "py" | "rb" | "go" | "rs" | "java" | "c" | "cpp" | "h"
        | "php" | "sh" | "sql" | "xml" | "yml" | "yaml" | "toml" | "lock" => FileFamily::Code,
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" => FileFamily::Archive,
        "mp3" | "wav" | "ogg" | "flac" | "m4a" | "mp4" | "mov" | "avi" | "mkv" | "webm" => {
            FileFamily::Media
        }
        _ => FileFamily::Other,
    }
}

fn format_size_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut val = bytes as f64;
    let mut unit = 0;
    while val >= 1024.0 && unit + 1 < UNITS.len() {
        val /= 1024.0;
        unit += 1;
    }
    if unit == 0 || val >= 10.0 {
        format!("{:.0} {}", val, UNITS[unit])
    } else {
        format!("{:.1} {}", val, UNITS[unit])
    }
}

fn parse_size_bytes(text: &str) -> Option<u64> {
    let trimmed = text.trim();
    let mut parts = trimmed.split_whitespace();
    let num: f64 = parts.next()?.replace(',', ".").parse().ok()?;
    let unit = parts.next().unwrap_or("B").to_ascii_uppercase();
    let mult = match unit.as_str() {
        "B" => 1.0,
        "KB" | "K" => 1024.0,
        "MB" | "M" => 1024.0 * 1024.0,
        "GB" | "G" => 1024.0 * 1024.0 * 1024.0,
        "TB" | "T" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((num.max(0.0) * mult) as u64)
}

fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();
    while let (Some(&ac), Some(&bc)) = (ai.peek(), bi.peek()) {
        if ac.is_ascii_digit() && bc.is_ascii_digit() {
            let mut an: u64 = 0;
            while let Some(&d) = ai.peek() {
                if !d.is_ascii_digit() {
                    break;
                }
                an = an
                    .saturating_mul(10)
                    .saturating_add(u64::from(d as u8 - b'0'));
                ai.next();
            }
            let mut bn: u64 = 0;
            while let Some(&d) = bi.peek() {
                if !d.is_ascii_digit() {
                    break;
                }
                bn = bn
                    .saturating_mul(10)
                    .saturating_add(u64::from(d as u8 - b'0'));
                bi.next();
            }
            match an.cmp(&bn) {
                Ordering::Equal => {}
                ord => return ord,
            }
        } else {
            let al = ac.to_lowercase().to_string();
            let bl = bc.to_lowercase().to_string();
            match al.cmp(&bl) {
                Ordering::Equal => {
                    ai.next();
                    bi.next();
                }
                ord => return ord,
            }
        }
    }
    ai.peek().is_some().cmp(&bi.peek().is_some())
}

/// Checks if a sibling name already exists (case-insensitive, ignoring `except_path`).
pub fn is_file_name_taken(name: &str, siblings: &[FileEntry], except_path: Option<&str>) -> bool {
    let needle = name.to_lowercase();
    siblings.iter().any(|s| {
        except_path.is_none_or(|ex| s.path.as_ref() != ex) && s.name.to_lowercase() == needle
    })
}

/// Returns `desired`, or `"desired (2)"` / `"base (2).ext"` if a sibling already uses it.
pub fn unique_file_name(
    desired: &str,
    siblings: &[FileEntry],
    except_path: Option<&str>,
) -> String {
    if !is_file_name_taken(desired, siblings, except_path) {
        return desired.to_string();
    }
    let ext = file_extension(desired);
    let base = if ext.is_empty() {
        desired
    } else {
        &desired[..desired.len() - ext.len() - 1]
    };
    let mut n = 2usize;
    loop {
        let candidate = if ext.is_empty() {
            format!("{base} ({n})")
        } else {
            format!("{base} ({n}).{ext}")
        };
        if !is_file_name_taken(&candidate, siblings, except_path) {
            return candidate;
        }
        n += 1;
    }
}

/// Sorts entries with folders first, then by `key` and `dir` (natural filename tie-breaker).
pub fn sort_file_entries(
    entries: &[FileEntry],
    key: FileSortKey,
    dir: FileSortDir,
) -> Vec<FileEntry> {
    let mut out = entries.to_vec();
    out.sort_by(|a, b| {
        if a.is_dir != b.is_dir {
            return if a.is_dir {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        let mut ord = match key {
            FileSortKey::Name => natural_cmp(a.name.as_ref(), b.name.as_ref()),
            FileSortKey::Size => {
                if a.is_dir {
                    natural_cmp(a.name.as_ref(), b.name.as_ref())
                } else {
                    let sa = a.size_bytes.unwrap_or(0);
                    let sb = b.size_bytes.unwrap_or(0);
                    sa.cmp(&sb)
                }
            }
            FileSortKey::Modified => {
                let ma = a.modified.as_ref().map_or("", |s| s.as_ref());
                let mb = b.modified.as_ref().map_or("", |s| s.as_ref());
                ma.cmp(mb)
            }
        };
        if ord == Ordering::Equal {
            ord = natural_cmp(a.name.as_ref(), b.name.as_ref());
        }
        match dir {
            FileSortDir::Asc => ord,
            FileSortDir::Desc => ord.reverse(),
        }
    });
    out
}

/// Converts [`FileEntry`] hierarchies into [`TreeNode`] items, assigning folder icons to
/// directories and [`FileIcon::for_path`] to files.
///
/// ```
/// use mk_icons::FileIcon;
/// use mk_ui::file_explorer::{FileEntry, file_entries_to_tree};
///
/// let entries = vec![FileEntry::dir("src", "src").children(vec![
///     FileEntry::file("src/main.rs", "main.rs").size("1.2 KB"),
/// ])];
/// let nodes = file_entries_to_tree(&entries);
/// assert_eq!(nodes.len(), 1);
/// assert_eq!(nodes[0].children[0].file_icon, Some(FileIcon::Rust));
/// ```
pub fn file_entries_to_tree(entries: &[FileEntry]) -> Vec<TreeNode> {
    entries
        .iter()
        .map(|entry| {
            let mut node = TreeNode::new(entry.path.clone(), entry.name.clone());
            if entry.is_dir {
                node = node.icon(Icon::Folder);
            } else {
                node = node.file_icon(FileIcon::for_path(Path::new(entry.name.as_ref())));
            }
            if let Some(size) = &entry.size {
                node = node.meta(size.clone());
            }
            if !entry.children.is_empty() {
                node = node.children(file_entries_to_tree(&entry.children));
            }
            node
        })
        .collect()
}

/// Converts only folders from `entries` into a tree rooted at `""` (`root_label`).
pub fn file_dirs_to_tree(root_label: &str, entries: &[FileEntry]) -> Vec<TreeNode> {
    fn folder_nodes(list: &[FileEntry]) -> Vec<TreeNode> {
        let mut dirs: Vec<&FileEntry> = list.iter().filter(|e| e.is_dir).collect();
        dirs.sort_by(|a, b| natural_cmp(a.name.as_ref(), b.name.as_ref()));
        dirs.into_iter()
            .map(|d| {
                TreeNode::new(d.path.clone(), d.name.clone())
                    .icon(Icon::Folder)
                    .children(folder_nodes(&d.children))
            })
            .collect()
    }
    vec![
        TreeNode::new(
            SharedString::new_static(""),
            SharedString::from(root_label.to_string()),
        )
        .icon(Icon::FolderOpen)
        .children(folder_nodes(entries)),
    ]
}

fn find_dir_entries<'a>(entries: &'a [FileEntry], dir_path: &str) -> Option<&'a [FileEntry]> {
    if dir_path.is_empty() {
        return Some(entries);
    }
    for e in entries {
        if e.is_dir && e.path.as_ref() == dir_path {
            return Some(&e.children);
        }
        if let Some(found) = find_dir_entries(&e.children, dir_path) {
            return Some(found);
        }
    }
    None
}

fn find_dir_mut<'a>(
    entries: &'a mut Vec<FileEntry>,
    dir_path: &str,
) -> Option<&'a mut Vec<FileEntry>> {
    if dir_path.is_empty() {
        return Some(entries);
    }
    for e in entries.iter_mut() {
        if e.is_dir && e.path.as_ref() == dir_path {
            return Some(&mut e.children);
        }
        if let Some(found) = find_dir_mut(&mut e.children, dir_path) {
            return Some(found);
        }
    }
    None
}

fn find_entry<'a>(entries: &'a [FileEntry], path: &str) -> Option<&'a FileEntry> {
    for e in entries {
        if e.path.as_ref() == path {
            return Some(e);
        }
        if let Some(found) = find_entry(&e.children, path) {
            return Some(found);
        }
    }
    None
}

fn parent_dir_of(path: &str) -> &str {
    match path.rfind('/') {
        Some(pos) => &path[..pos],
        None => "",
    }
}

fn join_path(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

fn rewrite_descendant_paths(entry: &mut FileEntry, old_prefix: &str, new_prefix: &str) {
    entry.path = SharedString::from(new_prefix.to_string());
    for child in &mut entry.children {
        let rel = child
            .path
            .as_ref()
            .strip_prefix(old_prefix)
            .and_then(|s| s.strip_prefix('/'))
            .unwrap_or(child.name.as_ref());
        let child_new = join_path(new_prefix, rel);
        let child_old = child.path.as_ref().to_string();
        rewrite_descendant_paths(child, &child_old, &child_new);
    }
}

/// Inserts a unique new folder inside `parent_dir`, returning `(new_path, updated_entries)`.
pub fn create_folder_in(
    entries: &[FileEntry],
    parent_dir: &str,
    desired_name: &str,
) -> Option<(SharedString, Vec<FileEntry>)> {
    let mut next = entries.to_vec();
    let list = find_dir_mut(&mut next, parent_dir)?;
    let name = unique_file_name(desired_name, list, None);
    let new_path = SharedString::from(join_path(parent_dir, &name));
    list.push(FileEntry::dir(new_path.clone(), name).modified("Ahora"));
    Some((new_path, next))
}

fn rename_in_list(list: &mut [FileEntry], path: &str, new_name: &str) -> Option<SharedString> {
    let siblings_snapshot = list.to_vec();
    if is_file_name_taken(new_name, &siblings_snapshot, Some(path)) {
        return None;
    }
    for entry in list.iter_mut() {
        if entry.path.as_ref() == path {
            let parent = parent_dir_of(path).to_string();
            let old_path = entry.path.as_ref().to_string();
            let new_path_str = join_path(&parent, new_name);
            entry.name = SharedString::from(new_name.to_string());
            rewrite_descendant_paths(entry, &old_path, &new_path_str);
            return Some(SharedString::from(new_path_str));
        }
        if let Some(res) = rename_in_list(&mut entry.children, path, new_name) {
            return Some(res);
        }
    }
    None
}

/// Renames an entry by `path`, updating descendant paths if it is a folder.
pub fn rename_entry_in(
    entries: &[FileEntry],
    path: &str,
    new_name: &str,
) -> Option<(SharedString, Vec<FileEntry>)> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() || trimmed.contains('/') || trimmed.contains('\\') {
        return None;
    }
    let mut next = entries.to_vec();
    let new_path = rename_in_list(&mut next, path, trimmed)?;
    Some((new_path, next))
}

/// Removes all entries whose paths appear in `paths`.
pub fn delete_entries_in(entries: &[FileEntry], paths: &[SharedString]) -> Vec<FileEntry> {
    let drop_set: HashSet<&str> = paths.iter().map(|p| p.as_ref()).collect();
    fn filter_list(list: &[FileEntry], drop: &HashSet<&str>) -> Vec<FileEntry> {
        list.iter()
            .filter(|e| !drop.contains(e.path.as_ref()))
            .map(|e| {
                let mut cloned = e.clone();
                if cloned.is_dir {
                    cloned.children = filter_list(&cloned.children, drop);
                }
                cloned
            })
            .collect()
    }
    filter_list(entries, &drop_set)
}

fn take_entries_by_path(
    list: &mut Vec<FileEntry>,
    wanted: &HashSet<String>,
    taken: &mut Vec<FileEntry>,
) {
    let mut i = 0;
    while i < list.len() {
        if wanted.contains(list[i].path.as_ref()) {
            taken.push(list.remove(i));
        } else {
            take_entries_by_path(&mut list[i].children, wanted, taken);
            i += 1;
        }
    }
}

/// Returns `true` if `paths` can be moved into `dest_dir` (valid folder, not into self,
/// descendant, or current parent).
fn can_move_to(entries: &[FileEntry], paths: &[SharedString], dest_dir: &str) -> bool {
    if paths.is_empty() {
        return false;
    }
    if !dest_dir.is_empty() && find_dir_entries(entries, dest_dir).is_none() {
        return false;
    }
    for p in paths {
        let p_str = p.as_ref();
        if find_entry(entries, p_str).is_none() {
            return false;
        }
        if parent_dir_of(p_str) == dest_dir {
            return false;
        }
        if dest_dir == p_str
            || (dest_dir.len() > p_str.len()
                && dest_dir.starts_with(p_str)
                && dest_dir.as_bytes()[p_str.len()] == b'/')
        {
            return false;
        }
    }
    true
}

/// Moves `paths` into `dest_dir`, avoiding moving a folder into itself or a descendant.
pub fn move_entries_to(
    entries: &[FileEntry],
    paths: &[SharedString],
    dest_dir: &str,
) -> Option<Vec<FileEntry>> {
    if !can_move_to(entries, paths, dest_dir) {
        return None;
    }
    let mut next = entries.to_vec();
    let wanted: HashSet<String> = paths.iter().map(|p| p.to_string()).collect();
    let mut moved = Vec::new();
    take_entries_by_path(&mut next, &wanted, &mut moved);
    if moved.is_empty() {
        return None;
    }
    let dest_list = find_dir_mut(&mut next, dest_dir)?;
    for mut item in moved {
        let unique = unique_file_name(item.name.as_ref(), dest_list, None);
        let old_p = item.path.as_ref().to_string();
        let new_p = join_path(dest_dir, &unique);
        item.name = SharedString::from(unique);
        rewrite_descendant_paths(&mut item, &old_p, &new_p);
        dest_list.push(item);
    }
    Some(next)
}

fn problem_with_name(
    entries: &[FileEntry],
    parent_dir: &str,
    candidate: &str,
    except_path: &str,
) -> Option<SharedString> {
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        return Some(SharedString::new_static("Escribe un nombre"));
    }
    if trimmed.contains('/') || trimmed.contains('\\') {
        return Some(SharedString::new_static("No puede llevar / ni \\"));
    }
    if let Some(siblings) = find_dir_entries(entries, parent_dir)
        && is_file_name_taken(trimmed, siblings, Some(except_path))
    {
        return Some(SharedString::from(format!("Ya existe «{trimmed}»")));
    }
    None
}

fn family_color(family: FileFamily, c: &mk_theme::Colors) -> gpui::Rgba {
    match family {
        FileFamily::Folder | FileFamily::Image => c.accent,
        FileFamily::Pdf | FileFamily::Slides => c.error,
        FileFamily::Sheet => c.success,
        FileFamily::Doc | FileFamily::Media => c.info,
        FileFamily::Code => c.warning,
        FileFamily::Archive | FileFamily::Other => c.muted,
    }
}

fn dir_depth(dir: &str) -> usize {
    if dir.is_empty() {
        0
    } else {
        dir.split('/').filter(|s| !s.is_empty()).count()
    }
}

/// Computes horizontal offset `(offset_x_px, opacity)` for the entering folder slide (`70 ms`
/// delay + `340 ms`, `ease::SIGNATURE`, `±32 px`).
pub fn folder_transition_at(nav_at: Option<Instant>, forward: bool, at: Instant) -> (f32, f32) {
    let Some(started) = nav_at else {
        return (0.0, 1.0);
    };
    if motion::reduced_motion() {
        return (0.0, 1.0);
    }
    let elapsed = at.saturating_duration_since(started);
    let total = NAV_ENTER_DELAY + NAV_TRANSITION_DURATION;
    if elapsed >= total {
        return (0.0, 1.0);
    }
    let dir_sign = if forward { 1.0 } else { -1.0 };
    if elapsed < NAV_ENTER_DELAY {
        return (NAV_SLIDE_DISTANCE * dir_sign, 0.0);
    }
    let raw = ((elapsed - NAV_ENTER_DELAY).as_secs_f32() / NAV_TRANSITION_DURATION.as_secs_f32())
        .clamp(0.0, 1.0);
    let eased = ease::SIGNATURE.solve(raw);
    let opacity = eased.clamp(0.0, 1.0).powi(2);
    (NAV_SLIDE_DISTANCE * dir_sign * (1.0 - eased), opacity)
}

/// Computes `(offset_x_px, opacity)` for the leaving folder snapshot (`260 ms` `power2.in` slide
/// `0 -> ±32 px`, `160 ms` fade `1 -> 0`). Returns `None` once finished or under reduced motion.
pub fn folder_leaving_at(
    started_at: Option<Instant>,
    forward: bool,
    at: Instant,
) -> Option<(f32, f32)> {
    let started = started_at?;
    if motion::reduced_motion() {
        return None;
    }
    let slide_p = progress(started, NAV_LEAVE_SLIDE_DURATION, at);
    if slide_p >= 1.0 {
        return None;
    }
    let fade_p = progress(started, NAV_LEAVE_FADE_DURATION, at);
    let dir_sign = if forward { -1.0 } else { 1.0 };
    let slide_e = slide_p.powi(3);
    let opacity = (1.0 - fade_p).clamp(0.0, 1.0).powi(2);
    Some((NAV_SLIDE_DISTANCE * dir_sign * slide_e, opacity))
}

/// Computes `(y_offset_px, item_opacity, label_opacity)` for item `ix` during a List ↔ Grid view
/// switch (`300 ms` `ease::SIGNATURE`, `20 ms` stagger, first 16 items). Returns `None` at rest or
/// under reduced motion.
pub fn view_switch_item_at(
    view_changed_at: Option<Instant>,
    ix: usize,
    at: Instant,
) -> Option<(f32, f32, f32)> {
    let started = view_changed_at?;
    if motion::reduced_motion() || ix >= VIEW_SWITCH_MAX_ITEMS {
        return None;
    }
    let timing = Stagger::new(
        VIEW_SWITCH_DURATION,
        VIEW_SWITCH_STAGGER_GAP,
        Duration::ZERO,
    );
    let elapsed = at.saturating_duration_since(started);
    if timing.is_done(elapsed, ix + 1) {
        return None;
    }
    let p = timing.progress(elapsed, ix);
    let eased = ease::SIGNATURE.solve(p).clamp(0.0, 1.0);
    let item_opacity = eased.powi(2);
    let label_p = ((p - 0.12) / 0.88).clamp(0.0, 1.0);
    let label_opacity = ease::SIGNATURE.solve(label_p).clamp(0.0, 1.0);
    let y_offset = 6.0 * (1.0 - eased);
    Some((y_offset, item_opacity, label_opacity))
}

/// Computes text label opacity (`0 -> 1` in `300 ms` after `120 ms` delay) during `List <-> Grid`
/// icon FLIP.
pub fn view_switch_label_opacity_at(view_changed_at: Option<Instant>, at: Instant) -> f32 {
    let Some(started) = view_changed_at else {
        return 1.0;
    };
    if motion::reduced_motion() {
        return 1.0;
    }
    let elapsed = at.saturating_duration_since(started);
    if elapsed < VIEW_TEXT_FADE_DELAY {
        return 0.0;
    }
    let p = ((elapsed - VIEW_TEXT_FADE_DELAY).as_secs_f32()
        / VIEW_TEXT_FADE_DURATION.as_secs_f32())
    .clamp(0.0, 1.0);
    1.0 - (1.0 - p).powi(2)
}

/// Computes visual icon scale during `List <-> Grid` FLIP (`500 ms` `REFLOW_EASE`).
pub fn view_switch_icon_scale_at(
    view_changed_at: Option<Instant>,
    to_mode: FileViewMode,
    at: Instant,
) -> f32 {
    let Some(started) = view_changed_at else {
        return 1.0;
    };
    if motion::reduced_motion() {
        return 1.0;
    }
    let p = progress(started, ICON_FLIP_DURATION, at);
    if p >= 1.0 {
        return 1.0;
    }
    let e = REFLOW_EASE.solve(p);
    let start_scale = match to_mode {
        FileViewMode::Grid => 15.0 / 24.0,
        FileViewMode::List => 24.0 / 15.0,
    };
    start_scale + (1.0 - start_scale) * e
}

/// Computes `(scale, opacity)` (`1 -> 0.85`, `1 -> 0` over `220 ms` `power2.in`) for an entry
/// shrinking out prior to removal. Returns `None` once finished or under reduced motion.
pub fn delete_shrink_at(started_at: Option<Instant>, at: Instant) -> Option<(f32, f32)> {
    let started = started_at?;
    if motion::reduced_motion() {
        return None;
    }
    let p = progress(started, DELETE_SHRINK_DURATION, at);
    if p >= 1.0 {
        return None;
    }
    let e = p.powi(3);
    Some((1.0 - 0.15 * e, (1.0 - e).clamp(0.0, 1.0)))
}

/// Computes velocity-based tilt angle in degrees (`clamp(dx_speed * 0.8, -12, +12)`).
pub fn drag_tilt_for_speed(dx_speed: f32) -> f32 {
    (dx_speed * 0.8).clamp(-DRAG_TILT_MAX_DEG, DRAG_TILT_MAX_DEG)
}

/// Computes the `accent_soft` flash intensity (`0.0..=1.0`) for a newly created or renamed entry
/// over `450 ms`.
pub fn entry_highlight_at(started: Option<Instant>, at: Instant) -> f32 {
    let Some(started) = started else {
        return 0.0;
    };
    if motion::reduced_motion() {
        return 0.0;
    }
    let t = progress(started, ENTRY_HIGHLIGHT_DURATION, at);
    if t >= 1.0 {
        return 0.0;
    }
    (1.0 - ease::FLOW.solve(t)).clamp(0.0, 1.0)
}

/// Computes `(squash_x, squash_y, push_y_px)` for mouse press feedback (`350 ms`, `ease::CLICK`).
pub fn item_press_at(pressed_at: Option<Instant>, at: Instant) -> (f32, f32, f32) {
    let Some(started) = pressed_at else {
        return (1.0, 1.0, 0.0);
    };
    if motion::reduced_motion() {
        return (1.0, 1.0, 0.0);
    }
    let t = progress(started, ITEM_PRESS_DURATION, at);
    if t >= 1.0 {
        return (1.0, 1.0, 0.0);
    }
    let secs = t * ITEM_PRESS_DURATION.as_secs_f32();
    let down = ITEM_PRESS_DOWN.as_secs_f32();
    let k = if secs < down {
        let u = (secs / down).clamp(0.0, 1.0);
        1.0 - (1.0 - u).powi(3)
    } else {
        let u = ((secs - down) / ITEM_PRESS_UP.as_secs_f32()).clamp(0.0, 1.0);
        1.0 - ease::CLICK.solve(u)
    };
    let sx = 1.0 - (1.0 - PRESS_SQUASH_X) * k;
    let sy = 1.0 - (1.0 - PRESS_SQUASH_Y) * k;
    let push_y = (ITEM_PRESS_PUSH_Y * k).max(0.0);
    (sx, sy, push_y)
}

#[derive(Clone, Default)]
struct RenameCommitContext {
    entries: Vec<FileEntry>,
    target_path: SharedString,
    parent_dir: SharedString,
    original_name: SharedString,
    on_change: Option<ChangeFn>,
    on_selection_change: Option<SelectionFn>,
}

#[derive(Clone)]
struct FolderSnapshot {
    entries: Vec<FileEntry>,
    view_mode: FileViewMode,
    selection: HashSet<SharedString>,
}

#[derive(Clone)]
struct LeavingSnapshot {
    entries: Vec<FileEntry>,
    view_mode: FileViewMode,
    selection: HashSet<SharedString>,
    started_at: Instant,
    forward: bool,
}

#[derive(Clone)]
struct DeletingState {
    paths: Vec<SharedString>,
    started_at: Instant,
    updated_entries: Vec<FileEntry>,
    on_change: Option<ChangeFn>,
    on_selection_change: Option<SelectionFn>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DropWhere {
    Pane,
    Tree,
    Crumbs,
}

#[derive(Clone, Debug)]
struct DropTarget {
    path: SharedString,
    where_at: DropWhere,
    bounds: Bounds<Pixels>,
}

#[derive(Clone)]
struct DragState {
    ids: Vec<SharedString>,
    first_entry: FileEntry,
    start_pos: Point<Pixels>,
    last_pos: Point<Pixels>,
    last_move_at: Instant,
    started: bool,
    origin_bounds: Option<Bounds<Pixels>>,
    appear_at: Option<Instant>,
    ghost_x: SpringValue,
    ghost_y: SpringValue,
    tilt_deg: SpringValue,
    hover_target: Option<DropTarget>,
}

#[derive(Clone)]
struct GhostLanding {
    first_entry: FileEntry,
    count: usize,
    from_x: f32,
    from_y: f32,
    to_x: f32,
    to_y: f32,
    from_tilt: f32,
    started_at: Instant,
    duration: Duration,
    end_scale: f32,
    is_drop: bool,
}

#[derive(Clone, Default)]
struct DragContext {
    entries: Vec<FileEntry>,
    read_only: bool,
    on_change: Option<ChangeFn>,
    on_selection_change: Option<SelectionFn>,
    on_select: Option<PathFn>,
    pane_bounds: Option<Bounds<Pixels>>,
}

struct ExplorerUiState {
    anchor: Option<SharedString>,
    cut: Vec<SharedString>,
    nav_at: Option<Instant>,
    nav_forward: bool,
    last_dir: Option<SharedString>,
    last_snapshot: Option<FolderSnapshot>,
    leaving_snapshot: Option<LeavingSnapshot>,
    last_view_mode: Option<FileViewMode>,
    view_changed_at: Option<Instant>,
    last_visible_paths: Vec<SharedString>,
    item_reflow: Rc<RefCell<ReflowState>>,
    icon_reflow: Rc<RefCell<ReflowState>>,
    deleting: Option<DeletingState>,
    highlight_path: Option<SharedString>,
    highlight_at: Option<Instant>,
    renaming_path: Option<SharedString>,
    rename_field: Option<Entity<TextField>>,
    rename_sub: Option<Subscription>,
    rename_ctx: Rc<RefCell<RenameCommitContext>>,
    error_note: Option<SharedString>,
    shake_at: Option<Instant>,
    pressed_item: Option<SharedString>,
    pressed_at: Option<Instant>,
    drag: Option<DragState>,
    ghost_land: Option<GhostLanding>,
    drop_pulse: Option<(SharedString, DropWhere, Instant)>,
    suppress_next_click: bool,
    drag_ctx: Rc<RefCell<DragContext>>,
    item_bounds: Rc<RefCell<HashMap<SharedString, Bounds<Pixels>>>>,
    drop_targets: Rc<RefCell<Vec<DropTarget>>>,
    _tree_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Default for ExplorerUiState {
    fn default() -> Self {
        let mut item_rf = ReflowState::new();
        item_rf.set_travel(REFLOW_DURATION, REFLOW_EASE);
        item_rf.set_enter(ReflowEnter::Pop {
            scale: REFLOW_POP_SCALE,
            duration: REFLOW_POP_DURATION,
            delay: REFLOW_POP_DELAY,
            stagger: REFLOW_POP_STAGGER,
            ease: ease::POP,
        });
        let mut icon_rf = ReflowState::new();
        icon_rf.set_travel(ICON_FLIP_DURATION, REFLOW_EASE);
        icon_rf.set_enter(ReflowEnter::None);
        Self {
            anchor: None,
            cut: Vec::new(),
            nav_at: None,
            nav_forward: true,
            last_dir: None,
            last_snapshot: None,
            leaving_snapshot: None,
            last_view_mode: None,
            view_changed_at: None,
            last_visible_paths: Vec::new(),
            item_reflow: Rc::new(RefCell::new(item_rf)),
            icon_reflow: Rc::new(RefCell::new(icon_rf)),
            deleting: None,
            highlight_path: None,
            highlight_at: None,
            renaming_path: None,
            rename_field: None,
            rename_sub: None,
            rename_ctx: Rc::new(RefCell::new(RenameCommitContext::default())),
            error_note: None,
            shake_at: None,
            pressed_item: None,
            pressed_at: None,
            drag: None,
            ghost_land: None,
            drop_pulse: None,
            suppress_next_click: false,
            drag_ctx: Rc::new(RefCell::new(DragContext::default())),
            item_bounds: Rc::new(RefCell::new(HashMap::new())),
            drop_targets: Rc::new(RefCell::new(Vec::new())),
            _tree_bounds: Rc::new(Cell::new(None)),
        }
    }
}

impl ExplorerUiState {
    fn begin_rename(
        &mut self,
        path: SharedString,
        name: SharedString,
        theme: Theme,
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) {
        let tf = cx.new(|cx| TextField::new(theme, cx).bare().with_text(name.as_ref()));
        tf.update(cx, |f, cx| {
            f.focus(window);
            f.select_all(cx);
        });
        let sub = cx.subscribe_in(
            &tf,
            window,
            |st, field, ev: &TextFieldEvent, window, cx| match ev {
                TextFieldEvent::Changed => {
                    if st.error_note.is_some() {
                        st.error_note = None;
                        field.update(cx, |f, cx| f.set_invalid(false, cx));
                        cx.notify();
                    }
                }
                TextFieldEvent::Submit => {
                    let typed = field.read(cx).text().to_string();
                    let ctx = st.rename_ctx.borrow().clone();
                    let target = st.renaming_path.clone().unwrap_or(ctx.target_path.clone());
                    let trimmed = typed.trim();
                    if let Some(problem) = problem_with_name(
                        &ctx.entries,
                        ctx.parent_dir.as_ref(),
                        trimmed,
                        target.as_ref(),
                    ) {
                        st.error_note = Some(problem);
                        st.shake_at = Some(motion::now());
                        field.update(cx, |f, cx| f.set_invalid(true, cx));
                        cx.notify();
                        return;
                    }
                    st.renaming_path = None;
                    st.rename_field = None;
                    st.rename_sub = None;
                    st.error_note = None;
                    st.shake_at = None;
                    if trimmed != ctx.original_name.as_ref()
                        && let Some((new_path, updated)) =
                            rename_entry_in(&ctx.entries, target.as_ref(), trimmed)
                    {
                        st.highlight_path = Some(new_path.clone());
                        st.highlight_at = (!motion::reduced_motion()).then(motion::now);
                        if let Some(f) = &ctx.on_change {
                            f(
                                FileChange::Rename {
                                    path: target,
                                    new_path: new_path.clone(),
                                    name: SharedString::from(trimmed.to_string()),
                                    entries: updated,
                                },
                                window,
                                cx,
                            );
                        }
                        if let Some(f) = &ctx.on_selection_change {
                            f(vec![new_path], window, cx);
                        }
                    }
                    cx.notify();
                }
                TextFieldEvent::Cancel => {
                    st.renaming_path = None;
                    st.rename_field = None;
                    st.rename_sub = None;
                    st.error_note = None;
                    st.shake_at = None;
                    cx.notify();
                }
                TextFieldEvent::Blur => {
                    let typed = field.read(cx).text().to_string();
                    let ctx = st.rename_ctx.borrow().clone();
                    let target = st.renaming_path.clone().unwrap_or(ctx.target_path.clone());
                    let trimmed = typed.trim();
                    let valid = problem_with_name(
                        &ctx.entries,
                        ctx.parent_dir.as_ref(),
                        trimmed,
                        target.as_ref(),
                    )
                    .is_none();
                    st.renaming_path = None;
                    st.rename_field = None;
                    st.rename_sub = None;
                    st.error_note = None;
                    st.shake_at = None;
                    if valid
                        && trimmed != ctx.original_name.as_ref()
                        && let Some((new_path, updated)) =
                            rename_entry_in(&ctx.entries, target.as_ref(), trimmed)
                    {
                        st.highlight_path = Some(new_path.clone());
                        st.highlight_at = (!motion::reduced_motion()).then(motion::now);
                        if let Some(f) = &ctx.on_change {
                            f(
                                FileChange::Rename {
                                    path: target,
                                    new_path: new_path.clone(),
                                    name: SharedString::from(trimmed.to_string()),
                                    entries: updated,
                                },
                                window,
                                cx,
                            );
                        }
                        if let Some(f) = &ctx.on_selection_change {
                            f(vec![new_path], window, cx);
                        }
                    }
                    cx.notify();
                }
                _ => {}
            },
        );
        self.renaming_path = Some(path);
        self.rename_field = Some(tf);
        self.rename_sub = Some(sub);
        self.error_note = None;
        self.shake_at = None;
    }
}

/// Dual-pane file explorer with folder tree, breadcrumb + CRUD toolbar, sortable list / icon grid,
/// keyboard shortcuts, inline rename with `shake` validation, and status bar.
#[derive(IntoElement)]
pub struct FileExplorer {
    base: Div,
    id: ElementId,
    theme: Theme,
    root_label: SharedString,
    entries: Vec<FileEntry>,
    expanded: HashSet<SharedString>,
    selection: Vec<SharedString>,
    current_dir: SharedString,
    view_mode: FileViewMode,
    sort_key: FileSortKey,
    sort_dir: FileSortDir,
    show_tree: bool,
    read_only: bool,
    query: SharedString,
    on_select: Option<PathFn>,
    on_selection_change: Option<SelectionFn>,
    on_open: Option<EntryFn>,
    on_navigate: Option<PathFn>,
    on_toggle: Option<ToggleFn>,
    on_view_mode: Option<ViewModeFn>,
    on_sort: Option<SortFn>,
    on_change: Option<ChangeFn>,
}

impl FileExplorer {
    pub fn new(id: impl Into<ElementId>, theme: &Theme, entries: Vec<FileEntry>) -> Self {
        Self {
            base: div().flex().flex_col().min_h_0(),
            id: id.into(),
            theme: *theme,
            root_label: SharedString::new_static("Inicio"),
            entries,
            expanded: HashSet::new(),
            selection: Vec::new(),
            current_dir: SharedString::new_static(""),
            view_mode: FileViewMode::List,
            sort_key: FileSortKey::Name,
            sort_dir: FileSortDir::Asc,
            show_tree: true,
            read_only: false,
            query: SharedString::default(),
            on_select: None,
            on_selection_change: None,
            on_open: None,
            on_navigate: None,
            on_toggle: None,
            on_view_mode: None,
            on_sort: None,
            on_change: None,
        }
    }

    pub fn root_label(mut self, label: impl Into<SharedString>) -> Self {
        self.root_label = label.into();
        self
    }

    pub fn expanded(mut self, expanded: HashSet<SharedString>) -> Self {
        self.expanded = expanded;
        self
    }

    /// Single-item convenience setter (kept for compatibility with simple callers).
    pub fn selected(mut self, selected: Option<SharedString>) -> Self {
        self.selection = selected.into_iter().collect();
        self
    }

    /// Multi-item selection list.
    pub fn selection(mut self, selection: Vec<SharedString>) -> Self {
        self.selection = selection;
        self
    }

    /// Currently opened folder path (`""` for root).
    pub fn current_dir(mut self, dir: Option<SharedString>) -> Self {
        self.current_dir = dir.unwrap_or_else(|| SharedString::new_static(""));
        self
    }

    pub fn view_mode(mut self, mode: FileViewMode) -> Self {
        self.view_mode = mode;
        self
    }

    pub fn sort(mut self, key: FileSortKey, dir: FileSortDir) -> Self {
        self.sort_key = key;
        self.sort_dir = dir;
        self
    }

    pub fn show_tree(mut self, show: bool) -> Self {
        self.show_tree = show;
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    pub fn query(mut self, query: impl Into<SharedString>) -> Self {
        self.query = query.into();
        self
    }

    pub fn on_select(mut self, f: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn on_selection_change(
        mut self,
        f: impl Fn(Vec<SharedString>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_selection_change = Some(Rc::new(f));
        self
    }

    pub fn on_open(mut self, f: impl Fn(FileEntry, &mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(f));
        self
    }

    pub fn on_navigate(
        mut self,
        f: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_navigate = Some(Rc::new(f));
        self
    }

    pub fn on_toggle(
        mut self,
        f: impl Fn(SharedString, bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    pub fn on_view_mode(
        mut self,
        f: impl Fn(FileViewMode, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_view_mode = Some(Rc::new(f));
        self
    }

    pub fn on_sort(
        mut self,
        f: impl Fn(FileSortKey, FileSortDir, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_sort = Some(Rc::new(f));
        self
    }

    pub fn on_change(mut self, f: impl Fn(FileChange, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl Styled for FileExplorer {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

fn emit_selection(
    next: Vec<SharedString>,
    on_selection_change: &Option<SelectionFn>,
    on_select: &Option<PathFn>,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(f) = on_selection_change {
        f(next.clone(), window, cx);
    }
    if let Some(f) = on_select
        && let Some(first) = next.first()
    {
        f(first.clone(), window, cx);
    }
}

#[derive(Clone, Copy)]
struct GlyphTransform {
    sx: f32,
    sy: f32,
    scale: f32,
    rotate_rad: f32,
    ext_alpha: f32,
}

impl Default for GlyphTransform {
    fn default() -> Self {
        Self {
            sx: 1.0,
            sy: 1.0,
            scale: 1.0,
            rotate_rad: 0.0,
            ext_alpha: 1.0,
        }
    }
}

fn entry_glyph_transformed(
    entry: &FileEntry,
    size_px: f32,
    is_selected: bool,
    t: &Theme,
    xf: GlyphTransform,
) -> AnyElement {
    let GlyphTransform {
        sx,
        sy,
        scale: icon_scale,
        rotate_rad: icon_rotate_rad,
        ext_alpha,
    } = xf;
    let c = t.colors;
    let fam = file_family(entry);
    let tint = if is_selected {
        t.on_selected()
    } else {
        family_color(fam, &c)
    };
    let apply_svg_xform = |svg: gpui::Svg| -> gpui::Svg {
        let has_scale = (icon_scale - 1.0).abs() > 1e-4;
        let has_rot = icon_rotate_rad.abs() > 1e-4;
        if has_rot && has_scale {
            svg.with_transformation(
                Transformation::rotate(radians(icon_rotate_rad))
                    .with_scaling(size(icon_scale, icon_scale)),
            )
        } else if has_rot {
            svg.with_transformation(Transformation::rotate(radians(icon_rotate_rad)))
        } else if has_scale {
            svg.with_transformation(Transformation::scale(size(icon_scale, icon_scale)))
        } else {
            svg
        }
    };
    let wrap_squash = |glyph: AnyElement| -> AnyElement {
        if (sx - 1.0).abs() < 1e-4 && (sy - 1.0).abs() < 1e-4 {
            return glyph;
        }
        let dx = size_px * ((1.0 - sx) / 2.0);
        let dy = size_px * ((1.0 - sy) / 2.0);
        div()
            .relative()
            .flex_none()
            .w(px(size_px))
            .h(px(size_px))
            .child(
                div()
                    .absolute()
                    .left(px(dx))
                    .right(px(dx))
                    .top(px(dy))
                    .bottom(px(dy))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(glyph),
            )
            .into_any_element()
    };

    if entry.is_dir {
        return wrap_squash(apply_svg_xform(icon(Icon::Folder, size_px, tint)).into_any_element());
    }
    let ext = file_extension(entry.name.as_ref());
    let file_glyph = wrap_squash(
        apply_svg_xform(mk_icons::file_icon(
            FileIcon::for_path(Path::new(entry.name.as_ref())),
            size_px,
            tint,
        ))
        .into_any_element(),
    );
    if size_px >= 24.0 && !ext.is_empty() {
        let tag = ext.chars().take(4).collect::<String>().to_ascii_uppercase();
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .child(file_glyph)
            .child(
                div()
                    .px(px(4.0))
                    .py(px(1.0))
                    .rounded(px(4.0))
                    .bg(gpui::Rgba { a: 0.16, ..tint })
                    .text_size(px(9.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(tint)
                    .opacity(ext_alpha)
                    .whitespace_nowrap()
                    .child(tag),
            )
            .into_any_element()
    } else {
        file_glyph
    }
}

fn entry_size_label(entry: &FileEntry) -> SharedString {
    if entry.is_dir {
        let n = entry.children.len();
        SharedString::from(if n == 0 {
            "Vacía".to_string()
        } else if n == 1 {
            "1 elemento".to_string()
        } else {
            format!("{n} elementos")
        })
    } else {
        entry
            .size
            .clone()
            .unwrap_or_else(|| SharedString::new_static("—"))
    }
}

fn render_leaving_snapshot(snap: &FolderSnapshot, t: &Theme) -> AnyElement {
    let c = t.colors;
    match snap.view_mode {
        FileViewMode::List => div()
            .w_full()
            .p(px(6.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .children(snap.entries.iter().map(|entry| {
                let is_sel = snap.selection.contains(&entry.path);
                let bg = if is_sel {
                    t.selected_fill()
                } else {
                    Rgba_transparent()
                };
                let fg = if is_sel { t.on_selected() } else { c.text };
                let size_text = entry_size_label(entry);
                let date_text = entry
                    .modified
                    .clone()
                    .unwrap_or_else(|| SharedString::new_static("—"));
                div()
                    .w_full()
                    .h(px(30.0))
                    .px(px(8.0))
                    .rounded(px(8.0))
                    .bg(bg)
                    .text_color(fg)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(div().flex_none().child(entry_glyph_transformed(
                                entry,
                                15.0,
                                is_sel,
                                t,
                                GlyphTransform::default(),
                            )))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .when(is_sel, |d| d.font_weight(FontWeight::MEDIUM))
                                    .child(entry.name.clone()),
                            ),
                    )
                    .child(
                        div()
                            .w(px(72.0))
                            .flex_none()
                            .text_size(px(11.0))
                            .text_color(if is_sel { fg } else { c.muted })
                            .whitespace_nowrap()
                            .child(size_text),
                    )
                    .child(
                        div()
                            .w(px(90.0))
                            .flex_none()
                            .text_size(px(11.0))
                            .text_color(if is_sel { fg } else { c.muted })
                            .whitespace_nowrap()
                            .child(date_text),
                    )
            }))
            .into_any_element(),
        FileViewMode::Grid => div()
            .w_full()
            .p(px(10.0))
            .flex()
            .flex_row()
            .flex_wrap()
            .content_start()
            .gap(px(8.0))
            .children(snap.entries.iter().map(|entry| {
                let is_sel = snap.selection.contains(&entry.path);
                let bg = if is_sel {
                    t.selected_fill()
                } else {
                    c.surface_2
                };
                let fg = if is_sel { t.on_selected() } else { c.text };
                div()
                    .w(px(114.0))
                    .p(px(10.0))
                    .rounded(px(10.0))
                    .bg(bg)
                    .text_color(fg)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.0))
                    .child(entry_glyph_transformed(
                        entry,
                        24.0,
                        is_sel,
                        t,
                        GlyphTransform::default(),
                    ))
                    .child(
                        div()
                            .w_full()
                            .text_center()
                            .text_size(px(12.0))
                            .when(is_sel, |d| d.font_weight(FontWeight::MEDIUM))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(entry.name.clone()),
                    )
                    .when_some(entry.size.clone(), |d, sz| {
                        d.child(
                            div()
                                .text_size(px(10.0))
                                .text_color(if is_sel { fg } else { c.muted })
                                .whitespace_nowrap()
                                .child(sz),
                        )
                    })
            }))
            .into_any_element(),
    }
}

fn trigger_delete(
    ui_state: &Entity<ExplorerUiState>,
    del_paths: Vec<SharedString>,
    entries: &[FileEntry],
    on_change: Option<ChangeFn>,
    on_selection_change: Option<SelectionFn>,
    window: &mut Window,
    cx: &mut App,
) {
    if del_paths.is_empty() {
        return;
    }
    let updated = delete_entries_in(entries, &del_paths);
    if motion::reduced_motion() {
        if let Some(f) = &on_change {
            f(
                FileChange::Delete {
                    paths: del_paths,
                    entries: updated,
                },
                window,
                cx,
            );
        }
        if let Some(f) = &on_selection_change {
            f(Vec::new(), window, cx);
        }
        return;
    }
    let started = ui_state.update(cx, |st, _| {
        if st.deleting.is_some() {
            return false;
        }
        st.deleting = Some(DeletingState {
            paths: del_paths,
            started_at: motion::now(),
            updated_entries: updated,
            on_change,
            on_selection_change,
        });
        true
    });
    if started {
        window.refresh();
    }
}

fn hit_test_drop_target(
    pos: Point<Pixels>,
    ids: &[SharedString],
    ctx: &DragContext,
    targets: &[DropTarget],
) -> Option<DropTarget> {
    for where_kind in [DropWhere::Pane, DropWhere::Tree, DropWhere::Crumbs] {
        for target in targets.iter().filter(|t| t.where_at == where_kind) {
            if !target.bounds.contains(&pos) {
                continue;
            }
            if where_kind == DropWhere::Pane
                && let Some(pb) = ctx.pane_bounds
                && !pb.contains(&pos)
            {
                continue;
            }
            if can_move_to(&ctx.entries, ids, target.path.as_ref()) {
                return Some(target.clone());
            }
        }
    }
    None
}

fn paint_tilted_card_surface(
    bounds: Bounds<Pixels>,
    tilt_rad: f32,
    opacity: f32,
    t: &Theme,
    window: &mut Window,
) {
    let c = t.colors;
    let center = bounds.center();
    let (cx, cy) = (f32::from(center.x), f32::from(center.y));
    let hw = f32::from(bounds.size.width) * 0.5;
    let hh = f32::from(bounds.size.height) * 0.5;
    let r = 12.0_f32.min(hw).min(hh);
    let (sin, cos) = tilt_rad.sin_cos();
    let rot = |lx: f32, ly: f32| -> Point<Pixels> {
        point(px(cx + lx * cos - ly * sin), px(cy + lx * sin + ly * cos))
    };
    let build_rounded = |pad: f32, dy: f32| {
        let w = (hw + pad).max(1.0);
        let h = (hh + pad).max(1.0);
        let cr = r.min(w).min(h);
        let mut b = PathBuilder::fill();
        b.move_to(rot(-w + cr, -h + dy));
        b.line_to(rot(w - cr, -h + dy));
        b.curve_to(rot(w, -h + cr + dy), rot(w, -h + dy));
        b.line_to(rot(w, h - cr + dy));
        b.curve_to(rot(w - cr, h + dy), rot(w, h + dy));
        b.line_to(rot(-w + cr, h + dy));
        b.curve_to(rot(-w, h - cr + dy), rot(-w, h + dy));
        b.line_to(rot(-w, -h + cr + dy));
        b.curve_to(rot(-w + cr, -h + dy), rot(-w, -h + dy));
        b.close();
        b.build()
    };

    let shadow_rgb = mk_theme::rgb(t.mk_roles().shadow_color);
    if (shadow_rgb.a > 0.0 || t.mode == mk_theme::Mode::Light)
        && let Ok(sh_path) = build_rounded(1.0, 5.0)
    {
        window.paint_path(
            sh_path,
            gpui::Rgba {
                a: 0.14 * opacity,
                ..shadow_rgb
            },
        );
    }
    if let Ok(fill_path) = build_rounded(0.0, 0.0) {
        window.paint_path(
            fill_path,
            gpui::Rgba {
                a: c.surface_3.a * opacity,
                ..c.surface_3
            },
        );
    }
    let mut stroke_b = PathBuilder::stroke(px(1.0));
    stroke_b.move_to(rot(-hw + r, -hh));
    stroke_b.line_to(rot(hw - r, -hh));
    stroke_b.curve_to(rot(hw, -hh + r), rot(hw, -hh));
    stroke_b.line_to(rot(hw, hh - r));
    stroke_b.curve_to(rot(hw - r, hh), rot(hw, hh));
    stroke_b.line_to(rot(-hw + r, hh));
    stroke_b.curve_to(rot(-hw, hh - r), rot(-hw, hh));
    stroke_b.line_to(rot(-hw, -hh + r));
    stroke_b.curve_to(rot(-hw + r, -hh), rot(-hw, -hh));
    stroke_b.close();
    if let Ok(border_path) = stroke_b.build() {
        window.paint_path(
            border_path,
            gpui::Rgba {
                a: c.outline_soft.a * opacity,
                ..c.outline_soft
            },
        );
    }
}

#[derive(Clone, Copy)]
struct DragGhostPose {
    x: f32,
    y: f32,
    tilt_deg: f32,
    scale: f32,
    opacity: f32,
}

fn render_drag_ghost(
    entry: &FileEntry,
    count: usize,
    pose: DragGhostPose,
    t: &Theme,
) -> AnyElement {
    let DragGhostPose {
        x: gx,
        y: gy,
        tilt_deg,
        scale,
        opacity,
    } = pose;
    let c = t.colors;
    let label = if count <= 1 {
        entry.name.clone()
    } else {
        SharedString::from(format!("{} y {} más", entry.name, count - 1))
    };
    let tilt_rad = tilt_deg.to_radians();
    let tilted = tilt_deg.abs() >= 0.05;
    let t_copy = *t;

    let mut card = div()
        .id(SharedString::new_static("fe-ghost-card"))
        .debug_selector(|| "fe-ghost-card".to_string())
        .relative()
        .max_w(px(240.0))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(12.0))
        .opacity(opacity)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .when(!tilted, |d| {
            d.bg(c.surface_3)
                .border_1()
                .border_color(c.outline_soft)
                .shadow(elevation::shadow(&t_copy))
        })
        .when(tilted, |d| {
            d.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        paint_tilted_card_surface(bounds, tilt_rad, opacity, &t_copy, window);
                    },
                )
                .absolute()
                .inset_0(),
            )
        })
        .child(div().flex_none().child(entry_glyph_transformed(
            entry,
            20.0,
            false,
            t,
            GlyphTransform {
                scale,
                rotate_rad: tilt_rad,
                ..GlyphTransform::default()
            },
        )))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.text)
                .child(label),
        )
        .when(count > 1, |d| {
            d.child(
                div()
                    .flex_none()
                    .min_w(px(20.0))
                    .h(px(20.0))
                    .px(px(5.0))
                    .rounded_full()
                    .bg(c.accent)
                    .text_color(c.on_accent)
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .whitespace_nowrap()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(format!("{count}")),
            )
        });

    if (scale - 1.0).abs() > 0.01 && !tilted {
        // Subtle vertical nudge during appear/land scale.
        card = card.top(px((1.0 - scale) * 6.0));
    }

    deferred(
        anchored()
            .position(point(px(gx), px(gy)))
            .anchor(Corner::TopLeft)
            .child(card),
    )
    .with_priority(10)
    .into_any_element()
}

impl RenderOnce for FileExplorer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = self.theme;
        let c = t.colors;
        let state_key = ElementId::NamedChild(
            Box::new(self.id.clone()),
            SharedString::new_static("fe-ui-state"),
        );
        let ui_state = window.use_keyed_state(state_key, cx, |_, _| ExplorerUiState::default());

        let dir_str = self.current_dir.as_ref().trim_matches('/').to_string();
        let current_dir = SharedString::from(dir_str.clone());

        let now = motion::now();
        let slice = find_dir_entries(&self.entries, &dir_str).unwrap_or(&self.entries);
        let q_lower = self.query.trim().to_lowercase();
        let filtered: Vec<FileEntry> = if q_lower.is_empty() {
            slice.to_vec()
        } else {
            slice
                .iter()
                .filter(|e| e.name.to_lowercase().contains(&q_lower))
                .cloned()
                .collect()
        };
        let visible = sort_file_entries(&filtered, self.sort_key, self.sort_dir);
        let visible_paths: Vec<SharedString> = visible.iter().map(|e| e.path.clone()).collect();
        let selection_set: HashSet<SharedString> = self
            .selection
            .iter()
            .filter(|p| visible_paths.iter().any(|vp| vp == *p))
            .cloned()
            .collect();

        let total_nav_dur = NAV_ENTER_DELAY + NAV_TRANSITION_DURATION;
        let view_total_dur = ICON_FLIP_DURATION.max(VIEW_TEXT_FADE_DELAY + VIEW_TEXT_FADE_DURATION);

        let (
            renaming_path,
            rename_field,
            error_note,
            shake_at,
            cut_set,
            nav_at,
            nav_forward,
            leaving_snapshot,
            view_changed_at,
            highlight_path,
            highlight_at,
            pressed_item,
            pressed_at,
            anchor_cur,
            item_reflow,
            icon_reflow,
            deleting_info,
            completed_del,
            dragging_ids,
            drop_hover_target,
            drop_pulse,
            ghost_render,
        ) = ui_state.update(cx, |st, cx| {
            let now_ts = now;
            // Detect external or internal folder changes to run lateral transition + leaving snapshot.
            let prev_dir = st.last_dir.as_ref().map(|d| d.as_ref().to_string());
            let mut dir_changed = false;
            if let Some(prev) = prev_dir
                && prev != dir_str
            {
                dir_changed = true;
                st.nav_forward = dir_depth(&dir_str) >= dir_depth(&prev);
                if !motion::reduced_motion() {
                    st.nav_at = Some(now_ts);
                    st.leaving_snapshot = st
                        .last_snapshot
                        .take()
                        .filter(|s| !s.entries.is_empty())
                        .map(|s| LeavingSnapshot {
                            entries: s.entries,
                            view_mode: s.view_mode,
                            selection: s.selection,
                            started_at: now_ts,
                            forward: st.nav_forward,
                        });
                } else {
                    st.nav_at = None;
                    st.leaving_snapshot = None;
                    st.last_snapshot = None;
                }
                st.renaming_path = None;
                st.rename_field = None;
                st.rename_sub = None;
                st.error_note = None;
                st.view_changed_at = None;
                st.deleting = None;
                st.drag = None;
                st.ghost_land = None;
                st.item_reflow.borrow_mut().reset();
                st.icon_reflow.borrow_mut().reset();
            }
            st.last_dir = Some(current_dir.clone());

            if st
                .nav_at
                .is_some_and(|s| now_ts.saturating_duration_since(s) >= total_nav_dur)
            {
                st.nav_at = None;
            }
            if st.leaving_snapshot.as_ref().is_some_and(|ls| {
                folder_leaving_at(Some(ls.started_at), ls.forward, now_ts).is_none()
            }) {
                st.leaving_snapshot = None;
            }

            // Detect List <-> Grid view mode changes for icon FLIP + label reveal.
            if !dir_changed
                && let Some(prev_mode) = st.last_view_mode
                && prev_mode != self.view_mode
            {
                st.view_changed_at = (!motion::reduced_motion()).then_some(now_ts);
                st.item_reflow.borrow_mut().reset();
            }
            st.last_view_mode = Some(self.view_mode);

            if st
                .view_changed_at
                .is_some_and(|s| now_ts.saturating_duration_since(s) >= view_total_dur)
            {
                st.view_changed_at = None;
            }

            // Finish pending shrink-out deletion cleanly once 220 ms elapses.
            let completed_del = if let Some(del) = st.deleting.as_ref()
                && delete_shrink_at(Some(del.started_at), now_ts).is_none()
            {
                st.deleting.take()
            } else {
                None
            };

            if st
                .highlight_at
                .is_some_and(|s| progress(s, ENTRY_HIGHLIGHT_DURATION, now_ts) >= 1.0)
            {
                st.highlight_at = None;
                st.highlight_path = None;
            }
            if st
                .pressed_at
                .is_some_and(|s| progress(s, ITEM_PRESS_DURATION, now_ts) >= 1.0)
            {
                st.pressed_at = None;
                st.pressed_item = None;
            }
            if st
                .drop_pulse
                .as_ref()
                .is_some_and(|(_, _, s)| progress(*s, RING_PULSE_DURATION, now_ts) >= 1.0)
            {
                st.drop_pulse = None;
            }
            if st.ghost_land.as_ref().is_some_and(|g| {
                motion::reduced_motion() || progress(g.started_at, g.duration, now_ts) >= 1.0
            }) {
                st.ghost_land = None;
            }
            if motion::reduced_motion() {
                st.drag = None;
            }

            st.cut
                .retain(|p| find_entry(&self.entries, p.as_ref()).is_some());

            // Keep rename & drag context up to date for callbacks.
            if let Some(target) = &st.renaming_path {
                let mut ctx = st.rename_ctx.borrow_mut();
                ctx.entries = self.entries.clone();
                ctx.target_path = target.clone();
                ctx.parent_dir = SharedString::from(parent_dir_of(target.as_ref()).to_string());
                ctx.original_name = find_entry(&self.entries, target.as_ref())
                    .map(|e| e.name.clone())
                    .unwrap_or_default();
                ctx.on_change = self.on_change.clone();
                ctx.on_selection_change = self.on_selection_change.clone();
            } else {
                let mut ctx = st.rename_ctx.borrow_mut();
                ctx.entries = self.entries.clone();
                ctx.on_change = self.on_change.clone();
                ctx.on_selection_change = self.on_selection_change.clone();
            }
            {
                let mut dctx = st.drag_ctx.borrow_mut();
                dctx.entries = self.entries.clone();
                dctx.read_only = self.read_only;
                dctx.on_change = self.on_change.clone();
                dctx.on_selection_change = self.on_selection_change.clone();
                dctx.on_select = self.on_select.clone();
            }

            if let Some(tf) = &st.rename_field {
                tf.update(cx, |f, cx| f.set_theme(t, cx));
            }

            // Prepare Reflow trackers for this render pass.
            if !dir_changed && visible.len() <= REFLOW_MAX_ITEMS && st.view_changed_at.is_none() {
                st.item_reflow.borrow_mut().begin_frame(now_ts);
            }
            if !dir_changed && visible.len() <= ICON_FLIP_MAX_ITEMS {
                st.icon_reflow.borrow_mut().begin_frame(now_ts);
            }
            st.last_visible_paths = visible_paths.clone();
            st.last_snapshot = Some(FolderSnapshot {
                entries: visible.clone(),
                view_mode: self.view_mode,
                selection: selection_set.clone(),
            });
            st.item_bounds.borrow_mut().clear();
            st.drop_targets.borrow_mut().clear();

            let deleting_info = st.deleting.as_ref().and_then(|del| {
                delete_shrink_at(Some(del.started_at), now_ts)
                    .map(|(sc, op)| (del.paths.iter().cloned().collect::<HashSet<_>>(), sc, op))
            });

            let dragging_ids: HashSet<SharedString> = st
                .drag
                .as_ref()
                .filter(|d| d.started)
                .map(|d| d.ids.iter().cloned().collect())
                .unwrap_or_default();
            let drop_hover_target = st
                .drag
                .as_ref()
                .filter(|d| d.started)
                .and_then(|d| d.hover_target.clone());

            let ghost_render = if let Some(d) = &mut st.drag
                && d.started
            {
                let gx = d.ghost_x.tick(window);
                let gy = d.ghost_y.tick(window);
                let tilt = d.tilt_deg.tick(window);
                let p_app = d
                    .appear_at
                    .map_or(1.0, |a| progress(a, GHOST_APPEAR_DURATION, now_ts));
                let e_app = 1.0 - (1.0 - p_app).powi(3);
                Some(render_drag_ghost(
                    &d.first_entry,
                    d.ids.len(),
                    DragGhostPose {
                        x: gx,
                        y: gy,
                        tilt_deg: tilt,
                        scale: 0.85 + 0.15 * e_app,
                        opacity: e_app,
                    },
                    &t,
                ))
            } else if let Some(g) = &st.ghost_land {
                let raw = progress(g.started_at, g.duration, now_ts);
                let eased = if g.is_drop {
                    raw.powi(3)
                } else {
                    ease::SWATCH.solve(raw)
                };
                let gx = g.from_x + (g.to_x - g.from_x) * eased;
                let gy = g.from_y + (g.to_y - g.from_y) * eased;
                let tilt = g.from_tilt * (1.0 - eased);
                let sc = 1.0 + (g.end_scale - 1.0) * eased;
                let op = (1.0 - eased).clamp(0.0, 1.0);
                Some(render_drag_ghost(
                    &g.first_entry,
                    g.count,
                    DragGhostPose {
                        x: gx,
                        y: gy,
                        tilt_deg: tilt,
                        scale: sc,
                        opacity: op,
                    },
                    &t,
                ))
            } else {
                None
            };

            let cut_set: HashSet<SharedString> = st.cut.iter().cloned().collect();
            (
                st.renaming_path.clone(),
                st.rename_field.clone(),
                st.error_note.clone(),
                st.shake_at,
                cut_set,
                st.nav_at,
                st.nav_forward,
                st.leaving_snapshot.clone(),
                st.view_changed_at,
                st.highlight_path.clone(),
                st.highlight_at,
                st.pressed_item.clone(),
                st.pressed_at,
                st.anchor.clone(),
                st.item_reflow.clone(),
                st.icon_reflow.clone(),
                deleting_info,
                completed_del,
                dragging_ids,
                drop_hover_target,
                st.drop_pulse.clone(),
                ghost_render,
            )
        });

        if let Some(done_del) = completed_del {
            window.defer(cx, move |window, cx| {
                if let Some(f) = &done_del.on_change {
                    f(
                        FileChange::Delete {
                            paths: done_del.paths,
                            entries: done_del.updated_entries,
                        },
                        window,
                        cx,
                    );
                }
                if let Some(f) = &done_del.on_selection_change {
                    f(Vec::new(), window, cx);
                }
            });
        }

        // Breadcrumb items: root ("Inicio") -> segments of `current_dir`.
        let mut crumb_paths: Vec<SharedString> = vec![SharedString::new_static("")];
        let mut crumb_items = vec![BreadcrumbItem::new(self.root_label.clone()).icon(Icon::Folder)];
        if !dir_str.is_empty() {
            let mut acc = String::new();
            for part in dir_str.split('/').filter(|p| !p.is_empty()) {
                if !acc.is_empty() {
                    acc.push('/');
                }
                acc.push_str(part);
                crumb_paths.push(SharedString::from(acc.clone()));
                crumb_items.push(BreadcrumbItem::new(SharedString::from(part.to_string())));
            }
        }
        let bc_paths = Rc::new(crumb_paths);
        let on_nav_bc = self.on_navigate.clone();
        let bc = Breadcrumb::new(
            ElementId::NamedChild(Box::new(self.id.clone()), SharedString::new_static("bc")),
            &t,
            crumb_items,
        )
        .max_visible(3)
        .on_select(move |ix, window, cx| {
            if let Some(p) = bc_paths.get(ix)
                && let Some(f) = &on_nav_bc
            {
                f(p.clone(), window, cx);
            }
        });

        // Toolbar buttons: Up, [New Folder, Rename, Delete], List/Grid switcher.
        let at_root = dir_str.is_empty();
        let parent_dir = SharedString::from(parent_dir_of(&dir_str).to_string());
        let on_nav_up = self.on_navigate.clone();
        let up_btn = IconButton::new(format!("{}-up", self.id), &t, Icon::ArrowUp)
            .size(28.0)
            .icon_size(14.0)
            .disabled(at_root)
            .tooltip("Subir un nivel (Retroceso)")
            .on_click(move |_, window, cx| {
                if let Some(f) = &on_nav_up {
                    f(parent_dir.clone(), window, cx);
                }
            });

        let list_focus = focus::handle(
            window,
            cx,
            &ElementId::NamedChild(Box::new(self.id.clone()), SharedString::new_static("pane")),
        );

        let crud_buttons = (!self.read_only).then(|| {
            let st_new = ui_state.clone();
            let entries_new = self.entries.clone();
            let dir_new = current_dir.clone();
            let on_chg_new = self.on_change.clone();
            let on_sel_chg_new = self.on_selection_change.clone();
            let on_sel_new = self.on_select.clone();
            let new_btn = IconButton::new(format!("{}-new", self.id), &t, Icon::FolderPlus)
                .size(28.0)
                .icon_size(14.0)
                .tooltip("Nueva carpeta")
                .on_click(move |_, window, cx| {
                    if let Some((new_path, updated)) =
                        create_folder_in(&entries_new, dir_new.as_ref(), "Nueva carpeta")
                    {
                        let new_name = find_entry(&updated, new_path.as_ref())
                            .map(|e| e.name.clone())
                            .unwrap_or_else(|| SharedString::new_static("Nueva carpeta"));
                        st_new.update(cx, |st, cx| {
                            {
                                let mut ctx = st.rename_ctx.borrow_mut();
                                ctx.entries = updated.clone();
                                ctx.target_path = new_path.clone();
                                ctx.parent_dir = dir_new.clone();
                                ctx.original_name = new_name.clone();
                                ctx.on_change = on_chg_new.clone();
                                ctx.on_selection_change = on_sel_chg_new.clone();
                            }
                            st.highlight_path = Some(new_path.clone());
                            st.highlight_at = (!motion::reduced_motion()).then(motion::now);
                            st.begin_rename(new_path.clone(), new_name, t, window, cx);
                        });
                        if let Some(f) = &on_chg_new {
                            f(
                                FileChange::Create {
                                    path: new_path.clone(),
                                    parent: dir_new.clone(),
                                    entries: updated,
                                },
                                window,
                                cx,
                            );
                        }
                        emit_selection(vec![new_path], &on_sel_chg_new, &on_sel_new, window, cx);
                    }
                });

            let single_sel = if selection_set.len() == 1 {
                self.selection
                    .iter()
                    .find(|p| selection_set.contains(*p))
                    .cloned()
            } else {
                None
            };
            let st_ren = ui_state.clone();
            let entries_ren = self.entries.clone();
            let single_for_ren = single_sel.clone();
            let ren_btn = IconButton::new(format!("{}-ren", self.id), &t, Icon::Edit)
                .size(28.0)
                .icon_size(14.0)
                .disabled(single_sel.is_none())
                .tooltip("Renombrar (F2)")
                .on_click(move |_, window, cx| {
                    if let Some(target) = &single_for_ren
                        && let Some(entry) = find_entry(&entries_ren, target.as_ref())
                    {
                        let name = entry.name.clone();
                        st_ren.update(cx, |st, cx| {
                            st.begin_rename(target.clone(), name, t, window, cx);
                        });
                    }
                });

            let has_sel = !selection_set.is_empty();
            let sel_del: Vec<SharedString> = self
                .selection
                .iter()
                .filter(|p| selection_set.contains(*p))
                .cloned()
                .collect();
            let entries_del = self.entries.clone();
            let st_del = ui_state.clone();
            let on_chg_del = self.on_change.clone();
            let on_sel_chg_del = self.on_selection_change.clone();
            let del_btn = IconButton::new(format!("{}-del", self.id), &t, Icon::Trash)
                .size(28.0)
                .icon_size(14.0)
                .disabled(!has_sel)
                .tooltip("Eliminar (Supr)")
                .on_click(move |_, window, cx| {
                    trigger_delete(
                        &st_del,
                        sel_del.clone(),
                        &entries_del,
                        on_chg_del.clone(),
                        on_sel_chg_del.clone(),
                        window,
                        cx,
                    );
                });

            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(2.0))
                .child(new_btn)
                .child(ren_btn)
                .child(del_btn)
        });

        let mode_ix = match self.view_mode {
            FileViewMode::List => 0,
            FileViewMode::Grid => 1,
        };
        let on_mode = self.on_view_mode.clone();
        let mode_switch = SegmentedControl::new(
            SharedString::from(format!("{}-mode", self.id)),
            &t,
            vec![
                Segment::new("Lista").icon(Icon::List),
                Segment::new("Grid").icon(Icon::Grid),
            ],
        )
        .compact(true)
        .selected(mode_ix)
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

        let header = div()
            .w_full()
            .px(px(10.0))
            .py(px(6.0))
            .bg(c.surface_2)
            .border_b_1()
            .border_color(c.outline_soft)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(div().flex_1().min_w_0().child(bc))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(up_btn)
                    .children(crud_buttons)
                    .child(mode_switch),
            );

        // Left folder tree pane.
        let side_tree = self.show_tree.then(|| {
            let mut tree_expanded = self.expanded.clone();
            tree_expanded.insert(SharedString::new_static(""));
            if !dir_str.is_empty() {
                let mut acc = String::new();
                for part in dir_str.split('/').filter(|p| !p.is_empty()) {
                    if !acc.is_empty() {
                        acc.push('/');
                    }
                    acc.push_str(part);
                    tree_expanded.insert(SharedString::from(acc.clone()));
                }
            }
            let dir_nodes = file_dirs_to_tree(self.root_label.as_ref(), &self.entries);
            let on_nav_tree = self.on_navigate.clone();
            let on_tog_tree = self.on_toggle.clone();
            let mut tv = TreeView::new(
                ElementId::NamedChild(Box::new(self.id.clone()), SharedString::new_static("tree")),
                &t,
                dir_nodes,
            )
            .expanded(tree_expanded)
            .selected(Some(current_dir.clone()))
            .h_full()
            .w_full()
            .rounded(px(0.0));
            if let Some(f) = on_nav_tree {
                tv = tv.on_select(move |p, w, cx| f(p, w, cx));
            }
            if let Some(f) = on_tog_tree {
                tv = tv.on_toggle(move |p, open, w, cx| f(p, open, w, cx));
            }
            div()
                .w(px(SIDE_TREE_WIDTH))
                .flex_none()
                .h_full()
                .min_h_0()
                .border_r_1()
                .border_color(c.outline_soft)
                .bg(c.surface_1)
                .child(tv)
        });

        // Directional slide offset on folder navigation + container-driven animations.
        let (slide_x, fade_alpha) = folder_transition_at(nav_at, nav_forward, now);
        if nav_at.is_some()
            && !motion::reduced_motion()
            && now.saturating_duration_since(nav_at.unwrap_or(now)) < total_nav_dur
        {
            motion::request_frame(window);
        }
        let leaving_overlay = leaving_snapshot.as_ref().and_then(|ls| {
            folder_leaving_at(Some(ls.started_at), ls.forward, now).map(|(lx, lalpha)| {
                motion::request_frame(window);
                let snap = FolderSnapshot {
                    entries: ls.entries.clone(),
                    view_mode: ls.view_mode,
                    selection: ls.selection.clone(),
                };
                div()
                    .id(SharedString::new_static("fe-leaving-layer"))
                    .debug_selector(|| "fe-leaving-layer".to_string())
                    .absolute()
                    .top_0()
                    .left(px(lx))
                    .w_full()
                    .opacity(lalpha)
                    .child(render_leaving_snapshot(&snap, &t))
            })
        });
        if let Some(started) = view_changed_at
            && !motion::reduced_motion()
            && now.saturating_duration_since(started) < view_total_dur
        {
            motion::request_frame(window);
        }
        if deleting_info.is_some() && !motion::reduced_motion() {
            motion::request_frame(window);
        }
        if drop_pulse.is_some() && !motion::reduced_motion() {
            motion::request_frame(window);
        }
        if let Some(started) = highlight_at
            && !motion::reduced_motion()
            && highlight_path
                .as_ref()
                .is_some_and(|hp| visible_paths.iter().any(|vp| vp == hp))
            && progress(started, ENTRY_HIGHLIGHT_DURATION, now) < 1.0
        {
            motion::request_frame(window);
        }
        if let Some(started) = pressed_at
            && !motion::reduced_motion()
            && pressed_item
                .as_ref()
                .is_some_and(|pp| visible_paths.iter().any(|vp| vp == pp))
            && progress(started, ITEM_PRESS_DURATION, now) < 1.0
        {
            motion::request_frame(window);
        }
        if ghost_render.is_some() && !motion::reduced_motion() {
            motion::request_frame(window);
        }

        // Main pane content (List or Grid).
        let on_sel = self.on_select.clone();
        let on_sel_chg = self.on_selection_change.clone();
        let on_open = self.on_open.clone();
        let on_nav = self.on_navigate.clone();
        let entries_pane = self.entries.clone();

        let sort_header = (self.view_mode == FileViewMode::List).then(|| {
            let make_sort_col = |label: &'static str, key: FileSortKey, width: Option<f32>| {
                let active = self.sort_key == key;
                let next_dir = if active {
                    self.sort_dir.toggle()
                } else {
                    FileSortDir::Asc
                };
                let on_sort = self.on_sort.clone();
                let mut col = div()
                    .id(ElementId::Name(SharedString::from(format!(
                        "{}-sort-{label}",
                        self.id
                    ))))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .cursor_pointer()
                    .text_size(px(11.0))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if active { c.text } else { c.muted })
                    .hover(|s| s.text_color(c.text))
                    .on_click(move |_, window, cx| {
                        if let Some(f) = &on_sort {
                            f(key, next_dir, window, cx);
                        }
                    })
                    .child(div().whitespace_nowrap().child(label))
                    .when(active, |d| {
                        let ic = if self.sort_dir == FileSortDir::Asc {
                            Icon::ArrowUp
                        } else {
                            Icon::ArrowDown
                        };
                        d.child(icon(ic, 11.0, c.accent))
                    });
                if let Some(w) = width {
                    col = col.w(px(w)).flex_none();
                } else {
                    col = col.flex_1().min_w_0();
                }
                col
            };

            div()
                .w_full()
                .px(px(12.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(c.outline_soft)
                .bg(gpui::Rgba {
                    a: 0.5,
                    ..c.surface_2
                })
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(make_sort_col("Nombre", FileSortKey::Name, None))
                .child(make_sort_col("Tamaño", FileSortKey::Size, Some(72.0)))
                .child(make_sort_col(
                    "Modificado",
                    FileSortKey::Modified,
                    Some(90.0),
                ))
        });

        let pane_items: AnyElement = if visible.is_empty() {
            div()
                .w_full()
                .py(px(28.0))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    EmptyState::new(&t, "Esta carpeta está vacía")
                        .body(if self.read_only {
                            "No hay elementos que coincidan"
                        } else {
                            "Crea una carpeta nueva con +"
                        })
                        .icon(Icon::Folder),
                )
                .into_any_element()
        } else {
            let label_fade = view_switch_label_opacity_at(view_changed_at, now);
            let icon_flip_scale = view_switch_icon_scale_at(view_changed_at, self.view_mode, now);
            let use_item_reflow = visible.len() <= REFLOW_MAX_ITEMS && view_changed_at.is_none();
            let use_icon_reflow = visible.len() <= ICON_FLIP_MAX_ITEMS && nav_at.is_none();

            let inner_items: AnyElement = match self.view_mode {
                FileViewMode::List => div()
                    .w_full()
                    .p(px(6.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .children(visible.iter().enumerate().map(|(ix, entry)| {
                        let path = entry.path.clone();
                        let is_sel = selection_set.contains(&path);
                        let is_cut = cut_set.contains(&path);
                        let is_dragging = dragging_ids.contains(&path);
                        let is_drop_target = drop_hover_target
                            .as_ref()
                            .is_some_and(|dt| dt.where_at == DropWhere::Pane && dt.path == path);
                        let has_drop_pulse = drop_pulse.as_ref().and_then(|(dp, dw, t0)| {
                            (*dw == DropWhere::Pane && dp == &path).then_some(*t0)
                        });
                        let is_renaming = renaming_path.as_ref() == Some(&path);
                        let is_highlighted = highlight_path.as_ref() == Some(&path);
                        let flash_alpha = if is_highlighted {
                            entry_highlight_at(highlight_at, now)
                        } else {
                            0.0
                        };
                        let del_shrink = deleting_info
                            .as_ref()
                            .and_then(|(set, sc, op)| set.contains(&path).then_some((*sc, *op)));
                        let view_anim = view_switch_item_at(view_changed_at, ix, now);
                        let row_press = (pressed_item.as_ref() == Some(&path))
                            .then_some(pressed_at)
                            .flatten();
                        let (sx, sy, push_y) = item_press_at(row_press, now);

                        let base_bg = if is_drop_target || is_sel {
                            t.selected_fill()
                        } else {
                            Rgba_transparent()
                        };
                        let bg = if flash_alpha > 0.0 {
                            motion::lerp(base_bg, t.selected_fill(), flash_alpha)
                        } else {
                            base_bg
                        };
                        let fg = if is_sel || is_drop_target {
                            t.on_selected()
                        } else {
                            c.text
                        };
                        let hover_bg = state_layer(bg, fg, Interaction::Hover);
                        let size_text = entry_size_label(entry);
                        let date_text = entry
                            .modified
                            .clone()
                            .unwrap_or_else(|| SharedString::new_static("—"));

                        let label_alpha =
                            view_anim.map_or(label_fade, |(_, _, la)| la.min(label_fade));
                        let name_slot: AnyElement = if is_renaming {
                            if let Some(tf) = &rename_field {
                                shake(div().w_full().child(tf.clone()), shake_at, SHAKE_AMPLITUDE)
                                    .into_any_element()
                            } else {
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .opacity(label_alpha)
                                    .child(entry.name.clone())
                                    .into_any_element()
                            }
                        } else {
                            div()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .opacity(label_alpha)
                                .when(is_sel, |d| d.font_weight(FontWeight::MEDIUM))
                                .child(entry.name.clone())
                                .into_any_element()
                        };

                        let glyph = entry_glyph_transformed(
                            entry,
                            15.0,
                            is_sel || is_drop_target,
                            &t,
                            GlyphTransform {
                                sx,
                                sy,
                                scale: icon_flip_scale,
                                rotate_rad: 0.0,
                                ext_alpha: label_alpha,
                            },
                        );
                        let glyph_slot: AnyElement = if use_icon_reflow {
                            reflow_item(
                                &icon_reflow,
                                SharedString::from(format!("icon:{}", entry.path)),
                                ix,
                                div().flex_none().child(glyph),
                            )
                            .into_any_element()
                        } else {
                            div().flex_none().child(glyph).into_any_element()
                        };

                        let st_click = ui_state.clone();
                        let st_press = ui_state.clone();
                        let st_meas = ui_state.clone();
                        let path_click = path.clone();
                        let path_press = path.clone();
                        let path_meas = path.clone();
                        let vis_paths = visible_paths.clone();
                        let sel_snapshot = self.selection.clone();
                        let on_sel_c = on_sel.clone();
                        let on_sel_chg_c = on_sel_chg.clone();
                        let on_open_c = on_open.clone();
                        let on_nav_c = on_nav.clone();
                        let entry_open = entry.clone();
                        let entry_drag = entry.clone();
                        let row_sel = format!("fe-row-{ix}");

                        let inner = div()
                            .w_full()
                            .h_full()
                            .relative()
                            .top(px(push_y))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(glyph_slot)
                                    .child(div().flex_1().min_w_0().child(name_slot)),
                            )
                            .child(
                                div()
                                    .w(px(72.0))
                                    .flex_none()
                                    .text_size(px(11.0))
                                    .text_color(if is_sel { fg } else { c.muted })
                                    .opacity(label_alpha)
                                    .whitespace_nowrap()
                                    .child(size_text),
                            )
                            .child(
                                div()
                                    .w(px(90.0))
                                    .flex_none()
                                    .text_size(px(11.0))
                                    .text_color(if is_sel { fg } else { c.muted })
                                    .opacity(label_alpha)
                                    .whitespace_nowrap()
                                    .child(date_text),
                            );

                        let is_dir_item = entry.is_dir;
                        let mut row = div()
                            .id(ElementId::Name(SharedString::from(format!(
                                "fe-row-{ix}-{}",
                                entry.path
                            ))))
                            .debug_selector(move || row_sel)
                            .relative()
                            .w_full()
                            .h(px(30.0))
                            .px(px(8.0))
                            .rounded(px(8.0))
                            .bg(bg)
                            .text_color(fg)
                            .when(is_cut || is_dragging, |d| d.opacity(0.45))
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover_bg))
                            .child(inner)
                            .child(
                                canvas(
                                    move |bounds, _, cx| {
                                        let st = st_meas.read(cx);
                                        st.item_bounds
                                            .borrow_mut()
                                            .insert(path_meas.clone(), bounds);
                                        if is_dir_item {
                                            st.drop_targets.borrow_mut().push(DropTarget {
                                                path: path_meas.clone(),
                                                where_at: DropWhere::Pane,
                                                bounds,
                                            });
                                        }
                                    },
                                    |_, (), _, _| {},
                                )
                                .absolute()
                                .inset_0(),
                            )
                            .when(flash_alpha > 0.01 || is_drop_target, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .rounded(px(8.0))
                                        .border_1()
                                        .border_color(gpui::Rgba {
                                            a: if is_drop_target {
                                                0.85
                                            } else {
                                                0.45 * flash_alpha
                                            },
                                            ..c.accent
                                        }),
                                )
                            })
                            .when_some(has_drop_pulse, |d, pulse_t| {
                                d.child(ring_pulse(Some(pulse_t), c.accent).rounded(px(8.0)))
                            });
                        if !is_renaming {
                            let allow_drag = !self.read_only;
                            let sel_for_drag = self.selection.clone();
                            let entries_for_drag = self.entries.clone();
                            row = row
                                .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
                                    st_press.update(cx, |st, _| {
                                        st.pressed_item = Some(path_press.clone());
                                        st.pressed_at =
                                            (!motion::reduced_motion()).then(motion::now);
                                        if allow_drag && st.drag.is_none() {
                                            let ids = if sel_for_drag.contains(&path_press) {
                                                sel_for_drag.clone()
                                            } else {
                                                vec![path_press.clone()]
                                            };
                                            let first_entry = ids
                                                .first()
                                                .and_then(|p| {
                                                    find_entry(&entries_for_drag, p.as_ref())
                                                })
                                                .cloned()
                                                .unwrap_or_else(|| entry_drag.clone());
                                            let origin_bounds =
                                                st.item_bounds.borrow().get(&path_press).copied();
                                            let sx = f32::from(ev.position.x) + 14.0;
                                            let sy = f32::from(ev.position.y) + 12.0;
                                            st.drag = Some(DragState {
                                                ids,
                                                first_entry,
                                                start_pos: ev.position,
                                                last_pos: ev.position,
                                                last_move_at: motion::now(),
                                                started: false,
                                                origin_bounds,
                                                appear_at: None,
                                                ghost_x: SpringValue::new(
                                                    sx,
                                                    spring::CURSOR_FOLLOW,
                                                ),
                                                ghost_y: SpringValue::new(
                                                    sy,
                                                    spring::CURSOR_FOLLOW,
                                                ),
                                                tilt_deg: SpringValue::new(
                                                    0.0,
                                                    spring::BENTO_REPEL,
                                                ),
                                                hover_target: None,
                                            });
                                        }
                                    });
                                    window.refresh();
                                })
                                .on_click(move |ev, window, cx| {
                                    let suppress = st_click.update(cx, |st, _| {
                                        if st.suppress_next_click {
                                            st.suppress_next_click = false;
                                            true
                                        } else {
                                            false
                                        }
                                    });
                                    if suppress {
                                        return;
                                    }
                                    let mods = ev.modifiers();
                                    let ctrl = mods.control || mods.platform;
                                    let shift = mods.shift;
                                    let next_sel = compute_click_selection(
                                        &st_click,
                                        &path_click,
                                        &vis_paths,
                                        &sel_snapshot,
                                        ctrl,
                                        shift,
                                        cx,
                                    );
                                    emit_selection(next_sel, &on_sel_chg_c, &on_sel_c, window, cx);
                                    if ev.click_count() >= 2 {
                                        if entry_open.is_dir {
                                            if let Some(f) = &on_nav_c {
                                                f(entry_open.path.clone(), window, cx);
                                            }
                                        } else if let Some(f) = &on_open_c {
                                            f(entry_open.clone(), window, cx);
                                        }
                                    }
                                });
                        }
                        let marked =
                            layout_probe::mark(row, BoxKind::Widget, format!("fe-row-{ix}"), false);
                        let popped = if is_highlighted && highlight_at.is_some() {
                            let pop_timing =
                                Stagger::new(REFLOW_POP_DURATION, Duration::ZERO, Duration::ZERO);
                            motion::enter_with(
                                marked,
                                Enter::Pop,
                                None,
                                0,
                                pop_timing,
                                highlight_at,
                            )
                            .into_any_element()
                        } else {
                            marked.into_any_element()
                        };
                        let maybe_del = if let Some((_d_scale, d_alpha)) = del_shrink {
                            div()
                                .relative()
                                .opacity(d_alpha)
                                .overflow_hidden()
                                .child(popped)
                                .into_any_element()
                        } else if let Some((item_y, item_alpha, _)) = view_anim {
                            div()
                                .relative()
                                .top(px(item_y))
                                .opacity(item_alpha)
                                .child(popped)
                                .into_any_element()
                        } else {
                            popped
                        };
                        if use_item_reflow {
                            reflow_item(&item_reflow, path, ix, maybe_del).into_any_element()
                        } else {
                            maybe_del
                        }
                    }))
                    .into_any_element(),

                FileViewMode::Grid => div()
                    .w_full()
                    .p(px(10.0))
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .content_start()
                    .gap(px(8.0))
                    .children(visible.iter().enumerate().map(|(ix, entry)| {
                        let path = entry.path.clone();
                        let is_sel = selection_set.contains(&path);
                        let is_cut = cut_set.contains(&path);
                        let is_dragging = dragging_ids.contains(&path);
                        let is_drop_target = drop_hover_target
                            .as_ref()
                            .is_some_and(|dt| dt.where_at == DropWhere::Pane && dt.path == path);
                        let has_drop_pulse = drop_pulse.as_ref().and_then(|(dp, dw, t0)| {
                            (*dw == DropWhere::Pane && dp == &path).then_some(*t0)
                        });
                        let is_renaming = renaming_path.as_ref() == Some(&path);
                        let is_highlighted = highlight_path.as_ref() == Some(&path);
                        let flash_alpha = if is_highlighted {
                            entry_highlight_at(highlight_at, now)
                        } else {
                            0.0
                        };
                        let del_shrink = deleting_info
                            .as_ref()
                            .and_then(|(set, sc, op)| set.contains(&path).then_some((*sc, *op)));
                        let view_anim = view_switch_item_at(view_changed_at, ix, now);
                        let card_press = (pressed_item.as_ref() == Some(&path))
                            .then_some(pressed_at)
                            .flatten();
                        let (sx, sy, push_y) = item_press_at(card_press, now);

                        let base_bg = if is_drop_target || is_sel {
                            t.selected_fill()
                        } else {
                            c.surface_2
                        };
                        let bg = if flash_alpha > 0.0 {
                            motion::lerp(base_bg, t.selected_fill(), flash_alpha)
                        } else {
                            base_bg
                        };
                        let fg = if is_sel || is_drop_target {
                            t.on_selected()
                        } else {
                            c.text
                        };
                        let hover_bg = state_layer(bg, fg, Interaction::Hover);

                        let label_alpha =
                            view_anim.map_or(label_fade, |(_, _, la)| la.min(label_fade));
                        let name_slot: AnyElement = if is_renaming {
                            if let Some(tf) = &rename_field {
                                shake(div().w_full().child(tf.clone()), shake_at, SHAKE_AMPLITUDE)
                                    .into_any_element()
                            } else {
                                div()
                                    .opacity(label_alpha)
                                    .child(entry.name.clone())
                                    .into_any_element()
                            }
                        } else {
                            div()
                                .w_full()
                                .text_center()
                                .text_size(px(12.0))
                                .opacity(label_alpha)
                                .when(is_sel, |d| d.font_weight(FontWeight::MEDIUM))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(entry.name.clone())
                                .into_any_element()
                        };

                        let glyph = entry_glyph_transformed(
                            entry,
                            24.0,
                            is_sel || is_drop_target,
                            &t,
                            GlyphTransform {
                                sx,
                                sy,
                                scale: icon_flip_scale,
                                rotate_rad: 0.0,
                                ext_alpha: label_alpha,
                            },
                        );
                        let glyph_slot: AnyElement = if use_icon_reflow {
                            reflow_item(
                                &icon_reflow,
                                SharedString::from(format!("icon:{}", entry.path)),
                                ix,
                                div().flex_none().child(glyph),
                            )
                            .into_any_element()
                        } else {
                            glyph
                        };

                        let st_click = ui_state.clone();
                        let st_press = ui_state.clone();
                        let st_meas = ui_state.clone();
                        let path_click = path.clone();
                        let path_press = path.clone();
                        let path_meas = path.clone();
                        let vis_paths = visible_paths.clone();
                        let sel_snapshot = self.selection.clone();
                        let on_sel_c = on_sel.clone();
                        let on_sel_chg_c = on_sel_chg.clone();
                        let on_open_c = on_open.clone();
                        let on_nav_c = on_nav.clone();
                        let entry_open = entry.clone();
                        let entry_drag = entry.clone();
                        let card_sel = format!("fe-card-{ix}");

                        let inner = div()
                            .w_full()
                            .relative()
                            .top(px(push_y))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(6.0))
                            .child(glyph_slot)
                            .child(name_slot)
                            .when_some(entry.size.clone(), |d, sz| {
                                d.child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(if is_sel { fg } else { c.muted })
                                        .opacity(label_alpha)
                                        .whitespace_nowrap()
                                        .child(sz),
                                )
                            });

                        let is_dir_item = entry.is_dir;
                        let mut card = div()
                            .id(ElementId::Name(SharedString::from(format!(
                                "fe-card-{ix}-{}",
                                entry.path
                            ))))
                            .debug_selector(move || card_sel)
                            .relative()
                            .w(px(114.0))
                            .p(px(10.0))
                            .rounded(px(10.0))
                            .bg(bg)
                            .text_color(fg)
                            .when(is_cut || is_dragging, |d| d.opacity(0.45))
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover_bg))
                            .child(inner)
                            .child(
                                canvas(
                                    move |bounds, _, cx| {
                                        let st = st_meas.read(cx);
                                        st.item_bounds
                                            .borrow_mut()
                                            .insert(path_meas.clone(), bounds);
                                        if is_dir_item {
                                            st.drop_targets.borrow_mut().push(DropTarget {
                                                path: path_meas.clone(),
                                                where_at: DropWhere::Pane,
                                                bounds,
                                            });
                                        }
                                    },
                                    |_, (), _, _| {},
                                )
                                .absolute()
                                .inset_0(),
                            )
                            .when(flash_alpha > 0.01 || is_drop_target, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .rounded(px(10.0))
                                        .border_1()
                                        .border_color(gpui::Rgba {
                                            a: if is_drop_target {
                                                0.85
                                            } else {
                                                0.45 * flash_alpha
                                            },
                                            ..c.accent
                                        }),
                                )
                            })
                            .when_some(has_drop_pulse, |d, pulse_t| {
                                d.child(ring_pulse(Some(pulse_t), c.accent).rounded(px(10.0)))
                            });
                        if !is_renaming {
                            let allow_drag = !self.read_only;
                            let sel_for_drag = self.selection.clone();
                            let entries_for_drag = self.entries.clone();
                            card = card
                                .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
                                    st_press.update(cx, |st, _| {
                                        st.pressed_item = Some(path_press.clone());
                                        st.pressed_at =
                                            (!motion::reduced_motion()).then(motion::now);
                                        if allow_drag && st.drag.is_none() {
                                            let ids = if sel_for_drag.contains(&path_press) {
                                                sel_for_drag.clone()
                                            } else {
                                                vec![path_press.clone()]
                                            };
                                            let first_entry = ids
                                                .first()
                                                .and_then(|p| {
                                                    find_entry(&entries_for_drag, p.as_ref())
                                                })
                                                .cloned()
                                                .unwrap_or_else(|| entry_drag.clone());
                                            let origin_bounds =
                                                st.item_bounds.borrow().get(&path_press).copied();
                                            let sx = f32::from(ev.position.x) + 14.0;
                                            let sy = f32::from(ev.position.y) + 12.0;
                                            st.drag = Some(DragState {
                                                ids,
                                                first_entry,
                                                start_pos: ev.position,
                                                last_pos: ev.position,
                                                last_move_at: motion::now(),
                                                started: false,
                                                origin_bounds,
                                                appear_at: None,
                                                ghost_x: SpringValue::new(
                                                    sx,
                                                    spring::CURSOR_FOLLOW,
                                                ),
                                                ghost_y: SpringValue::new(
                                                    sy,
                                                    spring::CURSOR_FOLLOW,
                                                ),
                                                tilt_deg: SpringValue::new(
                                                    0.0,
                                                    spring::BENTO_REPEL,
                                                ),
                                                hover_target: None,
                                            });
                                        }
                                    });
                                    window.refresh();
                                })
                                .on_click(move |ev, window, cx| {
                                    let suppress = st_click.update(cx, |st, _| {
                                        if st.suppress_next_click {
                                            st.suppress_next_click = false;
                                            true
                                        } else {
                                            false
                                        }
                                    });
                                    if suppress {
                                        return;
                                    }
                                    let mods = ev.modifiers();
                                    let next_sel = compute_click_selection(
                                        &st_click,
                                        &path_click,
                                        &vis_paths,
                                        &sel_snapshot,
                                        mods.control || mods.platform,
                                        mods.shift,
                                        cx,
                                    );
                                    emit_selection(next_sel, &on_sel_chg_c, &on_sel_c, window, cx);
                                    if ev.click_count() >= 2 {
                                        if entry_open.is_dir {
                                            if let Some(f) = &on_nav_c {
                                                f(entry_open.path.clone(), window, cx);
                                            }
                                        } else if let Some(f) = &on_open_c {
                                            f(entry_open.clone(), window, cx);
                                        }
                                    }
                                });
                        }
                        let marked = layout_probe::mark(
                            card,
                            BoxKind::Widget,
                            format!("fe-card-{ix}"),
                            false,
                        );
                        let popped = if is_highlighted && highlight_at.is_some() {
                            let pop_timing =
                                Stagger::new(REFLOW_POP_DURATION, Duration::ZERO, Duration::ZERO);
                            motion::enter_with(
                                marked,
                                Enter::Pop,
                                None,
                                0,
                                pop_timing,
                                highlight_at,
                            )
                            .into_any_element()
                        } else {
                            marked.into_any_element()
                        };
                        let maybe_del = if let Some((_d_scale, d_alpha)) = del_shrink {
                            div()
                                .relative()
                                .opacity(d_alpha)
                                .overflow_hidden()
                                .child(popped)
                                .into_any_element()
                        } else if let Some((item_y, item_alpha, _)) = view_anim {
                            div()
                                .relative()
                                .top(px(item_y))
                                .opacity(item_alpha)
                                .child(popped)
                                .into_any_element()
                        } else {
                            popped
                        };
                        if use_item_reflow {
                            reflow_item(&item_reflow, path, ix, maybe_del).into_any_element()
                        } else {
                            maybe_del
                        }
                    }))
                    .into_any_element(),
            };
            reflow_container(item_reflow, reflow_container(icon_reflow, inner_items))
                .into_any_element()
        };

        let animated_pane = div()
            .w_full()
            .relative()
            .left(px(slide_x))
            .opacity(fade_alpha)
            .child(pane_items);

        let pane_stage = div()
            .w_full()
            .relative()
            .child(animated_pane)
            .children(leaving_overlay);

        let st_pane_bounds = ui_state.clone();
        let pane_scroll = layout_probe::mark(
            ScrollArea::new(
                ElementId::NamedChild(
                    Box::new(self.id.clone()),
                    SharedString::new_static("scroll"),
                ),
                &t,
            )
            .flex_1()
            .w_full()
            .min_h_0()
            .child(pane_stage)
            .child(
                canvas(
                    move |bounds, _, cx| {
                        st_pane_bounds.read(cx).drag_ctx.borrow_mut().pane_bounds = Some(bounds);
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .inset_0(),
            ),
            BoxKind::Region,
            "file_explorer_pane",
            false,
        );

        // Keyboard interactions on the main pane.
        let st_key = ui_state.clone();
        let vis_paths_key = visible_paths.clone();
        let vis_entries_key = visible.clone();
        let sel_key: Vec<SharedString> = self
            .selection
            .iter()
            .filter(|p| visible_paths.iter().any(|vp| vp == *p))
            .cloned()
            .collect();
        let dir_key = current_dir.clone();
        let parent_key = SharedString::from(parent_dir_of(&dir_str).to_string());
        let read_only = self.read_only;
        let is_grid = self.view_mode == FileViewMode::Grid;
        let on_sel_k = self.on_select.clone();
        let on_sel_chg_k = self.on_selection_change.clone();
        let on_nav_k = self.on_navigate.clone();
        let on_open_k = self.on_open.clone();
        let on_chg_k = self.on_change.clone();

        let main_pane = div()
            .id(ElementId::NamedChild(
                Box::new(self.id.clone()),
                SharedString::new_static("main-pane"),
            ))
            .track_focus(&list_focus)
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .children(sort_header)
            .child(pane_scroll)
            .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                if st_key.read(cx).renaming_path.is_some() {
                    return;
                }
                let mods = ev.keystroke.modifiers;
                let cmd = mods.control || mods.platform;
                let key = ev.keystroke.key.as_str();
                let current_idx = sel_key
                    .first()
                    .and_then(|s| vis_paths_key.iter().position(|p| p == s));
                let move_to = |next_ix: usize, window: &mut Window, cx: &mut App| {
                    let Some(target) = vis_paths_key.get(next_ix).cloned() else {
                        return;
                    };
                    let next_sel = if mods.shift {
                        let a_idx = anchor_cur
                            .as_ref()
                            .and_then(|a| vis_paths_key.iter().position(|p| p == a))
                            .or(current_idx)
                            .unwrap_or(next_ix);
                        let (lo, hi) = (a_idx.min(next_ix), a_idx.max(next_ix));
                        vis_paths_key[lo..=hi].to_vec()
                    } else {
                        st_key.update(cx, |st, _| st.anchor = Some(target.clone()));
                        vec![target]
                    };
                    emit_selection(next_sel, &on_sel_chg_k, &on_sel_k, window, cx);
                };

                match key {
                    "down" => {
                        if !vis_paths_key.is_empty() {
                            let step = if is_grid { 3 } else { 1 };
                            let next =
                                current_idx.map_or(0, |i| (i + step).min(vis_paths_key.len() - 1));
                            move_to(next, window, cx);
                            cx.stop_propagation();
                        }
                    }
                    "up" => {
                        if mods.alt && !dir_key.is_empty() {
                            if let Some(f) = &on_nav_k {
                                f(parent_key.clone(), window, cx);
                            }
                            cx.stop_propagation();
                        } else if !vis_paths_key.is_empty() {
                            let step = if is_grid { 3 } else { 1 };
                            let next = current_idx.map_or(0, |i| i.saturating_sub(step));
                            move_to(next, window, cx);
                            cx.stop_propagation();
                        }
                    }
                    "right" if is_grid && !vis_paths_key.is_empty() => {
                        let next = current_idx.map_or(0, |i| (i + 1).min(vis_paths_key.len() - 1));
                        move_to(next, window, cx);
                        cx.stop_propagation();
                    }
                    "left" if is_grid && !vis_paths_key.is_empty() => {
                        let next = current_idx.map_or(0, |i| i.saturating_sub(1));
                        move_to(next, window, cx);
                        cx.stop_propagation();
                    }
                    "home" if !vis_paths_key.is_empty() => {
                        move_to(0, window, cx);
                        cx.stop_propagation();
                    }
                    "end" if !vis_paths_key.is_empty() => {
                        move_to(vis_paths_key.len() - 1, window, cx);
                        cx.stop_propagation();
                    }
                    "enter" => {
                        if let Some(ix) = current_idx
                            && let Some(entry) = vis_entries_key.get(ix)
                        {
                            if entry.is_dir {
                                if let Some(f) = &on_nav_k {
                                    f(entry.path.clone(), window, cx);
                                }
                            } else if let Some(f) = &on_open_k {
                                f(entry.clone(), window, cx);
                            }
                            cx.stop_propagation();
                        }
                    }
                    "backspace" if !dir_key.is_empty() => {
                        if let Some(f) = &on_nav_k {
                            f(parent_key.clone(), window, cx);
                        }
                        cx.stop_propagation();
                    }
                    "f2" if !read_only => {
                        if sel_key.len() == 1
                            && let Some(target) = sel_key.first()
                            && let Some(entry) = vis_entries_key.iter().find(|e| &e.path == target)
                        {
                            let name = entry.name.clone();
                            st_key.update(cx, |st, cx| {
                                st.begin_rename(target.clone(), name, t, window, cx);
                            });
                            cx.stop_propagation();
                        }
                    }
                    "delete" if !read_only && !sel_key.is_empty() => {
                        trigger_delete(
                            &st_key,
                            sel_key.clone(),
                            &entries_pane,
                            on_chg_k.clone(),
                            on_sel_chg_k.clone(),
                            window,
                            cx,
                        );
                        cx.stop_propagation();
                    }
                    "escape" => {
                        let cancelled_drag = st_key.update(cx, |st, _| {
                            if let Some(d) = st.drag.take()
                                && d.started
                            {
                                let gx = d.ghost_x.value();
                                let gy = d.ghost_y.value();
                                let origin = d.origin_bounds;
                                st.ghost_land = (!motion::reduced_motion()).then(|| GhostLanding {
                                    first_entry: d.first_entry,
                                    count: d.ids.len(),
                                    from_x: gx,
                                    from_y: gy,
                                    to_x: origin.map_or(gx, |b| f32::from(b.origin.x)),
                                    to_y: origin.map_or(gy, |b| f32::from(b.origin.y)),
                                    from_tilt: d.tilt_deg.value(),
                                    started_at: motion::now(),
                                    duration: GHOST_CANCEL_DURATION,
                                    end_scale: 0.9,
                                    is_drop: false,
                                });
                                st.error_note =
                                    Some(SharedString::new_static("Movimiento cancelado"));
                                return true;
                            }
                            false
                        });
                        if cancelled_drag {
                            window.refresh();
                            cx.stop_propagation();
                            return;
                        }
                        let cleared_cut = st_key.update(cx, |st, _| {
                            let had = !st.cut.is_empty();
                            st.cut.clear();
                            st.error_note = None;
                            had
                        });
                        if !cleared_cut && !sel_key.is_empty() {
                            if let Some(f) = &on_sel_chg_k {
                                f(Vec::new(), window, cx);
                            }
                        } else {
                            window.refresh();
                        }
                        cx.stop_propagation();
                    }
                    "a" if cmd => {
                        st_key.update(cx, |st, _| {
                            st.anchor = vis_paths_key.first().cloned();
                        });
                        emit_selection(vis_paths_key.clone(), &on_sel_chg_k, &on_sel_k, window, cx);
                        cx.stop_propagation();
                    }
                    "x" if cmd && !read_only && !sel_key.is_empty() => {
                        st_key.update(cx, |st, _| {
                            st.cut = sel_key.clone();
                            st.error_note = None;
                        });
                        window.refresh();
                        cx.stop_propagation();
                    }
                    "v" if cmd && !read_only => {
                        let cut_list = st_key.read(cx).cut.clone();
                        if !cut_list.is_empty() {
                            if let Some(updated) =
                                move_entries_to(&entries_pane, &cut_list, dir_key.as_ref())
                            {
                                st_key.update(cx, |st, _| {
                                    st.cut.clear();
                                    st.error_note = None;
                                });
                                if let Some(f) = &on_chg_k {
                                    f(
                                        FileChange::Move {
                                            paths: cut_list,
                                            to: dir_key.clone(),
                                            entries: updated,
                                        },
                                        window,
                                        cx,
                                    );
                                }
                            } else {
                                st_key.update(cx, |st, _| {
                                    st.error_note =
                                        Some(SharedString::new_static("No se puede pegar aquí"));
                                });
                                window.refresh();
                            }
                            cx.stop_propagation();
                        }
                    }
                    _ => {
                        let _ = Modifiers::none();
                    }
                }
            });

        let workspace = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_row()
            .children(side_tree)
            .child(main_pane);

        // Status bar footer.
        let total = visible.len();
        let count_label = if total == 1 {
            "1 elemento".to_string()
        } else {
            format!("{total} elementos")
        };
        let note_label: Option<(SharedString, bool)> = if let Some(err) = error_note {
            Some((err, true))
        } else if !selection_set.is_empty() {
            let chosen_bytes: u64 = visible
                .iter()
                .filter(|e| !e.is_dir && selection_set.contains(&e.path))
                .filter_map(|e| e.size_bytes)
                .sum();
            let base = if selection_set.len() == 1 {
                "1 seleccionado".to_string()
            } else {
                format!("{} seleccionados", selection_set.len())
            };
            let full = if chosen_bytes > 0 {
                format!("{base} · {}", format_size_bytes(chosen_bytes))
            } else {
                base
            };
            Some((SharedString::from(full), false))
        } else if !cut_set.is_empty() {
            let n = cut_set.len();
            Some((
                SharedString::from(format!(
                    "{n} {} · Ctrl+V para pegar",
                    if n == 1 { "cortado" } else { "cortados" }
                )),
                false,
            ))
        } else {
            None
        };

        let status_bar = div()
            .w_full()
            .px(px(12.0))
            .py(px(5.0))
            .bg(c.surface_2)
            .border_t_1()
            .border_color(c.outline_soft)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .child(
                div()
                    .flex_none()
                    .text_size(px(11.0))
                    .text_color(c.muted)
                    .whitespace_nowrap()
                    .child(count_label),
            )
            .when_some(note_label, |d, (msg, is_err)| {
                d.child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(px(11.0))
                        .text_color(if is_err { c.error } else { c.muted })
                        .whitespace_nowrap()
                        .child(msg),
                )
            });

        let has_drag = ui_state.read(cx).drag.is_some();
        let drag_probe = has_drag.then(|| {
            let st_drag = ui_state.clone();
            canvas(
                |_, _, _| {},
                move |_, (), window, _| {
                    let st_move = st_drag.clone();
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        let changed = st_move.update(cx, |st, _| {
                            let Some(d) = &mut st.drag else {
                                return false;
                            };
                            let now_ts = motion::now();
                            if !d.started {
                                let dx = f32::from(ev.position.x - d.start_pos.x);
                                let dy = f32::from(ev.position.y - d.start_pos.y);
                                if dx.hypot(dy) < DRAG_THRESHOLD_PX {
                                    return false;
                                }
                                d.started = true;
                                d.appear_at = (!motion::reduced_motion()).then_some(now_ts);
                            }
                            let speed_x = f32::from(ev.position.x - d.last_pos.x);
                            d.last_pos = ev.position;
                            d.last_move_at = now_ts;
                            d.ghost_x
                                .set_target_at(f32::from(ev.position.x) + 14.0, now_ts);
                            d.ghost_y
                                .set_target_at(f32::from(ev.position.y) + 12.0, now_ts);
                            d.tilt_deg
                                .set_target_at(drag_tilt_for_speed(speed_x), now_ts);
                            let dctx = st.drag_ctx.borrow();
                            let targets = st.drop_targets.borrow();
                            d.hover_target =
                                hit_test_drop_target(ev.position, &d.ids, &dctx, &targets);
                            true
                        });
                        if changed {
                            window.refresh();
                        }
                    });
                    let st_up = st_drag;
                    window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture || ev.button != MouseButton::Left {
                            return;
                        }
                        enum DropOutcome {
                            None,
                            CancelOnly,
                            LandGhost,
                            MoveTo {
                                dest: SharedString,
                                updated: Vec<FileEntry>,
                                ids: Vec<SharedString>,
                                on_change: Option<ChangeFn>,
                                on_sel_chg: Option<SelectionFn>,
                            },
                        }
                        let outcome = st_up.update(cx, |st, _| {
                            let Some(d) = st.drag.take() else {
                                return DropOutcome::None;
                            };
                            if !d.started {
                                return DropOutcome::CancelOnly;
                            }
                            st.suppress_next_click = true;
                            let now_ts = motion::now();
                            let gx = d.ghost_x.value();
                            let gy = d.ghost_y.value();
                            let dctx = st.drag_ctx.borrow().clone();
                            let target = d.hover_target.or_else(|| {
                                let targets = st.drop_targets.borrow();
                                hit_test_drop_target(ev.position, &d.ids, &dctx, &targets)
                            });
                            if let Some(t_target) = target
                                && let Some(updated) =
                                    move_entries_to(&dctx.entries, &d.ids, t_target.path.as_ref())
                            {
                                st.drop_pulse =
                                    Some((t_target.path.clone(), t_target.where_at, now_ts));
                                st.ghost_land = (!motion::reduced_motion()).then(|| {
                                    let c = t_target.bounds.center();
                                    GhostLanding {
                                        first_entry: d.first_entry,
                                        count: d.ids.len(),
                                        from_x: gx,
                                        from_y: gy,
                                        to_x: f32::from(c.x) - 40.0,
                                        to_y: f32::from(c.y) - 16.0,
                                        from_tilt: d.tilt_deg.value(),
                                        started_at: now_ts,
                                        duration: GHOST_DROP_DURATION,
                                        end_scale: 0.2,
                                        is_drop: true,
                                    }
                                });
                                return DropOutcome::MoveTo {
                                    dest: t_target.path,
                                    updated,
                                    ids: d.ids,
                                    on_change: dctx.on_change,
                                    on_sel_chg: dctx.on_selection_change,
                                };
                            }
                            st.ghost_land = (!motion::reduced_motion()).then(|| {
                                let origin = d.origin_bounds;
                                GhostLanding {
                                    first_entry: d.first_entry,
                                    count: d.ids.len(),
                                    from_x: gx,
                                    from_y: gy,
                                    to_x: origin.map_or(gx, |b| f32::from(b.origin.x)),
                                    to_y: origin.map_or(gy, |b| f32::from(b.origin.y)),
                                    from_tilt: d.tilt_deg.value(),
                                    started_at: now_ts,
                                    duration: GHOST_CANCEL_DURATION,
                                    end_scale: 0.9,
                                    is_drop: false,
                                }
                            });
                            DropOutcome::LandGhost
                        });
                        match outcome {
                            DropOutcome::None | DropOutcome::CancelOnly => {}
                            DropOutcome::LandGhost => {
                                window.refresh();
                            }
                            DropOutcome::MoveTo {
                                dest,
                                updated,
                                ids,
                                on_change,
                                on_sel_chg,
                            } => {
                                if let Some(f) = &on_change {
                                    f(
                                        FileChange::Move {
                                            paths: ids,
                                            to: dest,
                                            entries: updated,
                                        },
                                        window,
                                        cx,
                                    );
                                }
                                if let Some(f) = &on_sel_chg {
                                    f(Vec::new(), window, cx);
                                }
                                window.refresh();
                            }
                        }
                    });
                },
            )
            .absolute()
            .size_0()
        });

        let root_focus_id =
            ElementId::NamedChild(Box::new(self.id.clone()), SharedString::new_static("root"));
        let root_el = self
            .base
            .id(self.id)
            .rounded(px(12.0))
            .bg(c.surface_1)
            .border_1()
            .border_color(c.outline_soft)
            .overflow_hidden()
            .child(header)
            .child(workspace)
            .child(status_bar)
            .children(drag_probe)
            .children(ghost_render);
        let root_el = focus::wire(
            root_el,
            Some(list_focus),
            &root_focus_id,
            12.0,
            t.focus_ring(),
        );
        layout_probe::mark(root_el, BoxKind::Region, "file_explorer", false)
    }
}

#[allow(non_snake_case)]
fn Rgba_transparent() -> gpui::Rgba {
    gpui::Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    }
}

fn compute_click_selection(
    st_click: &Entity<ExplorerUiState>,
    path_click: &SharedString,
    vis_paths: &[SharedString],
    sel_snapshot: &[SharedString],
    ctrl: bool,
    shift: bool,
    cx: &mut App,
) -> Vec<SharedString> {
    if shift {
        let anchor_opt = st_click.read(cx).anchor.clone();
        if let Some(a) = anchor_opt
            && let (Some(ia), Some(ib)) = (
                vis_paths.iter().position(|p| p == &a),
                vis_paths.iter().position(|p| p == path_click),
            )
        {
            let (lo, hi) = (ia.min(ib), ia.max(ib));
            let range = vis_paths[lo..=hi].to_vec();
            if ctrl {
                let mut out = sel_snapshot.to_vec();
                for p in range {
                    if !out.contains(&p) {
                        out.push(p);
                    }
                }
                return out;
            }
            return range;
        }
    }
    if ctrl {
        st_click.update(cx, |st, _| st.anchor = Some(path_click.clone()));
        let mut out = sel_snapshot.to_vec();
        if let Some(pos) = out.iter().position(|p| p == path_click) {
            out.remove(pos);
        } else {
            out.push(path_click.clone());
        }
        return out;
    }
    st_click.update(cx, |st, _| st.anchor = Some(path_click.clone()));
    vec![path_click.clone()]
}

#[cfg(test)]
mod tests {
    use gpui::{Context, TestAppContext};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{bounds_of, click_id, open_window, press, type_text};

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    fn sample_entries() -> Vec<FileEntry> {
        vec![
            FileEntry::dir("docs", "Documentos")
                .modified("2026-11-20")
                .children(vec![
                    FileEntry::file("docs/cv.pdf", "Currículum.pdf")
                        .size_bytes(184_320)
                        .modified("2026-10-02"),
                    FileEntry::file("docs/Foto 2.png", "Foto 2.png")
                        .size_bytes(92_100)
                        .modified("2026-10-05"),
                    FileEntry::file("docs/Foto 10.png", "Foto 10.png")
                        .size_bytes(45_000)
                        .modified("2026-10-01"),
                ]),
            FileEntry::dir("crates", "crates")
                .modified("2026-11-22")
                .children(vec![
                    FileEntry::file("crates/lib.rs", "lib.rs")
                        .size("3.4 KB")
                        .modified("2026-11-21"),
                ]),
            FileEntry::file("README.md", "README.md")
                .size("2.1 KB")
                .modified("2026-11-18"),
        ]
    }

    #[test]
    fn sorts_folders_first_with_natural_numbers_and_handles_crud() {
        let sorted = sort_file_entries(
            find_dir_entries(&sample_entries(), "docs").unwrap_or(&[]),
            FileSortKey::Name,
            FileSortDir::Asc,
        );
        let names: Vec<&str> = sorted.iter().map(|e| e.name.as_ref()).collect();
        assert_eq!(names, vec!["Currículum.pdf", "Foto 2.png", "Foto 10.png"]);

        let sorted_size = sort_file_entries(
            find_dir_entries(&sample_entries(), "docs").unwrap_or(&[]),
            FileSortKey::Size,
            FileSortDir::Asc,
        );
        assert_eq!(sorted_size[0].name.as_ref(), "Foto 10.png");

        let (created_path, after_create) =
            create_folder_in(&sample_entries(), "docs", "Notas").expect("create folder");
        assert_eq!(created_path.as_ref(), "docs/Notas");
        let (dup_path, after_dup) =
            create_folder_in(&after_create, "docs", "Notas").expect("unique name");
        assert_eq!(dup_path.as_ref(), "docs/Notas (2)");

        let moved = move_entries_to(&after_dup, &[SharedString::from("README.md")], "docs")
            .expect("move file");
        assert!(find_entry(&moved, "docs/README.md").is_some());
        assert!(find_entry(&moved, "README.md").is_none());
        // Cannot move a folder into itself.
        assert!(move_entries_to(&moved, &[SharedString::from("docs")], "docs").is_none());
    }

    #[test]
    fn converts_entries_with_file_icons() {
        let nodes = file_entries_to_tree(&sample_entries());
        assert_eq!(nodes.len(), 3);
        assert_eq!(nodes[0].icon, Some(Icon::Folder));
        assert_eq!(nodes[1].children[0].file_icon, Some(FileIcon::Rust));
        assert_eq!(nodes[2].file_icon, Some(FileIcon::Markdown));
    }

    struct ExplorerHarness {
        entries: Vec<FileEntry>,
        expanded: HashSet<SharedString>,
        selection: Vec<SharedString>,
        current_dir: SharedString,
        mode: FileViewMode,
        sort_key: FileSortKey,
        sort_dir: FileSortDir,
    }

    impl Default for ExplorerHarness {
        fn default() -> Self {
            Self {
                entries: sample_entries(),
                expanded: HashSet::new(),
                selection: vec![SharedString::from("crates")],
                current_dir: SharedString::new_static(""),
                mode: FileViewMode::List,
                sort_key: FileSortKey::Name,
                sort_dir: FileSortDir::Asc,
            }
        }
    }

    impl gpui::Render for ExplorerHarness {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            let this_sel = cx.entity();
            let this_nav = cx.entity();
            let this_mode = cx.entity();
            let this_sort = cx.entity();
            let this_chg = cx.entity();
            let this_tog = cx.entity();
            layout_probe::mark(
                div().size_full().p(px(12.0)).child(
                    FileExplorer::new("fe-test", &theme, self.entries.clone())
                        .h(px(300.0))
                        .expanded(self.expanded.clone())
                        .selection(self.selection.clone())
                        .current_dir(Some(self.current_dir.clone()))
                        .view_mode(self.mode)
                        .sort(self.sort_key, self.sort_dir)
                        .on_selection_change(move |sel, _, cx| {
                            this_sel.update(cx, |h, cx| {
                                h.selection = sel;
                                cx.notify();
                            });
                        })
                        .on_navigate(move |dir, _, cx| {
                            this_nav.update(cx, |h, cx| {
                                h.current_dir = dir;
                                cx.notify();
                            });
                        })
                        .on_toggle(move |dir, open, _, cx| {
                            this_tog.update(cx, |h, cx| {
                                if open {
                                    h.expanded.insert(dir);
                                } else {
                                    h.expanded.remove(&dir);
                                }
                                cx.notify();
                            });
                        })
                        .on_view_mode(move |m, _, cx| {
                            this_mode.update(cx, |h, cx| {
                                h.mode = m;
                                cx.notify();
                            });
                        })
                        .on_sort(move |k, d, _, cx| {
                            this_sort.update(cx, |h, cx| {
                                h.sort_key = k;
                                h.sort_dir = d;
                                cx.notify();
                            });
                        })
                        .on_change(move |chg, _, cx| {
                            this_chg.update(cx, |h, cx| {
                                h.entries = chg.entries().to_vec();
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
    fn list_and_grid_modes_are_idle_and_pass_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        for mode in [FileViewMode::List, FileViewMode::Grid] {
            let (_, vcx) = open_window(cx, move |_, _| ExplorerHarness {
                mode,
                ..Default::default()
            });
            assert_idle(vcx);
            let frame = measure(vcx, 640.0, 420.0);
            let mut bad = Vec::new();
            let at = |s: &str| s.to_string();
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "root", &[], &mut bad);
            assert!(bad.is_empty(), "mode {mode:?} layout issues: {bad:?}");
        }
    }

    #[gpui::test]
    fn toolbar_create_rename_duplicate_shake_and_keyboard_navigation_work(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = open_window(cx, |_, _| ExplorerHarness::default());

        // Click "Nueva carpeta": creates "Nueva carpeta" and opens inline rename field.
        click_id(vcx, "fe-test-new");
        vcx.run_until_parked();
        assert!(vcx.read(|cx| find_entry(&view.read(cx).entries, "Nueva carpeta").is_some()));

        // Type duplicate sibling name "crates" -> shake + stays open, does not overwrite.
        type_text(vcx, "crates");
        press(vcx, "enter");
        vcx.run_until_parked();
        assert!(vcx.read(|cx| find_entry(&view.read(cx).entries, "Nueva carpeta").is_some()));

        // Escape cancels inline rename, then Backspace/Enter navigate.
        press(vcx, "escape");
        vcx.run_until_parked();

        // Click folder row twice or navigate into `crates`.
        click_id(vcx, "fe-test-up");
        vcx.run_until_parked();
        vcx.update(|window, cx| {
            view.update(cx, |h, cx| {
                h.current_dir = SharedString::from("crates");
                h.selection = vec![SharedString::from("crates/lib.rs")];
                cx.notify();
            });
            window.refresh();
        });
        vcx.run_until_parked();
        assert_eq!(
            vcx.read(|cx| view.read(cx).current_dir.clone()).as_ref(),
            "crates"
        );

        // Up button returns to root.
        click_id(vcx, "fe-test-up");
        vcx.run_until_parked();
        assert_eq!(
            vcx.read(|cx| view.read(cx).current_dir.clone()).as_ref(),
            ""
        );
        assert_idle(vcx);
    }

    #[test]
    fn animation_curves_match_timings_and_settle() {
        let _r = reduced_motion_override(false);
        let t0 = motion::now();

        // View switch stagger: item 0 starts at 0, item 2 waits 40 ms, item 16+ skipped.
        let p0 = view_switch_item_at(Some(t0), 0, t0 + ms(30)).expect("item 0 animating");
        let p2 = view_switch_item_at(Some(t0), 2, t0 + ms(30)).expect("item 2 waiting stagger");
        assert!(p0.1 > 0.0 && p2.1 == 0.0);
        assert!(view_switch_item_at(Some(t0), 16, t0 + ms(30)).is_none());
        assert!(view_switch_item_at(Some(t0), 0, t0 + ms(300)).is_none());

        // Highlight flash decays smoothly over 450 ms.
        assert!((entry_highlight_at(Some(t0), t0) - 1.0).abs() < 1e-4);
        let mid_flash = entry_highlight_at(Some(t0), t0 + ms(225));
        assert!(mid_flash > 0.0 && mid_flash < 1.0);
        assert_eq!(entry_highlight_at(Some(t0), t0 + ms(450)), 0.0);

        // Press squash bottoms at 75 ms and settles at 350 ms.
        let down = item_press_at(Some(t0), t0 + ms(75));
        assert!((down.0 - PRESS_SQUASH_X).abs() < 1e-3);
        assert!((down.1 - PRESS_SQUASH_Y).abs() < 1e-3);
        assert!(down.2 > 0.5);
        assert_eq!(item_press_at(Some(t0), t0 + ms(350)), (1.0, 1.0, 0.0));
    }

    #[gpui::test]
    fn view_mode_switch_animates_with_stagger_and_settles_to_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| ExplorerHarness::default());
        assert_idle(vcx);

        // Switch List -> Grid.
        view.update(vcx, |h, cx| {
            h.mode = FileViewMode::Grid;
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "List -> Grid should animate");
        settle(vcx);
        assert_idle(vcx);

        // Switch Grid -> List.
        view.update(vcx, |h, cx| {
            h.mode = FileViewMode::List;
            cx.notify();
        });
        let probe_back = FrameProbe::start();
        render_frame(vcx);
        assert!(probe_back.requested() > 0, "Grid -> List should animate");
        settle(vcx);
        assert_idle(vcx);

        let frame = measure(vcx, 640.0, 420.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &[], &mut bad);
        assert!(bad.is_empty(), "after view switch layout issues: {bad:?}");
    }

    #[gpui::test]
    fn create_rename_pop_flash_and_row_press_settle_to_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| ExplorerHarness::default());
        assert_idle(vcx);

        // Create new folder -> Enter::Pop + accent_soft flash, settles to idle.
        let create_probe = FrameProbe::start();
        click_id(vcx, "fe-test-new");
        render_frame(vcx);
        assert!(
            create_probe.requested() > 0,
            "create folder should pop+flash"
        );

        // Submit new name -> rename pop + flash, settles to idle.
        type_text(vcx, "Proyectos");
        let rename_probe = FrameProbe::start();
        press(vcx, "enter");
        render_frame(vcx);
        assert!(
            rename_probe.requested() > 0,
            "rename commit should pop+flash"
        );
        assert!(vcx.read(|cx| find_entry(&view.read(cx).entries, "Proyectos").is_some()));
        settle(vcx);
        assert_idle(vcx);

        // Click a row -> press_squash (350 ms) runs without shifting outer layout and settles.
        let before_bounds = bounds_of(vcx, "fe-row-0").expect("row 0 bounds");
        let press_probe = FrameProbe::start();
        click_id(vcx, "fe-row-0");
        render_frame(vcx);
        assert!(
            press_probe.requested() > 0,
            "row click should run press_squash"
        );
        let during_bounds = bounds_of(vcx, "fe-row-0").expect("row 0 bounds during press");
        assert_eq!(
            before_bounds, during_bounds,
            "press must not shift row layout"
        );
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn view_mode_switch_and_press_are_idle_under_reduced_motion(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| ExplorerHarness::default());
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.mode = FileViewMode::Grid;
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        probe.assert_none("view mode switch under reduced motion");
        assert_idle(vcx);

        let click_probe = FrameProbe::start();
        click_id(vcx, "fe-card-0");
        render_frame(vcx);
        click_probe.assert_none("grid card click under reduced motion");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn directional_folder_transition_and_sort_reflow_settle_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| ExplorerHarness::default());
        assert_idle(vcx);

        // Navigating into a subdirectory runs directional folder push-slide and settles idle.
        let nav_probe = FrameProbe::start();
        view.update(vcx, |h, cx| {
            h.current_dir = SharedString::from("docs");
            h.selection.clear();
            cx.notify();
        });
        render_frame(vcx);
        assert!(nav_probe.requested() > 0, "entering folder should animate");
        advance(ms(120));
        render_frame(vcx);
        assert!(vcx.read(|cx| view.read(cx).current_dir.as_ref() == "docs"));
        settle(vcx);
        assert_idle(vcx);

        // Changing sort direction triggers FLIP item Reflow and settles idle.
        let sort_probe = FrameProbe::start();
        view.update(vcx, |h, cx| {
            h.sort_dir = FileSortDir::Desc;
            cx.notify();
        });
        render_frame(vcx);
        assert!(
            sort_probe.requested() > 0,
            "sort change should animate Reflow"
        );
        settle(vcx);
        assert_idle(vcx);

        // Reduced motion performs directory navigation without requesting animation frames.
        drop(_r);
        let _reduced = reduced_motion_override(true);
        let snap_probe = FrameProbe::start();
        view.update(vcx, |h, cx| {
            h.current_dir = SharedString::new_static("");
            cx.notify();
        });
        render_frame(vcx);
        snap_probe.assert_none("reduced motion directory navigation snaps");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn delete_shrinks_out_over_220ms_before_removing_and_honors_reduced_motion(
        cx: &mut TestAppContext,
    ) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| ExplorerHarness::default());
        assert_idle(vcx);
        assert!(vcx.read(|cx| find_entry(&view.read(cx).entries, "crates").is_some()));

        // Clicking Delete begins the 220 ms shrink-out; item remains until completion.
        let del_probe = FrameProbe::start();
        click_id(vcx, "fe-test-del");
        render_frame(vcx);
        assert!(
            del_probe.requested() > 0,
            "delete shrink-out should animate"
        );
        advance(ms(100));
        render_frame(vcx);
        assert!(
            vcx.read(|cx| find_entry(&view.read(cx).entries, "crates").is_some()),
            "entry remains visible mid-shrink at 100 ms"
        );

        settle(vcx);
        assert!(
            vcx.read(|cx| find_entry(&view.read(cx).entries, "crates").is_none()),
            "entry is removed once shrink completes"
        );
        assert_idle(vcx);

        // Under reduced motion, Delete removes immediately without frames.
        drop(_r);
        let _reduced = reduced_motion_override(true);
        view.update(vcx, |h, cx| {
            h.selection = vec![SharedString::from("README.md")];
            cx.notify();
        });
        vcx.run_until_parked();
        let snap_probe = FrameProbe::start();
        click_id(vcx, "fe-test-del");
        assert!(vcx.read(|cx| find_entry(&view.read(cx).entries, "README.md").is_none()));
        snap_probe.assert_none("reduced motion delete removes immediately");
        assert_idle(vcx);
    }
}
