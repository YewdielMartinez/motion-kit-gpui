//! The data side of [`FileExplorer`](super::FileExplorer): entries, sorting (folders first,
//! natural numbers) and the pure create / rename / delete / move operations, which return a new
//! tree instead of mutating the caller's.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::Path;

use gpui::SharedString;
use mk_icons::{FileIcon, Icon};

use crate::tree_view::TreeNode;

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

pub(super) fn format_size_bytes(bytes: u64) -> String {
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

pub(super) fn find_dir_entries<'a>(
    entries: &'a [FileEntry],
    dir_path: &str,
) -> Option<&'a [FileEntry]> {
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

pub(super) fn find_entry<'a>(entries: &'a [FileEntry], path: &str) -> Option<&'a FileEntry> {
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

pub(super) fn parent_dir_of(path: &str) -> &str {
    match path.rfind('/') {
        Some(pos) => &path[..pos],
        None => "",
    }
}

pub(super) fn join_path(dir: &str, name: &str) -> String {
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
pub(super) fn can_move_to(entries: &[FileEntry], paths: &[SharedString], dest_dir: &str) -> bool {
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

pub(super) fn problem_with_name(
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
        return Some(SharedString::new_static(
            "El nombre no puede llevar / ni \\",
        ));
    }
    if let Some(siblings) = find_dir_entries(entries, parent_dir)
        && is_file_name_taken(trimmed, siblings, Some(except_path))
    {
        return Some(SharedString::from(format!(
            "Ya existe «{trimmed}» en esta carpeta"
        )));
    }
    None
}

pub(super) fn dir_depth(dir: &str) -> usize {
    if dir.is_empty() {
        0
    } else {
        dir.split('/').filter(|s| !s.is_empty()).count()
    }
}
