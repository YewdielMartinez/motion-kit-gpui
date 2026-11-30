//! Embedded asset source: every icon of the set, served to gpui by path (`icons/<name>.svg`).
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

/// Every embedded file: `(asset path, bytes)`.
pub const ASSETS: &[(&str, &[u8])] = &[
    asset!("agents"),
    asset!("alert"),
    asset!("appearance"),
    asset!("archive"),
    asset!("arrow-down"),
    asset!("arrow-up"),
    asset!("arrow-up-right"),
    asset!("attention"),
    asset!("check"),
    asset!("chevron-down"),
    asset!("chevron-right"),
    asset!("close"),
    asset!("copy"),
    asset!("delegate"),
    asset!("doctor"),
    asset!("dots"),
    asset!("edit"),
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
    asset!("files"),
    asset!("folder"),
    asset!("folder-minus"),
    asset!("folder-open"),
    asset!("folder-plus"),
    asset!("git-branch"),
    asset!("history"),
    asset!("info"),
    asset!("keyboard"),
    asset!("layout"),
    asset!("map"),
    asset!("maximize"),
    asset!("minimize"),
    asset!("node"),
    asset!("note"),
    asset!("plugin"),
    asset!("plus"),
    asset!("procs"),
    asset!("restore"),
    asset!("review"),
    asset!("search"),
    asset!("send"),
    asset!("settings"),
    asset!("sidebar-left"),
    asset!("snippet"),
    asset!("stage"),
    asset!("star"),
    asset!("star-filled"),
    asset!("stop"),
    asset!("task"),
    asset!("terminal"),
    asset!("trash"),
    asset!("unstage"),
    asset!("update"),
    asset!("usage"),
];

/// The embedded icon source.
pub struct Assets;

impl Assets {
    /// The bytes of the asset at `path` (`"icons/check.svg"`), if the set has it.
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

    #[test]
    fn every_icon_and_file_icon_is_embedded() {
        for icon in crate::Icon::ALL {
            let path = icon.path();
            assert!(Assets.load(&path).unwrap().is_some(), "{path} missing");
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
            .map(|i| i.path())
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
}
