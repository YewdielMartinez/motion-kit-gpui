//! The web kit's 19 palettes (Material 3, light and dark) and its `--mk-*` semantic layer.
//!
//! The data is generated into [`crate::tokens::palettes`] by `scripts/gen-themes.mjs`. This module
//! maps it onto `mk_theme`:
//!
//! - [`Theme::from_palette`] builds a [`Theme`] from a palette (the `Colors` fields map 1:1 onto the
//!   Material 3 roles, see the table in `docs/teoria-de-diseno.md`);
//! - [`MkRoles`] is the web kit's semantic layer (`--mk-bg`, `--mk-surface-1..5`, `--mk-accent-soft`...),
//!   with the roles `Colors` does not carry (soft containers, secondary, error container, inverse).
//!
//! Naming note: `mk_theme` counts surfaces from 0 (`surface_0..surface_4`), the web kit from 1
//! (`--mk-surface-1..5`). Both are the five Material 3 surface containers, lowest to highest.

use crate::{Colors, Mode, Rgba, Theme, blend, contrast_ratio, hex_of, rgb};

pub use crate::tokens::{M3Roles, PaletteId};

/// One palette of the web kit (`data-mk-theme="<slug>"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub id: PaletteId,
    /// `data-mk-theme` value (`"oled"`, `"pastel-pink"`...).
    pub slug: &'static str,
    /// Display name from `theme/presets.ts`.
    pub name: &'static str,
    /// Representative colour (swatch / generator seed), `0xRRGGBB`.
    pub seed: u32,
    /// Hidden from the web kit's default theme picker (still available by id).
    pub hidden: bool,
    pub light: M3Roles,
    pub dark: M3Roles,
}

impl Palette {
    /// The roles of a mode (`Oled` uses the dark roles: the black palette is [`PaletteId::Oled`]).
    pub const fn roles(&self, mode: Mode) -> &M3Roles {
        match mode {
            Mode::Light => &self.light,
            Mode::Dark | Mode::Oled => &self.dark,
        }
    }

    /// Looks a palette up by its `data-mk-theme` slug (case-insensitive).
    pub fn by_slug(slug: &str) -> Option<&'static Palette> {
        crate::tokens::palettes::ALL
            .iter()
            .find(|p| p.slug.eq_ignore_ascii_case(slug.trim()))
    }

    /// Every palette, in the web kit's order.
    pub fn all() -> &'static [Palette] {
        &crate::tokens::palettes::ALL
    }
}

/// The web kit's semantic colour layer (`tokens.css`: `--mk-*` over the Material 3 roles), as
/// `0xRRGGBB`. Field names drop the `--mk-` prefix; `surface_1..surface_5` keep the web numbering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MkRoles {
    pub bg: u32,
    pub surface: u32,
    pub surface_1: u32,
    pub surface_2: u32,
    pub surface_3: u32,
    pub surface_4: u32,
    pub surface_5: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub accent_soft: u32,
    pub on_accent_soft: u32,
    pub secondary_soft: u32,
    pub on_secondary_soft: u32,
    pub outline: u32,
    pub outline_soft: u32,
    pub error: u32,
    pub on_error: u32,
    pub error_soft: u32,
    pub on_error_soft: u32,
    pub scrim: u32,
    pub shadow_color: u32,
    /// `--mk-glass-inverse` = text at 86 % (straight alpha 0.86 over whatever is behind).
    pub glass_inverse: u32,
    /// `--mk-on-glass-inverse` = bg.
    pub on_glass_inverse: u32,
}

/// Alpha of `--mk-glass-inverse` (`color-mix(in srgb, var(--mk-text) 86%, transparent)`).
pub const GLASS_INVERSE_ALPHA: f32 = 0.86;

impl MkRoles {
    /// `tokens.css`: the `--mk-*` layer computed from the Material 3 roles.
    pub const fn from_m3(r: &M3Roles) -> Self {
        Self {
            bg: r.background,
            surface: r.surface,
            surface_1: r.surface_container_lowest,
            surface_2: r.surface_container_low,
            surface_3: r.surface_container,
            surface_4: r.surface_container_high,
            surface_5: r.surface_container_highest,
            text: r.on_surface,
            muted: r.on_surface_variant,
            accent: r.primary,
            on_accent: r.on_primary,
            accent_soft: r.primary_container,
            on_accent_soft: r.on_primary_container,
            secondary_soft: r.secondary_container,
            on_secondary_soft: r.on_secondary_container,
            outline: r.outline,
            outline_soft: r.outline_variant,
            error: r.error,
            on_error: r.on_error,
            error_soft: r.error_container,
            on_error_soft: r.on_error_container,
            scrim: r.scrim,
            shadow_color: r.shadow,
            glass_inverse: r.on_surface,
            on_glass_inverse: r.background,
        }
    }

    /// The `--mk-*` layer of a [`Theme`] that was not built from a palette (`Theme::dark()` and
    /// friends): the roles `Colors` carries map straight across, the soft containers are derived the
    /// way Selachi's landing overrides them on top of the `oled` palette
    /// (`--mk-accent-soft: color-mix(accent 18 %, surface-3)` in dark, `accent 14 %` over white in
    /// light) and the error container comes from the mode's Material 3 defaults.
    pub fn from_theme(theme: &Theme) -> Self {
        let c = &theme.colors;
        let h = |v: Rgba| hex_of(v);
        let light = theme.mode == Mode::Light;
        let accent_soft = if light {
            blend(h(c.accent), 0xFFFFFF, 0.14)
        } else {
            blend(h(c.accent), h(c.surface_2), 0.18)
        };
        let secondary_soft = if light {
            blend(h(c.muted), h(c.surface_2), 0.10)
        } else {
            blend(h(c.muted), h(c.surface_3), 0.10)
        };
        let (on_error, error_soft, on_error_soft) = if light {
            (0xFFFFFF, 0xFFDAD6, 0x410002)
        } else {
            (0x690005, 0x93000A, 0xFFDAD6)
        };
        Self {
            bg: h(c.bg),
            surface: h(c.bg),
            surface_1: h(c.surface_0),
            surface_2: h(c.surface_1),
            surface_3: h(c.surface_2),
            surface_4: h(c.surface_3),
            surface_5: h(c.surface_4),
            text: h(c.text),
            muted: h(c.muted),
            accent: h(c.accent),
            on_accent: h(c.on_accent),
            accent_soft,
            on_accent_soft: h(c.text),
            secondary_soft,
            on_secondary_soft: h(c.text),
            outline: h(c.outline),
            outline_soft: h(c.outline_soft),
            error: h(c.error),
            on_error,
            error_soft,
            on_error_soft,
            scrim: h(c.scrim),
            shadow_color: 0x000000,
            glass_inverse: h(c.text),
            on_glass_inverse: h(c.bg),
        }
    }
}

impl Theme {
    /// A theme from one of the web kit's palettes.
    ///
    /// `Colors` gets the palette's roles (bg, five surfaces, text, muted, outlines, accent / on-accent,
    /// error, scrim colour). What the web kit does not define keeps the mode's `mk_theme` value:
    /// `success` / `warning` / `info` (+ inks), `glass`, the scrim alpha and the terminal ANSI colours.
    /// The action colour (`accent_strong` + hover / press / gradient / label) is derived from the
    /// palette's primary as [`Theme::with_accent`] does; the terminal background follows `surface_0`.
    ///
    /// `Mode::Oled` uses the palette's dark roles (pick [`PaletteId::Oled`] for pure black).
    pub fn from_palette(id: PaletteId, mode: Mode) -> Self {
        let r = id.palette().roles(mode);
        let base = Self::for_mode(mode);
        let mut theme = base;
        let scrim_alpha = base.colors.scrim.a;
        theme.colors = Colors {
            bg: rgb(r.background),
            surface_0: rgb(r.surface_container_lowest),
            surface_1: rgb(r.surface_container_low),
            surface_2: rgb(r.surface_container),
            surface_3: rgb(r.surface_container_high),
            surface_4: rgb(r.surface_container_highest),
            text: rgb(r.on_surface),
            muted: rgb(r.on_surface_variant),
            outline: rgb(r.outline),
            outline_soft: rgb(r.outline_variant),
            error: rgb(r.error),
            scrim: Rgba {
                a: scrim_alpha,
                ..rgb(r.scrim)
            },
            ..base.colors
        };
        theme.terminal.background = r.surface_container_lowest;
        theme.terminal.foreground = r.on_surface;
        // Same cursor rule as with_accent: the mode's own cursor unless the primary is visible.
        theme.terminal.cursor = base.terminal.cursor;
        let mut theme = theme.apply_accent(r.primary, true);
        theme.colors.on_accent = rgb(r.on_primary);
        if contrast_ratio(theme.terminal.cursor, theme.terminal.background) < 3.0 {
            theme.terminal.cursor = r.on_surface;
        }
        theme.palette = Some(id);
        theme
    }

    /// [`Theme::from_palette`] by `data-mk-theme` slug; `None` for an unknown slug.
    pub fn from_palette_slug(slug: &str, mode: Mode) -> Option<Self> {
        Palette::by_slug(slug).map(|p| Self::from_palette(p.id, mode))
    }

    /// The web kit's `--mk-*` semantic layer for this theme (see [`MkRoles::from_theme`]).
    pub fn mk_roles(&self) -> MkRoles {
        MkRoles::from_theme(self)
    }

    /// The exact Material 3 roles this theme paints with.
    ///
    /// - A theme built with [`Theme::from_palette`] returns that palette's roles for the theme's
    ///   mode (`id.palette().roles(mode)`), untouched by the accent overrides `Colors` carries.
    /// - The hand-tuned themes ([`Theme::dark`] / [`Theme::light`] / [`Theme::oled`]) return the roles
    ///   of `oled`, the palette the web docs/playground set on `<html data-mk-theme="oled">`
    ///   (`apps/playground/src/layouts/Layout.astro:44`, `css/themes/oled.css`): these themes
    ///   reproduce that site, so components that read M3 roles (the chat background) match it.
    ///
    /// ```
    /// use mk_theme::{Mode, PaletteId, Theme};
    /// let t = Theme::from_palette(PaletteId::Blue, Mode::Dark);
    /// assert_eq!(t.m3_roles(), *PaletteId::Blue.palette().roles(Mode::Dark));
    /// assert_eq!(
    ///     Theme::dark().m3_roles(),
    ///     *PaletteId::Oled.palette().roles(Mode::Dark)
    /// );
    /// ```
    pub fn m3_roles(&self) -> crate::tokens::M3Roles {
        match self.palette {
            Some(id) => *id.palette().roles(self.mode),
            None => *PaletteId::Oled.palette().roles(self.mode),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::palettes;

    const MODES: [Mode; 2] = [Mode::Light, Mode::Dark];

    #[test]
    fn there_are_19_palettes_with_unique_slugs_in_enum_order() {
        assert_eq!(palettes::ALL.len(), 19);
        for (i, p) in palettes::ALL.iter().enumerate() {
            assert_eq!(p.id as usize, i, "{}", p.slug);
            assert_eq!(PaletteId::ALL[i], p.id);
            assert_eq!(Palette::by_slug(p.slug).map(|q| q.id), Some(p.id));
            assert_eq!(
                Palette::by_slug(&p.slug.to_uppercase()).map(|q| q.id),
                Some(p.id)
            );
        }
        assert!(Palette::by_slug("nope").is_none());
        assert_eq!(palettes::DEFAULT, PaletteId::Neogreen);
        let visible = palettes::ALL.iter().filter(|p| !p.hidden).count();
        assert_eq!(visible, 10, "the web picker shows 10 palettes by default");
    }

    #[test]
    fn known_values_come_through_unchanged() {
        let oled = PaletteId::Oled.palette();
        assert_eq!(oled.dark.background, 0x000000);
        assert_eq!(oled.dark.surface_container_lowest, 0x050505);
        assert_eq!(oled.dark.primary, 0xFFFFFF);
        assert_eq!(oled.light.on_surface, 0x000000);
        assert_eq!(PaletteId::Blue.palette().dark.primary_container, 0x005EEB);
        assert_eq!(PaletteId::Neogreen.palette().seed, 0x00E563);
        assert_eq!(oled.dark.entries()[0], ("background", 0x000000));
    }

    /// Pairs some web palettes ship below the floor (measured on motion-kit 0.20.4). They are
    /// reported in docs/teoria-de-diseno.md; components must not rely on them (use
    /// `accent_strong` + `on_accent_strong` for filled actions, never `primary` text on light
    /// orange / pastel-pink / new2). A palette that drops below a floor and is not listed fails.
    const KNOWN_LOW: [(&str, Mode, &str); 13] = [
        ("orange", Mode::Light, "on_primary/primary"),
        ("pastel-pink", Mode::Light, "on_primary/primary"),
        ("new2", Mode::Light, "primary/background"),
        ("orange", Mode::Light, "primary/background"),
        ("pastel-pink", Mode::Light, "primary/background"),
        ("pastel-pink", Mode::Light, "error/background"),
        ("new", Mode::Light, "on_primary_container"),
        ("new", Mode::Dark, "on_primary_container"),
        ("orange", Mode::Dark, "on_primary_container"),
        ("pastel-pink", Mode::Dark, "on_primary_container"),
        ("new", Mode::Light, "on_secondary_container"),
        ("new", Mode::Dark, "on_secondary_container"),
        ("pastel-pink", Mode::Light, "outline/background"),
    ];

    /// Material 3's pairing rule: every "on-X" role reads on X. The kit publishes no ratios; the
    /// floors are WCAG AA (4.5) for text pairs, 7 for body text on the canvas and 3 for UI parts.
    #[test]
    fn every_palette_meets_the_contrast_floors() {
        for p in palettes::ALL {
            for mode in MODES {
                let r = p.roles(mode);
                let pairs = [
                    ("on_surface/background", r.on_surface, r.background, 7.0),
                    (
                        "on_surface/highest",
                        r.on_surface,
                        r.surface_container_highest,
                        7.0,
                    ),
                    (
                        "on_surface_variant/background",
                        r.on_surface_variant,
                        r.background,
                        4.5,
                    ),
                    (
                        "on_surface_variant/container",
                        r.on_surface_variant,
                        r.surface_container,
                        4.5,
                    ),
                    ("on_primary/primary", r.on_primary, r.primary, 4.5),
                    ("primary/background", r.primary, r.background, 3.0),
                    ("on_error/error", r.on_error, r.error, 4.5),
                    (
                        "on_error_container",
                        r.on_error_container,
                        r.error_container,
                        4.5,
                    ),
                    ("error/background", r.error, r.background, 3.0),
                    (
                        "on_primary_container",
                        r.on_primary_container,
                        r.primary_container,
                        4.5,
                    ),
                    (
                        "on_secondary_container",
                        r.on_secondary_container,
                        r.secondary_container,
                        4.5,
                    ),
                    ("outline/background", r.outline, r.background, 3.0),
                ];
                for (name, fg, bg, floor) in pairs {
                    let k = contrast_ratio(fg, bg);
                    let known = KNOWN_LOW.contains(&(p.slug, mode, name));
                    assert!(
                        k >= floor || known,
                        "{} {mode:?} {name}: {k:.2} < {floor}",
                        p.slug
                    );
                }
            }
        }
    }

    #[test]
    fn surfaces_climb_in_tone_order() {
        // lowest..highest go away from the background (darker -> lighter in dark, the reverse in light).
        for p in palettes::ALL {
            for mode in MODES {
                let r = p.roles(mode);
                let s = [
                    r.surface_container_lowest,
                    r.surface_container_low,
                    r.surface_container,
                    r.surface_container_high,
                    r.surface_container_highest,
                ];
                let l: Vec<f64> = s.iter().map(|&c| contrast_ratio(c, 0x000000)).collect();
                let ok = match mode {
                    Mode::Light => l.windows(2).all(|w| w[0] >= w[1]),
                    _ => l.windows(2).all(|w| w[0] <= w[1]),
                };
                assert!(ok, "{} {mode:?}: {s:06X?}", p.slug);
            }
        }
    }

    #[test]
    fn from_palette_maps_the_roles_and_keeps_the_rest() {
        for p in palettes::ALL {
            for mode in [Mode::Light, Mode::Dark, Mode::Oled] {
                let t = Theme::from_palette(p.id, mode);
                let r = p.roles(mode);
                let c = t.colors;
                assert_eq!(t.mode, mode);
                assert_eq!(hex_of(c.bg), r.background);
                assert_eq!(hex_of(c.surface_0), r.surface_container_lowest);
                assert_eq!(hex_of(c.surface_4), r.surface_container_highest);
                assert_eq!(hex_of(c.text), r.on_surface);
                assert_eq!(hex_of(c.accent), r.primary);
                assert_eq!(hex_of(c.on_accent), r.on_primary);
                assert_eq!(hex_of(c.outline_soft), r.outline_variant);
                assert_eq!(t.terminal.background, r.surface_container_lowest);
                let base = Theme::for_mode(mode);
                assert_eq!(c.success, base.colors.success);
                assert_eq!(c.glass, base.colors.glass);
                assert_eq!(c.scrim.a, base.colors.scrim.a);
                // The action button reads on every palette.
                let label = contrast_ratio(hex_of(c.accent_strong), hex_of(c.on_accent_strong));
                assert!(label >= 4.5, "{} {mode:?} action label {label:.2}", p.slug);
                assert!(
                    contrast_ratio(t.terminal.cursor, t.terminal.background) >= 3.0,
                    "{} {mode:?} cursor",
                    p.slug
                );
                assert_eq!(MkRoles::from_m3(r).surface_1, hex_of(c.surface_0));
            }
        }
        assert!(Theme::from_palette_slug("pastel-pink", Mode::Dark).is_some());
        assert!(Theme::from_palette_slug("nope", Mode::Dark).is_none());
    }

    #[test]
    fn m3_roles_are_the_palette_roles_or_the_web_default() {
        for id in PaletteId::ALL {
            for mode in [Mode::Light, Mode::Dark, Mode::Oled] {
                let t = Theme::from_palette(id, mode);
                assert_eq!(t.palette, Some(id));
                assert_eq!(t.m3_roles(), *id.palette().roles(mode), "{id:?} {mode:?}");
            }
        }
        for t in [Theme::dark(), Theme::light(), Theme::oled()] {
            assert_eq!(t.palette, None);
            assert_eq!(
                t.m3_roles(),
                *PaletteId::Oled.palette().roles(t.mode),
                "{:?}",
                t.mode
            );
        }
        // The oled.css dark literals (`themes/oled.css:68,77`), the docs site's palette.
        let d = Theme::dark().m3_roles();
        assert_eq!(d.primary_container, 0xFFFFFF);
        assert_eq!(d.tertiary_container, 0x181818);
    }

    #[test]
    fn mk_roles_of_the_builtin_themes_keep_their_colors() {
        for t in [Theme::dark(), Theme::light(), Theme::oled()] {
            let m = t.mk_roles();
            assert_eq!(m.surface_1, hex_of(t.colors.surface_0));
            assert_eq!(m.surface_5, hex_of(t.colors.surface_4));
            assert_eq!(m.accent, hex_of(t.colors.accent));
            // the soft accent stays a quiet container: text still reads on it.
            assert!(
                contrast_ratio(m.on_accent_soft, m.accent_soft) >= 4.5,
                "{:?}",
                t.mode
            );
            assert!(
                contrast_ratio(m.on_error_soft, m.error_soft) >= 4.5,
                "{:?}",
                t.mode
            );
        }
    }
}
