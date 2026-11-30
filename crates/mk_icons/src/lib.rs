//! motion-kit-gpui pixel-art icon set.
//!
//! Every icon is a 16 x 16 grid of 1 px `<rect>`s (a 10 x 10 grid for the window controls and the
//! note marker), white fill, `shape-rendering="crispEdges"`: gpui tints it through `text_color`, so
//! one file serves every theme. The rules are enforced by the `svg_rules` tests of [`icon`].
//!
//! ```ignore
//! use mk_icons::{Icon, icon};
//!
//! Application::new().with_assets(mk_icons::Assets).run(|cx| {
//!     // ... in a view:
//!     icon(Icon::Search, 16.0, theme.colors.muted)
//! });
//! ```
//!
//! * [`Icon`] / [`icon`] / [`icon_rotated`]: the UI icons, with code-side [`Rotation`].
//! * [`FileIcon`]: file-type icons picked by file name (`FileIcon::for_name("main.rs")`).
//! * [`icon_at`]: draw any other 16 px svg your own `AssetSource` serves (brand marks).
//! * [`Assets`]: the embedded `AssetSource` for all of the above.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

mod assets;
mod file_icon;
mod icon;

pub use assets::{ASSETS, Assets};
pub use file_icon::{FileIcon, file_icon};
pub use icon::{Icon, RotatedIcon, Rotation, icon, icon_at, icon_rotated};
