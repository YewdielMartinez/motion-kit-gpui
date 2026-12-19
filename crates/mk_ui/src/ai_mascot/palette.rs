//! The colours of `AiMascot`: the web kit's named palettes and the `--mk-ai-mascot-*` derived
//! tints (`ai-mascot/ai-mascot.css:4-22,123-159`).
//!
//! The web writes the body colours as CSS variables and derives every other tint with
//! `color-mix()`: the shaded side of the body, the ink of the face, the blush, the core light and
//! the three volumes that drift inside. GPUI has no `color-mix`, so the same srgb mixes are done
//! here once per render (cheap: a handful of `Rgba` lerps). The palettes are the web's
//! `light-dark()` pairs: a more luminous tone in dark / OLED, a deeper one in light.

use mk_theme::{Mode, Rgba, Theme, rgb};

use super::{AiMascotCharacter, AiMascotPalette};

/// A colour role of the drawing; the painter resolves it against [`PaletteColors`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    /// The body gradient's first stop (`--mk-ai-mascot-c1`).
    Body1,
    /// The body gradient's middle stop (`c2`).
    Body2,
    /// The body gradient's last stop (`c3`).
    Body3,
    /// The jewel inside (`--mk-ai-mascot-core`, `color-mix(c1 40%, #fff)`).
    Core,
    /// Light bouncing off the base and the sparkles (`--mk-ai-mascot-lit`, `color-mix(c1 50%, #fff)`).
    Lit,
    /// The three volumes that drift inside (`--mk-ai-mascot-vol1..3`).
    Vol1,
    Vol2,
    Vol3,
    /// The glint low in the eye (`--mk-ai-mascot-eyeglow`, `color-mix(c1 62%, #fff)`).
    EyeGlow,
    /// Pure white: highlights, rims, motes and the darker sparkle tones.
    White,
}

/// The resolved colours of one mascot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PaletteColors {
    pub body1: Rgba,
    pub body2: Rgba,
    pub body3: Rgba,
    pub depth: Rgba,
    pub ink: Rgba,
    pub cheek: Rgba,
    pub alert: Rgba,
    pub core: Rgba,
    pub lit: Rgba,
    pub vol1: Rgba,
    pub vol2: Rgba,
    pub vol3: Rgba,
    pub eyeglow: Rgba,
    /// `--mk-ai-mascot-halo`: the halo's peak opacity (46 % jelly, 34 % blob).
    pub halo: f32,
}

impl PaletteColors {
    pub fn tone(&self, tone: Tone) -> Rgba {
        match tone {
            Tone::Body1 => self.body1,
            Tone::Body2 => self.body2,
            Tone::Body3 => self.body3,
            Tone::Core => self.core,
            Tone::Lit => self.lit,
            Tone::Vol1 => self.vol1,
            Tone::Vol2 => self.vol2,
            Tone::Vol3 => self.vol3,
            Tone::EyeGlow => self.eyeglow,
            Tone::White => rgb(0xFFFFFF),
        }
    }
}

const AURORA: [(u32, u32); 3] = [
    (0x17CF9C, 0x2DFFB4),
    (0x1F8FEF, 0x1EA7FF),
    (0x7A4FF0, 0x8A5CFF),
];
const CANDY: [(u32, u32); 3] = [
    (0xFF4FB0, 0xFF7AD1),
    (0xA56BFF, 0xB58CFF),
    (0x2FA8FF, 0x6EC8FF),
];
const CITRUS: [(u32, u32); 3] = [
    (0x8FD400, 0xC6FF3D),
    (0xF5B800, 0xFFD92E),
    (0xFF7A00, 0xFF8A1C),
];
const OCEAN: [(u32, u32); 3] = [
    (0x00BFE0, 0x3DF0FF),
    (0x1F6DF0, 0x2D8CFF),
    (0x4A35E8, 0x5A4BFF),
];
const EMBER: [(u32, u32); 3] = [
    (0xFFB000, 0xFFCF4D),
    (0xFF4F1A, 0xFF6A2B),
    (0xD4144A, 0xE0204D),
];

fn named(palette: AiMascotPalette) -> Option<[(u32, u32); 3]> {
    match palette {
        AiMascotPalette::Aurora => Some(AURORA),
        AiMascotPalette::Candy => Some(CANDY),
        AiMascotPalette::Citrus => Some(CITRUS),
        AiMascotPalette::Ocean => Some(OCEAN),
        AiMascotPalette::Ember => Some(EMBER),
        AiMascotPalette::Theme => None,
    }
}

/// The three chart slots of the `theme` palette: `--mk-chart-1`, `-7`, `-5`
/// (`ai-mascot.css:155-159`, fallbacks `#3987e5`, `#9085e9`, `#e87ba4`).
const THEME_SLOTS: [usize; 3] = [0, 6, 4];
/// `--mk-chart-8`, the error tint (`ai-mascot.css:14-15`).
const ALERT_SLOT: usize = 7;

/// The chart colour `index` of the current mode, through the kit's chart palette.
fn chart(theme: &Theme, index: usize) -> Rgba {
    crate::chart::chart_series_color(theme, index, 8)
}

/// srgb interpolation, the same arithmetic CSS `color-mix(in srgb, a p%, b)` does.
fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

/// Colour of the body when the character has no palette: the theme's chart colours (blob).
fn theme_body(theme: &Theme) -> (Rgba, Rgba, Rgba) {
    (
        chart(theme, THEME_SLOTS[0]),
        chart(theme, THEME_SLOTS[1]),
        chart(theme, THEME_SLOTS[2]),
    )
}

/// The body colours: explicit `colors` win, then a named palette, then the character's default
/// (`aurora` for the jelly, the theme's chart colours for the blob; `engine.ts:38-42`).
pub(crate) fn body_colors(
    character: AiMascotCharacter,
    palette: Option<AiMascotPalette>,
    colors: &[Rgba],
    theme: &Theme,
) -> (Rgba, Rgba, Rgba) {
    if !colors.is_empty() {
        let pick = |n: usize| colors[(n - 1) % colors.len()];
        return (pick(1), pick(2), pick(3));
    }
    let chosen = palette.or(match character {
        AiMascotCharacter::Jelly => Some(AiMascotPalette::Aurora),
        AiMascotCharacter::Blob => Some(AiMascotPalette::Theme),
    });
    let Some(chosen) = chosen else {
        return theme_body(theme);
    };
    let Some(pairs) = named(chosen) else {
        return theme_body(theme);
    };
    let dark = matches!(theme.mode, Mode::Dark | Mode::Oled);
    let pick = |pair: (u32, u32)| rgb(if dark { pair.1 } else { pair.0 });
    (pick(pairs[0]), pick(pairs[1]), pick(pairs[2]))
}

/// All the tints of a mascot (`ai-mascot.css:10-22`).
pub(crate) fn resolve(
    character: AiMascotCharacter,
    palette: Option<AiMascotPalette>,
    colors: &[Rgba],
    theme: &Theme,
) -> PaletteColors {
    let (body1, body2, body3) = body_colors(character, palette, colors, theme);
    let dark_shade = rgb(0x120A3A);
    let ink_shade = rgb(0x0B0623);
    let white = rgb(0xFFFFFF);
    let halo = match character {
        AiMascotCharacter::Jelly => 0.46,
        AiMascotCharacter::Blob => 0.34,
    };
    PaletteColors {
        body1,
        body2,
        body3,
        // `color-mix(in srgb, c2 46%, #120a3a)` (`ai-mascot.css:11`).
        depth: mix(body2, dark_shade, 0.54),
        // `color-mix(in srgb, c2 16%, #0b0623)` (`ai-mascot.css:12`).
        ink: mix(body2, ink_shade, 0.84),
        // `color-mix(in srgb, c3 58%, #fff)` (`ai-mascot.css:13`).
        cheek: mix(body3, white, 0.42),
        alert: chart(theme, ALERT_SLOT),
        // `color-mix(in srgb, c1 40%, #fff)` (`ai-mascot.css:17`).
        core: mix(body1, white, 0.60),
        // `color-mix(in srgb, c1 50%, #fff)` (`ai-mascot.css:18`).
        lit: mix(body1, white, 0.50),
        // `color-mix(in srgb, c1|c3|c2 78|84|84%, #fff)` (`ai-mascot.css:19-21`).
        vol1: mix(body1, white, 0.22),
        vol2: mix(body3, white, 0.16),
        vol3: mix(body2, white, 0.16),
        // `color-mix(in srgb, c1 62%, #fff)` (`ai-mascot.css:22`).
        eyeglow: mix(body1, white, 0.38),
        halo,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dark() -> Theme {
        Theme::dark()
    }

    #[test]
    fn aurora_matches_the_web_pairs() {
        let p = resolve(AiMascotCharacter::Jelly, None, &[], &dark());
        assert_eq!(p.body1, rgb(0x2DFFB4));
        assert_eq!(p.body2, rgb(0x1EA7FF));
        assert_eq!(p.body3, rgb(0x8A5CFF));
        let light = resolve(AiMascotCharacter::Jelly, None, &[], &Theme::light());
        assert_eq!(light.body1, rgb(0x17CF9C));
        assert_eq!(light.body2, rgb(0x1F8FEF));
        assert_eq!(light.body3, rgb(0x7A4FF0));
    }

    #[test]
    fn blob_without_a_palette_keeps_the_theme_chart_colours() {
        let theme = dark();
        let p = resolve(AiMascotCharacter::Blob, None, &[], &theme);
        assert_eq!(
            (p.body1, p.body2, p.body3),
            (chart(&theme, 0), chart(&theme, 6), chart(&theme, 4))
        );
    }

    #[test]
    fn explicit_colors_cycle_and_win() {
        let p = resolve(
            AiMascotCharacter::Jelly,
            Some(AiMascotPalette::Candy),
            &[rgb(0x111111), rgb(0x222222)],
            &dark(),
        );
        assert_eq!(
            (p.body1, p.body2, p.body3),
            (rgb(0x111111), rgb(0x222222), rgb(0x111111))
        );
    }

    #[test]
    fn every_derived_tint_is_the_css_mix() {
        let p = resolve(AiMascotCharacter::Jelly, None, &[], &dark());
        let white = rgb(0xFFFFFF);
        assert_eq!(p.depth, mix(p.body2, rgb(0x120A3A), 0.54));
        assert_eq!(p.ink, mix(p.body2, rgb(0x0B0623), 0.84));
        assert_eq!(p.cheek, mix(p.body3, white, 0.42));
        assert_eq!(p.core, mix(p.body1, white, 0.60));
        assert_eq!(p.lit, mix(p.body1, white, 0.50));
        assert_eq!(p.vol1, mix(p.body1, white, 0.22));
        assert_eq!(p.vol2, mix(p.body3, white, 0.16));
        assert_eq!(p.vol3, mix(p.body2, white, 0.16));
        assert_eq!(p.eyeglow, mix(p.body1, white, 0.38));
        assert_eq!(p.halo, 0.46);
    }
}
