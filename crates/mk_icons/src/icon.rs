//! UI icon set in two styles: 16 × 16 pixel-art (`IconSet::Pixel`) and 24 × 24 vector stroke
//! (`IconSet::Stroke`), both tinted through `text_color`.

use std::sync::atomic::{AtomicU8, Ordering};

use gpui::{Hsla, Pixels, Svg, Transformation, prelude::*, px, radians, svg};

/// Visual style of the UI icon set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum IconSet {
    /// 16 × 16 pixel-art grid of 1 px `<rect>`s (`assets/icons/<name>.svg`).
    #[default]
    Pixel,
    /// 24 × 24 vector stroke icons (`assets/icons-stroke/<name>.svg`).
    Stroke,
}

static ICON_SET: AtomicU8 = AtomicU8::new(0);

/// Returns the global default [`IconSet`] used by [`icon`] and [`icon_rotated`].
pub fn icon_set() -> IconSet {
    match ICON_SET.load(Ordering::Relaxed) {
        1 => IconSet::Stroke,
        _ => IconSet::Pixel,
    }
}

/// Sets the global default [`IconSet`] used by [`icon`] and [`icon_rotated`].
pub fn set_icon_set(set: IconSet) {
    let val = match set {
        IconSet::Pixel => 0,
        IconSet::Stroke => 1,
    };
    ICON_SET.store(val, Ordering::Relaxed);
}

/// Logical size accepted by [`icon_in`] and [`icon_rotated_in`] (`f32` or [`Pixels`]).
pub trait IconSize {
    fn into_pixels(self) -> Pixels;
}

impl IconSize for f32 {
    #[inline]
    fn into_pixels(self) -> Pixels {
        px(self)
    }
}

impl IconSize for Pixels {
    #[inline]
    fn into_pixels(self) -> Pixels {
        self
    }
}

macro_rules! define_icons {
    ($($variant:ident => $stem:literal),* $(,)?) => {
        /// One icon of the embedded set (`assets/icons/<name>.svg` and `assets/icons-stroke/<name>.svg`).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Icon {
            $($variant,)*
        }

        impl Icon {
            /// Every icon, for galleries and tests.
            pub const ALL: [Icon; 95] = [
                $(Icon::$variant,)*
            ];

            /// File stem of the svg (`"git-branch"`).
            pub const fn name(self) -> &'static str {
                match self {
                    $(Icon::$variant => $stem,)*
                }
            }

            /// Asset path served by [`crate::Assets`] for `set`.
            pub const fn path_in(self, set: IconSet) -> &'static str {
                match set {
                    IconSet::Pixel => match self {
                        $(Icon::$variant => concat!("icons/", $stem, ".svg"),)*
                    },
                    IconSet::Stroke => match self {
                        $(Icon::$variant => concat!("icons-stroke/", $stem, ".svg"),)*
                    },
                }
            }

            /// Asset path served by [`crate::Assets`] (pixel set, for compatibility).
            pub fn path(self) -> String {
                self.path_in(IconSet::Pixel).to_owned()
            }
        }
    };
}

define_icons! {
    Terminal => "terminal",
    Files => "files",
    GitBranch => "git-branch",
    Agents => "agents",
    History => "history",
    Settings => "settings",
    Plus => "plus",
    ChevronDown => "chevron-down",
    ChevronRight => "chevron-right",
    Close => "close",
    Minimize => "minimize",
    Maximize => "maximize",
    Restore => "restore",
    Check => "check",
    Alert => "alert",
    Dots => "dots",
    Layout => "layout",
    Search => "search",
    Folder => "folder",
    Snippet => "snippet",
    Task => "task",
    Procs => "procs",
    Doctor => "doctor",
    FolderOpen => "folder-open",
    Usage => "usage",
    Review => "review",
    Attention => "attention",
    Send => "send",
    Trash => "trash",
    Edit => "edit",
    Map => "map",
    FolderPlus => "folder-plus",
    FolderMinus => "folder-minus",
    Stop => "stop",
    Copy => "copy",
    Archive => "archive",
    Star => "star",
    StarFilled => "star-filled",
    Appearance => "appearance",
    Keyboard => "keyboard",
    Plugin => "plugin",
    Info => "info",
    Delegate => "delegate",
    Update => "update",
    SidebarLeft => "sidebar-left",
    Node => "node",
    ArrowUpRight => "arrow-up-right",
    Stage => "stage",
    Unstage => "unstage",
    ArrowUp => "arrow-up",
    ArrowDown => "arrow-down",
    Note => "note",
    ToTop => "to-top",
    Grip => "grip",
    Mic => "mic",
    Sparkle => "sparkle",
    CheckCircle => "check-circle",
    Tune => "tune",
    Sun => "sun",
    Moon => "moon",
    Calendar => "calendar",
    Bell => "bell",
    Heart => "heart",
    HeartFilled => "heart-filled",
    Home => "home",
    Mail => "mail",
    Chat => "chat",
    Reply => "reply",
    Link => "link",
    Download => "download",
    Upload => "upload",
    Share => "share",
    Play => "play",
    Volume => "volume",
    VolumeMute => "volume-mute",
    Waveform => "waveform",
    Image => "image",
    Lock => "lock",
    Pin => "pin",
    Logout => "logout",
    User => "user",
    Users => "users",
    Grid => "grid",
    Layers => "layers",
    Bolt => "bolt",
    Flag => "flag",
    Tag => "tag",
    Block => "block",
    Help => "help",
    ZoomIn => "zoom-in",
    ZoomOut => "zoom-out",
    Sort => "sort",
    List => "list",
    Expand => "expand",
    Shrink => "shrink",
}

/// A clockwise quarter-turn rotation applied in code, so `chevron-up` / `chevron-left` come from
/// `chevron-down` / `chevron-right` without new SVG files (the kit contract: no new
/// SVGs). The rotation is around the icon center and affects painting only, not layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Rotation {
    #[default]
    None,
    Deg90,
    Deg180,
    Deg270,
}

impl Rotation {
    /// Clockwise angle in degrees.
    pub const fn degrees(self) -> f32 {
        match self {
            Rotation::None => 0.0,
            Rotation::Deg90 => 90.0,
            Rotation::Deg180 => 180.0,
            Rotation::Deg270 => 270.0,
        }
    }

    /// Applies the rotation to an svg element (a no-op for [`Rotation::None`]).
    pub fn apply(self, svg: Svg) -> Svg {
        match self {
            Rotation::None => svg,
            r => svg.with_transformation(Transformation::rotate(radians(r.degrees().to_radians()))),
        }
    }
}

impl Icon {
    /// This icon turned by `rotation` (see [`Rotation`]).
    pub const fn rotate(self, rotation: Rotation) -> RotatedIcon {
        RotatedIcon {
            icon: self,
            rotation,
        }
    }
}

/// An [`Icon`] plus a [`Rotation`]: `Icon::ChevronDown.rotate(Rotation::Deg180)` is chevron-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RotatedIcon {
    pub icon: Icon,
    pub rotation: Rotation,
}

impl RotatedIcon {
    /// Draws it at `size` logical px in `color`, using the active [`icon_set`].
    pub fn svg(self, size: f32, color: impl Into<Hsla>) -> Svg {
        icon_rotated(self.icon, self.rotation, size, color)
    }

    /// Draws it at `size` in `color` using an explicit [`IconSet`].
    pub fn svg_in(self, set: IconSet, size: impl IconSize, color: impl Into<Hsla>) -> Svg {
        icon_rotated_in(set, self.icon, size, color, self.rotation)
    }
}

/// An embedded icon from `set` drawn at `size` in `color`.
pub fn icon_in(set: IconSet, kind: Icon, size: impl IconSize, color: impl Into<Hsla>) -> Svg {
    svg()
        .path(kind.path_in(set))
        .flex_none()
        .size(size.into_pixels())
        .text_color(color)
}

/// [`icon_in`] turned by `rotation`.
pub fn icon_rotated_in(
    set: IconSet,
    kind: Icon,
    size: impl IconSize,
    color: impl Into<Hsla>,
    rotation: Rotation,
) -> Svg {
    rotation.apply(icon_in(set, kind, size, color))
}

/// [`icon`] turned by `rotation`, using the active [`icon_set`].
pub fn icon_rotated(icon_: Icon, rotation: Rotation, size: f32, color: impl Into<Hsla>) -> Svg {
    icon_rotated_in(icon_set(), icon_, size, color, rotation)
}

/// An embedded icon drawn at `size` logical px in `color`, using the active [`icon_set`].
///
/// ```ignore
/// mk_icons::icon(Icon::Terminal, 16.0, theme.colors.muted)
/// ```
pub fn icon(icon: Icon, size: f32, color: impl Into<Hsla>) -> Svg {
    icon_in(icon_set(), icon, size, color)
}

/// Any 16 px svg served by the app's `AssetSource` (a brand mark, for example), drawn like [`icon`].
///
/// ```ignore
/// mk_icons::icon_at("icons/brands/rust.svg", 16.0, theme.colors.muted)
/// ```
pub fn icon_at(path: impl Into<gpui::SharedString>, size: f32, color: impl Into<Hsla>) -> Svg {
    svg()
        .path(path)
        .flex_none()
        .size(px(size))
        .text_color(color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_in_resolves_both_sets() {
        assert_eq!(
            Icon::GitBranch.path_in(IconSet::Pixel),
            "icons/git-branch.svg"
        );
        assert_eq!(
            Icon::GitBranch.path_in(IconSet::Stroke),
            "icons-stroke/git-branch.svg"
        );
        assert_eq!(Icon::GitBranch.path(), "icons/git-branch.svg");
    }

    #[test]
    fn icon_set_roundtrip_and_default() {
        assert_eq!(IconSet::default(), IconSet::Pixel);
        let prev = icon_set();
        set_icon_set(IconSet::Stroke);
        assert_eq!(icon_set(), IconSet::Stroke);
        set_icon_set(IconSet::Pixel);
        assert_eq!(icon_set(), IconSet::Pixel);
        set_icon_set(prev);
    }
}

#[cfg(test)]
mod svg_rules {
    use super::*;
    use std::path::PathBuf;

    fn icons_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/icons")
    }

    /// Value of `key="..."` inside a tag.
    fn attr<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
        let pat = format!(" {key}=\"");
        let start = tag.find(&pat)? + pat.len();
        Some(&tag[start..start + tag[start..].find('"')?])
    }

    /// Icons drawn on a 10 x 10 grid (window controls and the review note marker).
    const SMALL: [&str; 5] = ["close", "minimize", "maximize", "restore", "note"];
    /// Older files that predate the `shape-rendering` rule (their rects are on the grid anyway).
    const NO_CRISP_ATTR: [&str; 14] = [
        "agents",
        "attention",
        "doctor",
        "edit",
        "folder-open",
        "note",
        "procs",
        "review",
        "send",
        "snippet",
        "task",
        "trash",
        "usage",
        "file-*",
    ];

    fn check(name: &str, svg: &str) {
        let mut tags = svg.split('<').skip(1).map(|t| t.split('>').next().unwrap());
        let root = tags.next().unwrap();
        assert!(
            root.starts_with("svg "),
            "{name}: first element must be <svg>"
        );
        let want = if SMALL.contains(&name) { 10 } else { 16 };
        assert_eq!(
            attr(root, "viewBox"),
            Some(format!("0 0 {want} {want}").as_str()),
            "{name}: viewBox"
        );
        assert_eq!(
            attr(root, "fill"),
            Some("#fff"),
            "{name}: fill must be white"
        );
        let legacy = NO_CRISP_ATTR.contains(&name)
            || (name.starts_with("file-") && NO_CRISP_ATTR.contains(&"file-*"));
        if !legacy {
            assert_eq!(
                attr(root, "shape-rendering"),
                Some("crispEdges"),
                "{name}: shape-rendering"
            );
        }
        let mut rects = 0;
        for tag in tags {
            if tag.trim() == "/svg" {
                continue;
            }
            assert!(
                tag.starts_with("rect "),
                "{name}: only <rect> children, got <{tag}>"
            );
            rects += 1;
            let n = |k: &str| -> i32 {
                attr(tag, k)
                    .unwrap_or_else(|| panic!("{name}: rect without {k}"))
                    .parse()
                    .unwrap_or_else(|_| panic!("{name}: {k} is not an integer in <{tag}>"))
            };
            let (x, y, w, h) = (n("x"), n("y"), n("width"), n("height"));
            assert!(w > 0 && h > 0, "{name}: empty rect <{tag}>");
            assert!(
                x >= 0 && y >= 0 && x + w <= want && y + h <= want,
                "{name}: rect outside 0..{want}: <{tag}>"
            );
            for banned in ["stroke", "opacity", "transform", " rx=", " ry="] {
                assert!(!tag.contains(banned), "{name}: `{banned}` is not allowed");
            }
        }
        assert!(rects > 0, "{name}: no rects");
        for banned in ["<path", "<circle", "<g", "gradient", "<polygon", "<line"] {
            assert!(!svg.contains(banned), "{name}: `{banned}` is not allowed");
        }
    }

    #[test]
    fn every_icon_variant_has_a_svg_file() {
        let mut seen = std::collections::HashSet::new();
        for icon in Icon::ALL {
            assert!(
                seen.insert(icon.name()),
                "duplicate icon name {}",
                icon.name()
            );
            let file = icons_dir().join(format!("{}.svg", icon.name()));
            assert!(file.is_file(), "{} missing", file.display());
        }
    }

    #[test]
    fn every_icon_svg_follows_the_pixel_rules() {
        let mut count = 0;
        for entry in std::fs::read_dir(icons_dir()).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "svg") {
                continue;
            }
            let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
            check(&name, &std::fs::read_to_string(&path).unwrap());
            count += 1;
        }
        assert!(count >= Icon::ALL.len(), "only {count} svg files found");
    }
}
