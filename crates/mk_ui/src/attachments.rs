//! `Attachments`: a file drop area plus one card per file with its type icon, size, upload
//! progress/status and a remove button.
//!
//! Web parity (`components/attachment/engine.ts`, `attachment.css`, `motion/micro.ts`):
//!
//! - The drop surface is the web's dashed `--mk-outline-soft` panel on `surface_2` (radius 24),
//!   with the `Elige archivos / o arrástralos aquí` prompt, a round arrow badge and the limits as
//!   the hint. Hover / drag lighten it to `surface_3` and the accent outline comes from
//!   [`DropZone`] (the same overlay the web uses), which also supplies the real OS drop target.
//! - Rows enter with `blurIn` (`rise`: `y -20`, 500 ms `power2.out`, 50 ms apart,
//!   `attachment/engine.ts:369`); GPUI cannot blur, so the opacity enters on `e²`.
//! - Remove = `blurOut(left)` (`x -64`, opacity 0, 500 ms `power2.out`, `:324`,
//!   `motion/micro.ts:67-75`) with [`collapse`] starting at 180 ms.
//! - A rejected drop shakes the surface (`shake(drop)`, `:370`).
//! - The upload belongs to the app: it owns the [`Attachment`] list (progress and status) and the
//!   component only renders it; a new row animates, a removed one folds away from its last known
//!   snapshot.
//!
//! GPUI has no DOM `File`: drops arrive as paths and the metadata is read with `std::fs`; image
//! previews are not available, so every row shows its [`FileIcon`] type icon (the web falls back
//! to the extension too).
//!
//! ```ignore
//! Attachments::new("files", &theme)
//!     .items(&self.files)
//!     .accept("image/*,.pdf")
//!     .max_size(5 * 1024 * 1024)
//!     .max_files(4)
//!     .on_files(|added, _, cx| { /* add to the model and upload */ })
//!     .on_remove(|id, _, cx| { /* drop from the model */ })
//! ```

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, ElementId, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    Window, canvas, div, prelude::*, px,
};
use mk_icons::{FileIcon, file_icon};
use mk_theme::{Radius, Rgba, Theme, rgb};

use crate::drop_zone::DropZone;
use crate::focus;
use crate::motion::{self, Enter, Exit};
use crate::progress::Progress;

/// Web `blurOut` exit length (`motion/micro.ts:67-75`).
pub const ATTACHMENT_EXIT_DURATION: Duration = Duration::from_millis(500);
/// The fold waits for the slide to be under way (`attachment/engine.ts:324`, `0.18s`).
pub const ATTACHMENT_COLLAPSE_DELAY: Duration = Duration::from_millis(180);
/// Height used to fold a row that has not been measured yet (thumbnail + padding).
const ROW_FALLBACK_HEIGHT: f32 = 64.0;

/// Upload state of one attachment (web `AttachmentStatus`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AttachmentStatus {
    #[default]
    Idle,
    Uploading,
    Complete,
    Error,
}

impl AttachmentStatus {
    fn detail(self, progress: Option<f32>) -> Option<String> {
        match self {
            AttachmentStatus::Idle => None,
            AttachmentStatus::Uploading => Some(format!(
                "Subiendo {} %",
                (progress.unwrap_or(0.0)).round() as i32
            )),
            AttachmentStatus::Complete => Some("Listo".to_owned()),
            AttachmentStatus::Error => Some("Error al subir".to_owned()),
        }
    }
}

/// One attached file the app owns (web `AttachmentFile`, without the DOM `File`).
#[derive(Clone, Debug, PartialEq)]
pub struct Attachment {
    pub id: SharedString,
    pub name: SharedString,
    pub size: u64,
    /// `0..=100` once the app reports it.
    pub progress: Option<f32>,
    pub status: AttachmentStatus,
}

impl Attachment {
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>, size: u64) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            size,
            progress: None,
            status: AttachmentStatus::Idle,
        }
    }

    /// Upload progress `0..=100` (clamped; also sets `status` to `Uploading` unless already set).
    pub fn progress(mut self, value: f32) -> Self {
        let value = if value.is_finite() {
            value.clamp(0.0, 100.0)
        } else {
            0.0
        };
        self.progress = Some(value);
        self
    }

    pub fn status(mut self, status: AttachmentStatus) -> Self {
        self.status = status;
        self
    }
}

/// Why a picked file was rejected (web `AttachmentRejectCode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachmentReject {
    Type,
    Size,
    Count,
}

/// A file that passed validation, ready for the app to add to its model.
#[derive(Clone, Debug, PartialEq)]
pub struct PickedFile {
    pub path: PathBuf,
    pub name: SharedString,
    pub size: u64,
}

/// One rejected path and its reason.
#[derive(Clone, Debug, PartialEq)]
pub struct AttachmentRejection {
    pub path: PathBuf,
    pub code: AttachmentReject,
}

/// 1 KB = 1024 B, one decimal below 10 (`formatBytes`, `attachment/engine.ts`).
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    let digits = if unit > 0 && value < 10.0 { 1 } else { 0 };
    let mut text = format!("{value:.digits$}");
    if text.contains('.') {
        // `Intl.NumberFormat` uses `maximumFractionDigits`, so `1` stays `1`, not `1.0`.
        text = text.trim_end_matches('0').trim_end_matches('.').to_owned();
    }
    format!("{text} {}", UNITS[unit])
}

/// Readable extension (`main.rs` -> `RS`, no extension -> `FILE`, at most 4 characters).
pub fn extension_label(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((_, ext)) if !ext.is_empty() => ext.chars().take(4).collect::<String>().to_uppercase(),
        _ => "FILE".to_owned(),
    }
}

/// MIME-ish family used to match `type/*` accept rules on desktop, where a path has no MIME type.
pub fn infer_type(name: &str) -> &'static str {
    match extension_label(name).to_ascii_lowercase().as_str() {
        "rs" => "text/x-rust",
        "ts" | "tsx" | "mts" | "cts" => "text/typescript",
        "js" | "jsx" | "mjs" | "cjs" => "text/javascript",
        "json" | "jsonc" => "application/json",
        "html" | "htm" | "xml" => "text/html",
        "css" | "scss" | "less" => "text/css",
        "md" | "mdx" => "text/markdown",
        "txt" => "text/plain",
        "csv" => "text/csv",
        "yaml" | "yml" => "text/yaml",
        "toml" => "text/toml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "tar" => "application/x-tar",
        "gz" | "tgz" => "application/gzip",
        "7z" => "application/x-7z-compressed",
        "rar" => "application/vnd.rar",
        _ => "application/octet-stream",
    }
}

/// Does `name` match an accept list (extensions `.pdf`, MIME types `image/png`, wildcards
/// `image/*`)? An empty list accepts everything (`acceptsFile`, `attachment/engine.ts`).
pub fn accepts_file(name: &str, accept: Option<&str>) -> bool {
    let rules: Vec<String> = accept
        .unwrap_or("")
        .split(',')
        .map(|r| r.trim().to_ascii_lowercase())
        .filter(|r| !r.is_empty())
        .collect();
    if rules.is_empty() {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    let file_type = infer_type(name);
    rules.iter().any(|rule| {
        if let Some(ext) = rule.strip_prefix('.') {
            lower.ends_with(&format!(".{ext}"))
        } else if let Some(prefix) = rule.strip_suffix("/*") {
            file_type.starts_with(&format!("{prefix}/"))
        } else {
            file_type == rule
        }
    })
}

/// The accept list as readable text (`image/*,.pdf` -> `Imágenes, PDF`), deduplicated
/// (`describeAccept`, `attachment/engine.ts`).
pub fn describe_accept(accept: Option<&str>) -> String {
    let mut labels: Vec<String> = Vec::new();
    for rule in accept
        .unwrap_or("")
        .split(',')
        .map(|r| r.trim().to_ascii_lowercase())
        .filter(|r| !r.is_empty())
    {
        let label = if let Some(ext) = rule.strip_prefix('.') {
            ext.to_uppercase()
        } else if let Some(kind) = rule.strip_suffix("/*") {
            match kind {
                "image" => "Imágenes".to_owned(),
                "video" => "Vídeos".to_owned(),
                "audio" => "Audio".to_owned(),
                "text" => "Texto".to_owned(),
                other => other.to_uppercase(),
            }
        } else {
            rule.rsplit_once('/')
                .map_or_else(|| rule.to_uppercase(), |(_, sub)| sub.to_uppercase())
        };
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    labels.join(", ")
}

/// Validate dropped paths against the limits. `current` is how many files are already kept (for
/// the `maxFiles` count, multiple mode only). Metadata is read with `std::fs`; a directory or an
/// unreadable path is rejected as [`AttachmentReject::Type`].
pub fn validate_paths(
    paths: &[PathBuf],
    accept: Option<&str>,
    max_size: Option<u64>,
    max_files: Option<usize>,
    multiple: bool,
    current: usize,
) -> (Vec<PickedFile>, Vec<AttachmentRejection>) {
    let mut accepted = Vec::new();
    let mut rejected = Vec::new();
    let limit = if multiple {
        max_files.map_or(usize::MAX, |m| m.saturating_sub(current))
    } else {
        1
    };
    for path in paths {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        let meta = std::fs::metadata(path).ok();
        let is_file = meta.as_ref().is_some_and(|m| m.is_file());
        let size = meta.as_ref().map_or(0, |m| m.len());
        if !is_file || !accepts_file(&name, accept) {
            rejected.push(AttachmentRejection {
                path: path.clone(),
                code: AttachmentReject::Type,
            });
        } else if max_size.is_some_and(|max| size > max) {
            rejected.push(AttachmentRejection {
                path: path.clone(),
                code: AttachmentReject::Size,
            });
        } else if accepted.len() >= limit {
            rejected.push(AttachmentRejection {
                path: path.clone(),
                code: AttachmentReject::Count,
            });
        } else {
            accepted.push(PickedFile {
                path: path.clone(),
                name: name.into(),
                size,
            });
        }
    }
    (accepted, rejected)
}

/// The soft error banner shown under the list when a drop is rejected (`--mk-error-soft`).
pub fn attachment_error_banner(theme: &Theme, text: impl Into<SharedString>) -> gpui::Div {
    let roles = theme.mk_roles();
    div()
        .px(px(14.0))
        .py(px(10.0))
        .rounded(px(Radius::LG))
        .bg(rgb(roles.error_soft))
        .text_color(rgb(roles.on_error_soft))
        .text_size(px(theme.typography.ui_size_sm))
        .font_family(theme.typography.ui_family)
        .child(text.into())
}

fn rejection_text(
    rejections: &[AttachmentRejection],
    max_size: Option<u64>,
    max_files: Option<usize>,
) -> SharedString {
    let parts: Vec<String> = rejections
        .iter()
        .map(|r| {
            let name = r
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| r.path.to_string_lossy().into_owned());
            match r.code {
                AttachmentReject::Type => format!("{name}: tipo no permitido"),
                AttachmentReject::Size => {
                    format!("{name}: supera {}", format_bytes(max_size.unwrap_or(0)))
                }
                AttachmentReject::Count => format!(
                    "{name}: máximo {}",
                    max_files.map_or_else(|| "1 archivo".to_owned(), |m| format!("{m} archivos"))
                ),
            }
        })
        .collect();
    parts.join(" · ").into()
}

struct Leaving {
    item: Attachment,
    started: Instant,
}

struct AttachmentsAnim {
    initialized: bool,
    known: HashMap<SharedString, Attachment>,
    order: Vec<SharedString>,
    entered: HashMap<SharedString, Option<(Instant, usize)>>,
    leaving: HashMap<SharedString, Leaving>,
    heights: HashMap<SharedString, Rc<Cell<f32>>>,
    shake_at: Option<Instant>,
    error: Option<SharedString>,
}

impl AttachmentsAnim {
    fn new() -> Self {
        Self {
            initialized: false,
            known: HashMap::new(),
            order: Vec::new(),
            entered: HashMap::new(),
            leaving: HashMap::new(),
            heights: HashMap::new(),
            shake_at: None,
            error: None,
        }
    }

    /// Diff the caller's list against the last render: new ids pop in (except on the first render,
    /// where the initial files are already there), removed ids start folding from their snapshot.
    fn reconcile(&mut self, items: &[Attachment], at: Instant) {
        let current: HashSet<SharedString> = items.iter().map(|i| i.id.clone()).collect();
        let mut next_enter = 0usize;
        for item in items {
            if !self.known.contains_key(&item.id) {
                self.leaving.remove(&item.id);
                if self.initialized {
                    self.entered.insert(item.id.clone(), Some((at, next_enter)));
                    next_enter += 1;
                } else {
                    self.entered.insert(item.id.clone(), None);
                }
                if !self.order.contains(&item.id) {
                    self.order.push(item.id.clone());
                }
                self.heights
                    .entry(item.id.clone())
                    .or_insert_with(|| Rc::new(Cell::new(0.0)));
            }
            self.known.insert(item.id.clone(), item.clone());
        }
        if !self.initialized {
            self.initialized = true;
            return;
        }
        let removed: Vec<SharedString> = self
            .known
            .keys()
            .filter(|id| !current.contains(*id))
            .cloned()
            .collect();
        for id in removed {
            if let Some(item) = self.known.remove(&id) {
                self.leaving.insert(id, Leaving { item, started: at });
            }
        }
        let finished: Vec<SharedString> = self
            .leaving
            .iter()
            .filter(|(_, l)| {
                motion::reduced_motion()
                    || at.saturating_duration_since(l.started) >= ATTACHMENT_EXIT_DURATION
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in finished {
            self.leaving.remove(&id);
            self.order.retain(|other| other != &id);
            self.entered.remove(&id);
            self.heights.remove(&id);
        }
    }

    fn height_of(&self, id: &str) -> f32 {
        self.heights
            .get(id)
            .map(|c| c.get())
            .filter(|h| *h > 0.0)
            .unwrap_or(ROW_FALLBACK_HEIGHT)
    }
}

type ChooseFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;
type FilesFn = Rc<dyn Fn(Vec<PickedFile>, &mut Window, &mut App) + 'static>;
type RejectFn = Rc<dyn Fn(Vec<AttachmentRejection>, &mut Window, &mut App) + 'static>;
type RemoveFn = Rc<dyn Fn(SharedString, &mut Window, &mut App) + 'static>;

/// A controlled list of attachments with a drop area.
#[derive(IntoElement)]
pub struct Attachments {
    id: SharedString,
    theme: Theme,
    items: Vec<Attachment>,
    accept: Option<SharedString>,
    multiple: bool,
    max_files: Option<usize>,
    max_size: Option<u64>,
    disabled: bool,
    choose_label: Option<SharedString>,
    drop_label: Option<SharedString>,
    hint: Option<SharedString>,
    on_choose: Option<ChooseFn>,
    on_files: Option<FilesFn>,
    on_reject: Option<RejectFn>,
    on_remove: Option<RemoveFn>,
}

impl Attachments {
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            items: Vec::new(),
            accept: None,
            multiple: false,
            max_files: None,
            max_size: None,
            disabled: false,
            choose_label: None,
            drop_label: None,
            hint: None,
            on_choose: None,
            on_files: None,
            on_reject: None,
            on_remove: None,
        }
    }

    /// The files the app currently keeps (the component never edits this list).
    pub fn items(mut self, items: impl IntoIterator<Item = Attachment>) -> Self {
        self.items = items.into_iter().collect();
        self
    }

    /// Same syntax as `input[accept]`: `.pdf`, `image/png`, `image/*`.
    pub fn accept(mut self, accept: impl Into<SharedString>) -> Self {
        self.accept = Some(accept.into());
        self
    }

    pub fn multiple(mut self, multiple: bool) -> Self {
        self.multiple = multiple;
        self
    }

    /// Most files kept, multiple mode only.
    pub fn max_files(mut self, max_files: usize) -> Self {
        self.max_files = Some(max_files);
        self
    }

    /// Largest file in bytes.
    pub fn max_size(mut self, max_size: u64) -> Self {
        self.max_size = Some(max_size);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn choose_label(mut self, label: impl Into<SharedString>) -> Self {
        self.choose_label = Some(label.into());
        self
    }

    pub fn drop_label(mut self, label: impl Into<SharedString>) -> Self {
        self.drop_label = Some(label.into());
        self
    }

    /// Visible hint under the prompt (default: the accept list and the limits).
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Click on the drop area (open the platform file picker).
    pub fn on_choose(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_choose = Some(Rc::new(f));
        self
    }

    /// Files that passed validation (add them to the model and start their upload).
    pub fn on_files(
        mut self,
        f: impl Fn(Vec<PickedFile>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_files = Some(Rc::new(f));
        self
    }

    pub fn on_reject(
        mut self,
        f: impl Fn(Vec<AttachmentRejection>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_reject = Some(Rc::new(f));
        self
    }

    /// The remove button of a row.
    pub fn on_remove(mut self, f: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_remove = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Attachments {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let at = motion::now();
        let state_id = ElementId::NamedChild(
            Box::new(ElementId::from(self.id.clone())),
            SharedString::new_static("att-state"),
        );
        let state = window.use_keyed_state(state_id, cx, |_, _| AttachmentsAnim::new());
        state.update(cx, |s, _| s.reconcile(&self.items, at));

        let c = self.theme.colors;
        let roles = self.theme.mk_roles();
        let ty = self.theme.typography;
        let error_border = Rgba { a: 0.45, ..c.error };
        let hover_error = Rgba { a: 0.12, ..c.error };

        let snap = state.read(cx);
        let error = snap.error.clone();
        let shake_at = snap.shake_at;
        #[allow(clippy::type_complexity)] // local row tuple, used once below
        let rows: Vec<(
            SharedString,
            Attachment,
            Option<Instant>,
            Option<(Instant, usize)>,
            f32,
        )> = snap
            .order
            .iter()
            .filter_map(|id| {
                if let Some(item) = snap.known.get(id) {
                    Some((
                        id.clone(),
                        item.clone(),
                        None,
                        snap.entered.get(id).copied().flatten(),
                        snap.height_of(id),
                    ))
                } else {
                    snap.leaving.get(id).map(|l| {
                        (
                            id.clone(),
                            l.item.clone(),
                            Some(l.started),
                            None,
                            snap.height_of(id),
                        )
                    })
                }
            })
            .collect();

        let disabled = self.disabled;
        let on_choose = self.on_choose.clone();
        let on_remove = self.on_remove.clone();

        // --- Drop area -----------------------------------------------------------------------
        let choose_id = ElementId::Name(SharedString::from(format!("{}-choose", self.id)));
        let choose_handle = focus::handle(window, cx, &choose_id);
        let choose_label = self
            .choose_label
            .clone()
            .unwrap_or_else(|| SharedString::from("Elige archivos"));
        let drop_label = self
            .drop_label
            .clone()
            .unwrap_or_else(|| SharedString::from("o arrástralos aquí"));
        let hint = self.hint.clone().unwrap_or_else(|| {
            let kinds = describe_accept(self.accept.as_ref().map(|a| a.as_ref()));
            let mut parts: Vec<String> = Vec::new();
            if !kinds.is_empty() {
                let mut chars = kinds.chars();
                if let Some(first) = chars.next() {
                    parts.push(format!("{}{}", first.to_uppercase(), chars.as_str()));
                }
            }
            if let Some(max) = self.max_size {
                parts.push(format!("hasta {}", format_bytes(max)));
            }
            if self.multiple
                && let Some(max) = self.max_files
            {
                parts.push(format!("máx. {max} archivos"));
            }
            parts.join(" · ").into()
        });

        let mut surface = div()
            .id(choose_id.clone())
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(5.6))
            .py(px(28.0))
            .px(px(20.0))
            .rounded(px(Radius::LG))
            .bg(rgb(roles.surface_2))
            .border_color(c.outline_soft)
            .border_dashed()
            .text_color(c.muted)
            .font_family(ty.ui_family)
            .child(
                div()
                    .size(px(44.0))
                    .flex_none()
                    .mb(px(4.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(c.text)
                    .child(crate::icon(mk_icons::Icon::Upload, 20.0, c.bg)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .text_size(px(ty.ui_size_md))
                    .child(
                        div()
                            .text_color(c.text)
                            .font_weight(FontWeight::SEMIBOLD)
                            .underline()
                            .child(choose_label),
                    )
                    .child(div().text_color(c.muted).child(drop_label)),
            )
            .when(!hint.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(ty.ui_size_sm))
                        .text_color(c.muted)
                        .child(hint),
                )
            });
        // The web uses a 1.5 px dashed outline; the kit's `border_1` keeps the same look at 1 px.
        surface = surface.border_1();
        if !disabled {
            surface = surface.child(focus::ring_element(
                choose_handle.clone(),
                format!("{}-choose", self.id),
                Radius::LG,
                self.theme.focus_ring(),
            ));
        }
        if disabled {
            surface = surface.opacity(0.5);
        } else {
            surface = surface
                .cursor_pointer()
                .track_focus(&choose_handle)
                .tab_stop(true)
                .tab_index(0)
                .hover(move |s| s.bg(rgb(roles.surface_3)).border_color(c.outline))
                .on_click(move |_, window, cx| {
                    if let Some(f) = &on_choose {
                        f(window, cx);
                    }
                });
        }

        // --- OS drop target ------------------------------------------------------------------
        surface = surface.child(render_drop_zone(
            SharedString::from(format!("{}-drop", self.id)),
            self.theme,
            self.accept.clone(),
            self.max_size,
            self.max_files,
            self.multiple,
            self.items.len(),
            disabled,
            state.clone(),
            self.on_files.clone(),
            self.on_reject.clone(),
        ));

        // --- Rows ----------------------------------------------------------------------------
        let has_rows = !rows.is_empty();
        let mut list = div().flex().flex_col().gap(px(8.0));
        for (_id, item, leaving, entered, height) in rows {
            let is_leaving = leaving.is_some();
            let interactive = !disabled && !is_leaving;
            let status = item.status;
            let detail = item.status.detail(item.progress).map_or_else(
                || {
                    format!(
                        "{} · {}",
                        extension_label(&item.name),
                        format_bytes(item.size)
                    )
                },
                |status| {
                    format!(
                        "{} · {} · {}",
                        extension_label(&item.name),
                        format_bytes(item.size),
                        status
                    )
                },
            );
            let detail_color = match status {
                AttachmentStatus::Complete => c.accent,
                AttachmentStatus::Error => c.error,
                _ => c.muted,
            };

            let remove_id = ElementId::Name(SharedString::from(format!("{}-remove", item.id)));
            let remove_handle = focus::handle(window, cx, &remove_id);
            let item_id = item.id.clone();
            let remove_fn = on_remove.clone();
            let mut remove = div()
                .id(remove_id.clone())
                .size(px(40.0))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(c.muted);
            if interactive {
                remove = remove
                    .cursor_pointer()
                    .track_focus(&remove_handle)
                    .tab_stop(true)
                    .tab_index(0)
                    .hover(move |s| s.bg(hover_error).text_color(c.error))
                    .on_click(move |_, window, cx| {
                        if let Some(f) = &remove_fn {
                            f(item_id.clone(), window, cx);
                        }
                    })
                    .child(focus::ring_element(
                        remove_handle.clone(),
                        format!("{}-remove", item.id),
                        20.0,
                        self.theme.focus_ring(),
                    ));
            } else {
                remove = remove.opacity(0.4);
            }

            let measure_cell = state
                .read(cx)
                .heights
                .get(&item.id)
                .cloned()
                .unwrap_or_else(|| Rc::new(Cell::new(height)));
            let measure = canvas(
                move |bounds, _, _| measure_cell.set(f32::from(bounds.size.height)),
                |_, (), _, _| {},
            )
            .absolute()
            .inset_0();

            let progress = item
                .progress
                .filter(|_| status != AttachmentStatus::Idle)
                .map(|p| {
                    Progress::bar(&self.theme, p / 100.0)
                        .id(ElementId::Name(SharedString::from(format!(
                            "{}-prog-{}",
                            self.id, item.id
                        ))))
                        .height(px(4.0))
                        .show_value(false)
                });

            let mut meta = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(2.4))
                .child(
                    div()
                        .text_color(c.text)
                        .text_size(px(ty.ui_size_md))
                        .font_weight(FontWeight::MEDIUM)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(item.name.clone()),
                )
                .child(
                    div()
                        .text_color(detail_color)
                        .text_size(px(ty.ui_size_sm))
                        .child(detail),
                );
            if let Some(progress) = progress {
                meta = meta.child(div().mt(px(4.8)).child(progress));
            }

            let content = div()
                .relative()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(14.0))
                .py(px(10.0))
                .pl(px(12.0))
                .pr(px(10.0))
                .rounded(px(Radius::LG - 8.0))
                .bg(c.surface_1)
                .border_1()
                .border_color(if status == AttachmentStatus::Error {
                    error_border
                } else {
                    c.outline_soft
                })
                .child(
                    div()
                        .size(px(44.0))
                        .flex_none()
                        .rounded(px(14.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgb(roles.surface_3))
                        .child(file_icon(FileIcon::for_name(&item.name), 24.0, c.muted)),
                )
                .child(meta)
                .child(remove)
                .child(measure);

            let row: gpui::AnyElement = if let Some(started) = leaving {
                let exited = crate::motion::exit(content, Exit::Left, Some(started));
                motion::collapse(
                    exited,
                    px(height),
                    Some(started + ATTACHMENT_COLLAPSE_DELAY),
                )
                .into_any_element()
            } else if let Some((started, index)) = entered {
                motion::enter(content, Enter::Rise, index, Some(started)).into_any_element()
            } else {
                content.into_any_element()
            };
            list = list.child(row);
        }

        // --- Assemble ------------------------------------------------------------------------
        let mut root = div()
            .id(ElementId::from(self.id.clone()))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(motion::shake(surface, shake_at, motion::SHAKE_AMPLITUDE));
        if has_rows {
            root = root.child(list);
        }
        if let Some(error) = error {
            root = root.child(attachment_error_banner(&self.theme, error));
        }
        root
    }
}

#[allow(clippy::too_many_arguments)] // one private call site; a struct would only rename the fields
fn render_drop_zone(
    id: SharedString,
    theme: Theme,
    accept: Option<SharedString>,
    max_size: Option<u64>,
    max_files: Option<usize>,
    multiple: bool,
    current: usize,
    disabled: bool,
    state: gpui::Entity<AttachmentsAnim>,
    on_files: Option<FilesFn>,
    on_reject: Option<RejectFn>,
) -> gpui::AnyElement {
    if disabled {
        return div().into_any_element();
    }
    DropZone::new(id, &theme, "Soltar para adjuntar")
        .radius(Radius::LG)
        .on_drop(move |paths, window, cx| {
            let (accepted, rejected) = validate_paths(
                paths,
                accept.as_ref().map(|a| a.as_ref()),
                max_size,
                max_files,
                multiple,
                current,
            );
            let text =
                (!rejected.is_empty()).then(|| rejection_text(&rejected, max_size, max_files));
            state.update(cx, |s, cx| {
                if let Some(text) = text.clone() {
                    s.error = Some(text);
                    s.shake_at = Some(motion::now());
                } else {
                    s.error = None;
                }
                cx.notify();
            });
            if !accepted.is_empty()
                && let Some(f) = &on_files
            {
                f(accepted, window, cx);
            }
            if !rejected.is_empty()
                && let Some(f) = &on_reject
            {
                f(rejected, window, cx);
            }
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext, Window, div};
    use mk_theme::Theme;

    use super::*;
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::open_window;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn bytes_match_the_web_format() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1 KB");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(10 * 1024), "10 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5 MB");
        assert_eq!(format_bytes(1024 * 1024 * 1024), "1 GB");
    }

    #[test]
    fn extension_and_type_are_readable() {
        assert_eq!(extension_label("src/main.rs"), "RS");
        assert_eq!(extension_label("photo.JPEG"), "JPEG");
        assert_eq!(extension_label("README"), "FILE");
        assert_eq!(extension_label("a.tar.gz"), "GZ");
        assert_eq!(infer_type("a.png"), "image/png");
        assert_eq!(infer_type("a.pdf"), "application/pdf");
    }

    #[test]
    fn accept_matches_extensions_mime_and_wildcards() {
        assert!(accepts_file("a.pdf", Some(".pdf")));
        assert!(accepts_file("a.PNG", Some("image/png")));
        assert!(accepts_file("a.png", Some("image/*")));
        assert!(accepts_file("a.txt", Some("text/*")));
        assert!(!accepts_file("a.exe", Some("image/*,.pdf")));
        assert!(accepts_file("anything", None));
        assert!(accepts_file("a.pdf", Some("  ")));
        assert_eq!(
            describe_accept(Some("image/*,.pdf,image/png")),
            "Imágenes, PDF, PNG"
        );
    }

    struct Host {
        items: Vec<Attachment>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            div().size_full().p(gpui::px(24.0)).child(
                Attachments::new("att", &theme)
                    .items(self.items.clone())
                    .multiple(true)
                    .on_remove(|_, _, _| {}),
            )
        }
    }

    fn attachment(id: &str, name: &str) -> Attachment {
        Attachment::new(id.to_owned(), name.to_owned(), 2048)
    }

    #[gpui::test]
    fn a_new_row_enters_and_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| Host { items: Vec::new() });
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.items.push(attachment("a", "informe.pdf"));
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "a new row rises in");
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn initial_files_do_not_animate(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_view, vcx) = open_window(cx, |_, _| Host {
            items: vec![attachment("a", "informe.pdf")],
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert_eq!(probe.requested(), 0, "initialFiles are already in place");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn removing_a_row_slides_left_and_folds_then_is_dropped(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| Host {
            items: vec![attachment("a", "informe.pdf"), attachment("b", "notas.md")],
        });
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.items.remove(0);
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "the removed row folds away");

        advance(ATTACHMENT_EXIT_DURATION / 2);
        render_frame(vcx);
        let still_there = view.read_with(vcx, |v, _| v.items.len());
        assert_eq!(still_there, 1, "the model already dropped the row");

        advance(ATTACHMENT_EXIT_DURATION);
        render_frame(vcx);
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_never_animates(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = open_window(cx, |_, _| Host { items: Vec::new() });
        view.update(vcx, |h, cx| {
            h.items.push(attachment("a", "informe.pdf"));
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert_eq!(probe.requested(), 0);
        view.update(vcx, |h, cx| {
            h.items.clear();
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert_eq!(probe.requested(), 0);
        assert_idle(vcx);
    }

    #[test]
    fn progress_and_status_format_the_detail() {
        let a = Attachment::new("a".to_owned(), "x.png".to_owned(), 10)
            .progress(42.0)
            .status(AttachmentStatus::Uploading);
        assert_eq!(a.progress, Some(42.0));
        assert_eq!(
            AttachmentStatus::Uploading.detail(a.progress),
            Some("Subiendo 42 %".to_owned())
        );
        assert_eq!(
            AttachmentStatus::Complete.detail(None),
            Some("Listo".to_owned())
        );
        assert_eq!(
            AttachmentStatus::Error.detail(None),
            Some("Error al subir".to_owned())
        );
        assert_eq!(
            Attachment::new("b".to_owned(), "y".to_owned(), 0)
                .progress(140.0)
                .progress,
            Some(100.0)
        );
    }

    #[test]
    fn validate_paths_rejects_missing_files() {
        let (accepted, rejected) = validate_paths(
            &[PathBuf::from("definitely/not/here.pdf")],
            None,
            None,
            None,
            false,
            0,
        );
        assert!(accepted.is_empty());
        assert_eq!(rejected.len(), 1);
        assert_eq!(rejected[0].code, AttachmentReject::Type);
    }

    #[test]
    fn attachment_is_send_friendly_clone() {
        // Guards the public API shape used by gallery state.
        let a = attachment("a", "informe.pdf");
        let b = a.clone();
        assert_eq!(a, b);
        assert_eq!(ms(500), ATTACHMENT_EXIT_DURATION);
    }
}
