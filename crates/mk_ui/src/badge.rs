//! `Badge`: a static, non-interactive capsule label for counts and states ("47 archivos",
//! "Borrador", "3 nuevos").
//!
//! [`Chip`](crate::Chip) is a 32 px interactive control and [`StatusPill`](crate::StatusPill) a
//! clickable dropdown trigger; a badge is neither. It paints a tinted capsule, takes no
//! focus, has no hitbox of its own (hover and the wheel pass through to whatever is behind it)
//! and never animates, so it costs no frames.
//!
//! Tones follow the theme: [`BadgeTone::Neutral`] (`surface_3` + `muted`), [`BadgeTone::Accent`]
//! (the selection pair, `selected_fill()` / `on_selected()`), and the status colours
//! ([`BadgeTone::Success`], [`BadgeTone::Warning`], [`BadgeTone::Error`]) as a 16 % tint of the
//! colour with the colour itself as text.
//!
//! ```ignore
//! Badge::new(&theme, "47 archivos")
//! Badge::new(&theme, "Borrador").tone(BadgeTone::Warning).dot(true)
//! Badge::new(&theme, "12").size(BadgeSize::Sm).mono(true)
//! ```

use gpui::{
    App, IntoElement, ParentElement, RenderOnce, Rgba, SharedString, Styled, Window, div,
    prelude::*, px,
};
use mk_icons::{Icon, icon};
use mk_theme::Theme;

/// Colour family of a [`Badge`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BadgeTone {
    /// `surface_3` fill, `muted` text (default).
    #[default]
    Neutral,
    /// The selection pair of the theme.
    Accent,
    /// `success` tint.
    Success,
    /// `warning` tint.
    Warning,
    /// `error` tint.
    Error,
}

/// Height and type size of a [`Badge`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BadgeSize {
    /// 18 px high, 11 px text (counters next to a title).
    Sm,
    /// 22 px high, 12 px text (default).
    #[default]
    Md,
}

impl BadgeSize {
    /// Height in px.
    pub const fn height(self) -> f32 {
        match self {
            Self::Sm => 18.0,
            Self::Md => 22.0,
        }
    }

    const fn text(self) -> f32 {
        match self {
            Self::Sm => 11.0,
            Self::Md => 12.0,
        }
    }

    const fn pad_x(self) -> f32 {
        match self {
            Self::Sm => 7.0,
            Self::Md => 9.0,
        }
    }
}

/// `(fill, text)` of `tone` in `theme`.
pub fn badge_colors(theme: &Theme, tone: BadgeTone) -> (Rgba, Rgba) {
    let c = theme.colors;
    let tint = |color: Rgba| (Rgba { a: 0.16, ..color }, color);
    match tone {
        BadgeTone::Neutral => (c.surface_3, c.muted),
        BadgeTone::Accent => (theme.selected_fill(), theme.on_selected()),
        BadgeTone::Success => tint(c.success),
        BadgeTone::Warning => tint(c.warning),
        BadgeTone::Error => tint(c.error),
    }
}

/// A static capsule label (see the [module docs](self)).
#[derive(IntoElement)]
pub struct Badge {
    theme: Theme,
    label: SharedString,
    tone: BadgeTone,
    size: BadgeSize,
    icon: Option<Icon>,
    dot: bool,
    mono: bool,
}

impl Badge {
    /// A neutral, medium badge with `label`.
    pub fn new(theme: &Theme, label: impl Into<SharedString>) -> Self {
        Self {
            theme: *theme,
            label: label.into(),
            tone: BadgeTone::Neutral,
            size: BadgeSize::Md,
            icon: None,
            dot: false,
            mono: false,
        }
    }

    /// Colour family (default [`BadgeTone::Neutral`]).
    pub fn tone(mut self, tone: BadgeTone) -> Self {
        self.tone = tone;
        self
    }

    /// Height preset (default [`BadgeSize::Md`]).
    pub fn size(mut self, size: BadgeSize) -> Self {
        self.size = size;
        self
    }

    /// A 12 px glyph before the label.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A 6 px dot in the text colour before the label (a state marker; ignored with an icon).
    pub fn dot(mut self, dot: bool) -> Self {
        self.dot = dot;
        self
    }

    /// Digits in the code font: counters that change keep their width steady.
    pub fn mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }
}

impl RenderOnce for Badge {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let ty = self.theme.typography;
        let (bg, fg) = badge_colors(&self.theme, self.tone);
        let h = self.size.height();
        div()
            .flex_none()
            .h(px(h))
            .px(px(self.size.pad_x()))
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(5.0))
            .rounded(px(h / 2.0))
            .bg(bg)
            .text_color(fg)
            .font_family(if self.mono {
                ty.mono_family
            } else {
                ty.ui_family
            })
            .text_size(px(self.size.text()))
            .font_weight(gpui::FontWeight::MEDIUM)
            .line_height(px(self.size.text() + 4.0))
            .whitespace_nowrap()
            .when_some(self.icon, |d, ic| {
                d.child(div().flex_none().child(icon(ic, 12.0, fg)))
            })
            .when(self.icon.is_none() && self.dot, |d| {
                d.child(div().flex_none().size(px(6.0)).rounded_full().bg(fg))
            })
            .child(self.label)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::motion::testing::{assert_idle, reduced_motion_override};
    use crate::testing;

    struct Host;

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            div()
                .p(px(12.0))
                .flex()
                .flex_row()
                .gap(px(8.0))
                .child(Badge::new(&t, "47 archivos"))
                .child(
                    Badge::new(&t, "Borrador")
                        .tone(BadgeTone::Warning)
                        .dot(true),
                )
                .child(Badge::new(&t, "12").size(BadgeSize::Sm).mono(true))
                .child(
                    Badge::new(&t, "Error")
                        .tone(BadgeTone::Error)
                        .icon(Icon::Close),
                )
        }
    }

    #[test]
    fn tones_use_theme_colours() {
        let t = Theme::dark();
        let (bg, fg) = badge_colors(&t, BadgeTone::Neutral);
        assert_eq!((bg, fg), (t.colors.surface_3, t.colors.muted));
        let (bg, fg) = badge_colors(&t, BadgeTone::Success);
        assert_eq!(fg, t.colors.success);
        assert!((bg.a - 0.16).abs() < 1e-6);
        let (bg, fg) = badge_colors(&t, BadgeTone::Accent);
        assert_eq!((bg, fg), (t.selected_fill(), t.on_selected()));
    }

    #[gpui::test]
    fn a_badge_is_static_and_never_asks_for_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let (_h, vcx) = testing::open_window(cx, |_, _| Host);
        vcx.run_until_parked();
        assert_idle(vcx);
    }
}
