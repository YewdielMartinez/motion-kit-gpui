//! motion-kit-gpui icon set in two styles: 16 × 16 pixel-art (`IconSet::Pixel`) and 24 × 24
//! vector stroke (`IconSet::Stroke`).
//!
//! Pixel-art icons are 16 × 16 grids of 1 px `<rect>`s (10 × 10 for the window controls and the
//! note marker), white fill, `shape-rendering="crispEdges"`. Stroke icons are 24 × 24 vector paths
//! with white stroke/fill. Both are tinted by GPUI through `text_color`, so one file serves every
//! theme. The rules are enforced by `svg_rules` ([`icon`]) and `svg_stroke_rules` ([`assets`]).
//!
//! ```ignore
//! use mk_icons::{Icon, IconSet, icon, icon_in};
//!
//! Application::new().with_assets(mk_icons::Assets).run(|cx| {
//!     // ... in a view:
//!     icon(Icon::Search, 16.0, theme.colors.muted);
//!     icon_in(IconSet::Stroke, Icon::Search, 20.0, theme.colors.muted);
//! });
//! ```
//!
//! * [`Icon`] / [`IconSet`] / [`icon`] / [`icon_in`] / [`icon_rotated`] / [`icon_rotated_in`]:
//!   UI icons, with global default (`icon_set` / `set_icon_set`) and code-side [`Rotation`].
//! * [`FileIcon`]: file-type icons picked by file name (`FileIcon::for_name("main.rs")`).
//! * [`icon_at`]: draw any other svg your own `AssetSource` serves (brand marks).
//! * [`Assets`]: the embedded `AssetSource` for all of the above.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

mod assets;
mod file_icon;
mod icon;

pub use assets::{ASSETS, Assets};
pub use file_icon::{FileIcon, file_icon};
pub use icon::{
    Icon, IconSet, IconSize, RotatedIcon, Rotation, icon, icon_at, icon_in, icon_rotated,
    icon_rotated_in, icon_set, set_icon_set,
};
