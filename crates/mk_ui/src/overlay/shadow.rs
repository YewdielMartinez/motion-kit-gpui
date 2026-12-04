//! The drop shadow of each overlay surface, as the web stylesheets write it (`--mk-shadow-color`
//! is black). They live here and not in `mk_theme::tokens` (generated from the web tokens, which
//! do not name them: each component's CSS does).

use gpui::{BoxShadow, Rgba, point, px};

/// One `box-shadow: 0 <y> <blur> <spread> rgb(0 0 0 / <alpha>)` layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OverlayShadow {
    pub(crate) y: f32,
    pub(crate) blur: f32,
    pub(crate) spread: f32,
    pub(crate) alpha: f32,
}

impl OverlayShadow {
    const fn new(y: f32, blur: f32, spread: f32, alpha: f32) -> Self {
        Self {
            y,
            blur,
            spread,
            alpha,
        }
    }

    /// The layer with its alpha multiplied by `strength` (`0..=1`, a surface fading in or out).
    pub(crate) fn layer(self, strength: f32) -> BoxShadow {
        BoxShadow {
            color: Rgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: self.alpha * strength.clamp(0.0, 1.0),
            }
            .into(),
            offset: point(px(0.0), px(self.y)),
            blur_radius: px(self.blur),
            spread_radius: px(self.spread),
        }
    }

    /// [`OverlayShadow::layer`] as the one-element list `Styled::shadow` takes.
    pub(crate) fn layers(self, strength: f32) -> Vec<BoxShadow> {
        vec![self.layer(strength)]
    }
}

/// Menu and select menus: `0 16px 48px -12px / .35` (`menu.css` `--mk-menu-shadow`).
pub(crate) const MENU: OverlayShadow = OverlayShadow::new(16.0, 48.0, -12.0, 0.35);
/// Popover: the same `0 16px 48px -12px` at 35 % of the shadow colour (`popover.css`).
pub(crate) const POPOVER: OverlayShadow = MENU;
/// Tooltip bubble: `0 8px 24px -10px` at 45 % (`tooltip.css`).
pub(crate) const TOOLTIP: OverlayShadow = OverlayShadow::new(8.0, 24.0, -10.0, 0.45);
/// Dialog and drawer: `0 24px 64px -16px / .35` (`dialog.css` `--mk-dialog-shadow`,
/// `drawer.css` falls back to it).
pub(crate) const DIALOG: OverlayShadow = OverlayShadow::new(24.0, 64.0, -16.0, 0.35);
/// Toast card: `0 12px 32px -12px / .35` (`toast.css`).
pub(crate) const TOAST: OverlayShadow = OverlayShadow::new(12.0, 32.0, -12.0, 0.35);
/// Command palette panel: `0 30px 60px -20px / .35` (`command-search.css`).
pub(crate) const COMMAND: OverlayShadow = OverlayShadow::new(30.0, 60.0, -20.0, 0.35);
