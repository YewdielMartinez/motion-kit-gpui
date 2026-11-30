//! Interaction state colours (Material state layer), the disabled opacity and elevation.

use gpui::Rgba;

/// Opacity of a disabled control: the 0.38 the web kit's CSS paints (`button.css`, `switch.css`,
/// `field.css`). Disabled controls also drop their click handler and focus.
///
/// ```ignore
/// div().when(disabled, |d| d.opacity(mk_ui::DISABLED_OPACITY))
/// ```
pub const DISABLED_OPACITY: f32 = 0.38;

/// Alpha of the state layer on hover (the content colour at 8 % over the fill).
pub const HOVER_LAYER: f32 = 0.08;
/// Alpha of the state layer with keyboard focus (10 %).
pub const FOCUS_LAYER: f32 = 0.10;
/// Alpha of the state layer while pressed (10 %).
pub const PRESS_LAYER: f32 = 0.10;

/// The interaction state of a control, for [`state_layer`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Interaction {
    #[default]
    Rest,
    Hover,
    Focus,
    Press,
}

impl Interaction {
    /// Alpha of the state layer for this state (0, 8 % or 10 %).
    pub const fn layer_alpha(self) -> f32 {
        match self {
            Interaction::Rest => 0.0,
            Interaction::Hover => HOVER_LAYER,
            Interaction::Focus => FOCUS_LAYER,
            Interaction::Press => PRESS_LAYER,
        }
    }
}

/// The Material state layer: `fg` (the control's content colour) painted at 8 % (hover) or 10 %
/// (focus, press) over the fill `bg`. Instant, no tween (the web does the same). The result keeps
/// `bg`'s alpha, so it also works on a translucent fill.
///
/// ```
/// use mk_theme::Theme;
/// use mk_ui::motion::{Interaction, state_layer};
/// let c = Theme::dark().colors;
/// let hover = state_layer(c.text, c.surface_2, Interaction::Hover);
/// assert_eq!(state_layer(c.text, c.surface_2, Interaction::Rest), c.surface_2);
/// assert_ne!(hover, c.surface_2);
/// // div().bg(rest).hover(|s| s.bg(hover)).active(|s| s.bg(state_layer(fg, bg, Interaction::Press)))
/// ```
pub fn state_layer(fg: Rgba, bg: Rgba, state: Interaction) -> Rgba {
    let a = state.layer_alpha() * fg.a.clamp(0.0, 1.0);
    if a <= 0.0 {
        return bg;
    }
    let mix = |f: f32, b: f32| f * a + b * (1.0 - a);
    Rgba {
        r: mix(fg.r, bg.r),
        g: mix(fg.g, bg.g),
        b: mix(fg.b, bg.b),
        a: bg.a,
    }
}

/// Elevation: the web kit's `--mk-shadow` and `--mk-shadow-soft` as gpui shadows.
///
/// Three layers `(x, y, blur, alpha)` from [`mk_theme::tokens::shadow`], in the theme's shadow
/// colour ([`MkRoles::shadow_color`](mk_theme::MkRoles::shadow_color)). On dark themes they barely
/// show and on OLED not at all: there the tone (`surface_2`/`surface_3`) and the `outline_soft`
/// border carry the elevation.
///
/// ```
/// use mk_theme::Theme;
/// let layers = mk_ui::motion::elevation::shadow(&Theme::light());
/// assert_eq!(layers.len(), 3);
/// // div().shadow(layers)
/// ```
pub mod elevation {
    use gpui::{BoxShadow, Hsla, point, px};
    use mk_theme::{Theme, rgb, tokens};

    fn layers(theme: &Theme, spec: &[(f32, f32, f32, f32)]) -> Vec<BoxShadow> {
        let base: Hsla = rgb(theme.mk_roles().shadow_color).into();
        spec.iter()
            .map(|&(x, y, blur, alpha)| BoxShadow {
                color: Hsla { a: alpha, ..base },
                offset: point(px(x), px(y)),
                blur_radius: px(blur),
                spread_radius: px(0.0),
            })
            .collect()
    }

    /// `--mk-shadow`: floating surfaces (menus, popovers, dialogs).
    pub fn shadow(theme: &Theme) -> Vec<BoxShadow> {
        layers(theme, &tokens::shadow::SHADOW)
    }

    /// `--mk-shadow-soft`: cards and resting raised surfaces.
    pub fn shadow_soft(theme: &Theme) -> Vec<BoxShadow> {
        layers(theme, &tokens::shadow::SHADOW_SOFT)
    }
}
