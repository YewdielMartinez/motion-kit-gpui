//! Embedded asset source: every icon of the set, served to gpui by path (`icons/<name>.svg`
//! and `icons-stroke/<name>.svg`).
//!
//! ```ignore
//! Application::new().with_assets(mk_icons::Assets).run(|cx| { /* ... */ });
//! ```
//!
//! An app that has assets of its own (a logo, brand marks) wraps this source: ask
//! [`Assets::get`] first and fall back to its own table.

use std::borrow::Cow;

use anyhow::Result;
use gpui::{AssetSource, SharedString};

macro_rules! asset {
    ($name:literal) => {
        (
            concat!("icons/", $name, ".svg"),
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/icons/",
                $name,
                ".svg"
            ))
            .as_slice(),
        )
    };
}

macro_rules! stroke_asset {
    ($name:literal) => {
        (
            concat!("icons-stroke/", $name, ".svg"),
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/icons-stroke/",
                $name,
                ".svg"
            ))
            .as_slice(),
        )
    };
}

macro_rules! ui_assets {
    ($($name:literal),* $(,)?) => {
        [
            $(asset!($name), stroke_asset!($name),)*
        ]
    };
}

const UI_ASSETS: &[(&str, &[u8])] = &ui_assets!(
    "agents",
    "alert",
    "appearance",
    "archive",
    "arrow-down",
    "arrow-up",
    "arrow-up-right",
    "attention",
    "bell",
    "block",
    "bolt",
    "calendar",
    "chat",
    "check",
    "check-circle",
    "chevron-down",
    "chevron-right",
    "close",
    "copy",
    "delegate",
    "doctor",
    "dots",
    "download",
    "edit",
    "expand",
    "files",
    "flag",
    "folder",
    "folder-minus",
    "folder-open",
    "folder-plus",
    "git-branch",
    "grid",
    "grip",
    "heart",
    "heart-filled",
    "help",
    "history",
    "home",
    "image",
    "info",
    "keyboard",
    "layers",
    "layout",
    "link",
    "list",
    "lock",
    "logout",
    "mail",
    "map",
    "maximize",
    "mic",
    "minimize",
    "moon",
    "node",
    "note",
    "pin",
    "play",
    "plugin",
    "plus",
    "procs",
    "reply",
    "restore",
    "review",
    "search",
    "send",
    "settings",
    "share",
    "shrink",
    "sidebar-left",
    "snippet",
    "sort",
    "sparkle",
    "stage",
    "star",
    "star-filled",
    "stop",
    "sun",
    "tag",
    "task",
    "terminal",
    "to-top",
    "trash",
    "tune",
    "unstage",
    "update",
    "upload",
    "usage",
    "user",
    "users",
    "volume",
    "volume-mute",
    "waveform",
    "zoom-in",
    "zoom-out",
);

const FILE_ASSETS: &[(&str, &[u8])] = &[
    asset!("file-code"),
    asset!("file-config"),
    asset!("file-css"),
    asset!("file-generic"),
    asset!("file-go"),
    asset!("file-html"),
    asset!("file-image"),
    asset!("file-js"),
    asset!("file-json"),
    asset!("file-lock"),
    asset!("file-markdown"),
    asset!("file-python"),
    asset!("file-rust"),
    asset!("file-shell"),
    asset!("file-ts"),
];

/// Every embedded file: `(asset path, bytes)`.
pub const ASSETS: &[(&str, &[u8])] = &{
    let mut all: [(&str, &[u8]); 205] = [("", &[]); 205];
    let mut i = 0;
    while i < UI_ASSETS.len() {
        all[i] = UI_ASSETS[i];
        i += 1;
    }
    let mut j = 0;
    while j < FILE_ASSETS.len() {
        all[i + j] = FILE_ASSETS[j];
        j += 1;
    }
    all
};

/// The embedded icon source.
pub struct Assets;

impl Assets {
    /// The bytes of the asset at `path` (`"icons/check.svg"` or `"icons-stroke/check.svg"`), if
    /// the set has it.
    pub fn get(path: &str) -> Option<&'static [u8]> {
        ASSETS.iter().find(|(p, _)| *p == path).map(|(_, d)| *d)
    }
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(Self::get(path).map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ASSETS
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::IconSet;
    use std::path::PathBuf;

    #[test]
    fn every_icon_and_file_icon_is_embedded() {
        for icon in crate::Icon::ALL {
            for set in [IconSet::Pixel, IconSet::Stroke] {
                let path = icon.path_in(set);
                assert!(Assets.load(path).unwrap().is_some(), "{path} missing");
            }
            let compat_path = icon.path();
            assert!(
                Assets.load(&compat_path).unwrap().is_some(),
                "{compat_path} missing"
            );
        }
        for fi in crate::FileIcon::ALL {
            let path = fi.path();
            assert!(Assets.load(&path).unwrap().is_some(), "{path} missing");
        }
    }

    #[test]
    fn no_embedded_file_is_orphaned() {
        let known: std::collections::HashSet<String> = crate::Icon::ALL
            .iter()
            .flat_map(|i| {
                [
                    i.path_in(IconSet::Pixel).to_owned(),
                    i.path_in(IconSet::Stroke).to_owned(),
                ]
            })
            .chain(crate::FileIcon::ALL.iter().map(|f| f.path()))
            .collect();
        for (path, _) in ASSETS {
            assert!(
                known.contains(*path),
                "{path} has no Icon / FileIcon variant"
            );
        }
        assert_eq!(known.len(), ASSETS.len());
    }

    #[test]
    fn svg_stroke_rules() {
        let stroke_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/icons-stroke");
        let mut on_disk = std::collections::HashSet::new();

        for entry in std::fs::read_dir(&stroke_dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "svg") {
                continue;
            }
            let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
            let content = std::fs::read_to_string(&path).unwrap();
            assert!(
                !content.trim().is_empty(),
                "{name}: stroke svg must not be empty"
            );
            assert!(
                content.contains("<svg ") && content.contains("</svg>"),
                "{name}: must contain <svg ...>...</svg>"
            );
            assert!(
                content.contains(r#"viewBox="0 0 24 24""#),
                "{name}: must have viewBox=\"0 0 24 24\""
            );
            assert!(
                content.contains(r#"width="24""#) && content.contains(r#"height="24""#),
                "{name}: must have width=\"24\" height=\"24\""
            );
            assert!(
                content.contains(r##"stroke="#fff""##) || content.contains(r##"fill="#fff""##),
                "{name}: must use white stroke or fill (#fff) so GPUI can tint it"
            );
            assert!(
                !content.contains("currentColor"),
                "{name}: currentColor is forbidden (use #fff)"
            );
            for banned in ["<script", "javascript:", "xlink:href", "href=", "<image"] {
                assert!(
                    !content.contains(banned),
                    "{name}: `{banned}` is forbidden in stroke svg"
                );
            }
            // Allow only the standard SVG XMLNS URL, forbid any other external http(s) reference.
            let stripped = content.replace("http://www.w3.org/2000/svg", "");
            assert!(
                !stripped.contains("http://") && !stripped.contains("https://"),
                "{name}: external URLs are forbidden in stroke svg"
            );
            let has_shape = [
                "<path",
                "<rect",
                "<circle",
                "<line",
                "<polyline",
                "<polygon",
                "<ellipse",
            ]
            .iter()
            .any(|tag| content.contains(tag));
            assert!(has_shape, "{name}: stroke svg has no vector shape element");
            on_disk.insert(name);
        }

        for icon in crate::Icon::ALL {
            assert!(
                on_disk.contains(icon.name()),
                "icons-stroke/{}.svg missing for Icon::{:?}",
                icon.name(),
                icon
            );
        }
        assert_eq!(
            on_disk.len(),
            crate::Icon::ALL.len(),
            "orphan files in assets/icons-stroke/"
        );
    }
}
