//! Color space conversions, CSS color parsing/formatting, WCAG contrast helpers,
//! and shared checkerboard painting for [`ColorSlider`](crate::ColorSlider),
//! [`ColorArea`](crate::ColorArea), and [`ColorField`](crate::ColorField).

use std::f32::consts::PI;

use gpui::{
    BorderStyle, Bounds, Corners, Edges, Hsla, Pixels, Rgba, Window, fill, point, px, quad, size,
    transparent_black,
};

/// Color in HSVA space (`h` in `0.0..360.0`, `s`, `v`, and `a` in `0.0..=1.0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsva {
    /// Hue angle in degrees (`0.0..360.0`).
    pub h: f32,
    /// Saturation (`0.0..=1.0`).
    pub s: f32,
    /// Brightness / value (`0.0..=1.0`).
    pub v: f32,
    /// Opacity (`0.0..=1.0`).
    pub a: f32,
}

impl Hsva {
    /// Creates an [`Hsva`] color, normalizing `h` into `0.0..360.0` and clamping `s`, `v`, `a` to `0.0..=1.0`.
    pub fn new(h: f32, s: f32, v: f32, a: f32) -> Self {
        Self {
            h: wrap_hue(h),
            s: clamp01(s),
            v: clamp01(v),
            a: clamp01(a),
        }
    }
}

impl Default for Hsva {
    fn default() -> Self {
        Self {
            h: 0.0,
            s: 1.0,
            v: 1.0,
            a: 1.0,
        }
    }
}

/// Output string format for [`format_color`] and [`ColorField`](crate::ColorField).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ColorFormat {
    /// CSS hexadecimal (`#rrggbb` or `#rrggbbaa`).
    #[default]
    Hex,
    /// CSS modern RGB (`rgb(r g b)` or `rgb(r g b / a)`).
    Rgb,
    /// CSS modern HSL (`hsl(h s% l%)` or `hsl(h s% l% / a)`).
    Hsl,
}

fn clamp01(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub(crate) fn wrap_hue(h: f32) -> f32 {
    if !h.is_finite() {
        return 0.0;
    }
    let wrapped = h.rem_euclid(360.0);
    if wrapped >= 360.0 { 0.0 } else { wrapped }
}

/// Converts [`Rgba`] (`0.0..=1.0`) to [`Hsva`], defaulting to `h = 0.0` on greys.
pub fn rgba_to_hsva(c: Rgba) -> Hsva {
    rgba_to_hsva_preserving(c, 0.0, 0.0)
}

/// Converts [`Rgba`] to [`Hsva`], preserving `fallback_hue` for greys and `fallback_sat` for black.
pub fn rgba_to_hsva_preserving(c: Rgba, fallback_hue: f32, fallback_sat: f32) -> Hsva {
    let r = clamp01(c.r);
    let g = clamp01(c.g);
    let b = clamp01(c.b);
    let a = clamp01(c.a);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;

    let h = if delta <= 1e-6 {
        wrap_hue(fallback_hue)
    } else {
        let raw = if max == r {
            60.0 * (((g - b) / delta) % 6.0)
        } else if max == g {
            60.0 * ((b - r) / delta + 2.0)
        } else {
            60.0 * ((r - g) / delta + 4.0)
        };
        wrap_hue(raw)
    };
    let s = if max <= 1e-6 {
        clamp01(fallback_sat)
    } else {
        (delta / max).clamp(0.0, 1.0)
    };
    Hsva {
        h,
        s,
        v: max.clamp(0.0, 1.0),
        a,
    }
}

/// Converts [`Hsva`] to [`Rgba`].
pub fn hsva_to_rgba(c: Hsva) -> Rgba {
    let h = wrap_hue(c.h);
    let s = clamp01(c.s);
    let v = clamp01(c.v);
    let a = clamp01(c.a);
    let f = |n: f32| {
        let k = (n + h / 60.0) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    Rgba {
        r: f(5.0),
        g: f(3.0),
        b: f(1.0),
        a,
    }
}

/// Converts [`Rgba`] to [`gpui::Hsla`] (`h`, `s`, `l`, `a` all in `0.0..=1.0`).
pub fn rgba_to_hsla(c: Rgba) -> Hsla {
    rgba_to_hsla_preserving(c, 0.0)
}

pub(crate) fn rgba_to_hsla_preserving(c: Rgba, fallback_hue: f32) -> Hsla {
    let hsv = rgba_to_hsva_preserving(c, fallback_hue, 0.0);
    let l = (hsv.v * (1.0 - hsv.s * 0.5)).clamp(0.0, 1.0);
    let s = if l <= 1e-6 || l >= 1.0 - 1e-6 {
        0.0
    } else {
        ((hsv.v - l) / l.min(1.0 - l)).clamp(0.0, 1.0)
    };
    Hsla {
        h: (hsv.h / 360.0).rem_euclid(1.0),
        s,
        l,
        a: hsv.a,
    }
}

/// Converts [`gpui::Hsla`] (`h`, `s`, `l`, `a` in `0.0..=1.0`) to [`Rgba`].
pub fn hsla_to_rgba(c: Hsla) -> Rgba {
    let h = if c.h.is_finite() {
        c.h.rem_euclid(1.0) * 360.0
    } else {
        0.0
    };
    let s = clamp01(c.s);
    let l = clamp01(c.l);
    let a = clamp01(c.a);
    let v = (l + s * l.min(1.0 - l)).clamp(0.0, 1.0);
    let sv = if v <= 1e-6 {
        0.0
    } else {
        (2.0 * (1.0 - l / v)).clamp(0.0, 1.0)
    };
    hsva_to_rgba(Hsva { h, s: sv, v, a })
}

fn parse_number_scaled(token: &str, percent_scale: f32) -> Option<f32> {
    let t = token.trim();
    if let Some(num) = t.strip_suffix('%') {
        let v: f32 = num.trim().parse().ok()?;
        v.is_finite().then_some((v / 100.0) * percent_scale)
    } else {
        let v: f32 = t.parse().ok()?;
        v.is_finite().then_some(v)
    }
}

fn parse_alpha(token: Option<&str>) -> Option<f32> {
    match token {
        None => Some(1.0),
        Some(t) => Some(parse_number_scaled(t, 1.0)?.clamp(0.0, 1.0)),
    }
}

fn parse_angle_deg(token: &str) -> Option<f32> {
    let t = token.trim();
    let deg = if let Some(num) = t.strip_suffix("turn") {
        num.trim().parse::<f32>().ok()? * 360.0
    } else if let Some(num) = t.strip_suffix("grad") {
        num.trim().parse::<f32>().ok()? * 0.9
    } else if let Some(num) = t.strip_suffix("rad") {
        num.trim().parse::<f32>().ok()? * (180.0 / PI)
    } else if let Some(num) = t.strip_suffix("deg") {
        num.trim().parse::<f32>().ok()?
    } else {
        t.parse::<f32>().ok()?
    };
    deg.is_finite().then_some(wrap_hue(deg))
}

fn parse_hsl_pct(token: &str) -> Option<f32> {
    let t = token.trim();
    let num = t.strip_suffix('%').unwrap_or(t).trim();
    let v: f32 = num.parse().ok()?;
    v.is_finite().then_some((v / 100.0).clamp(0.0, 1.0))
}

fn split_func_args<'a>(text: &'a str, name: &str) -> Option<Vec<&'a str>> {
    let open = text.find('(')?;
    if !text.ends_with(')') {
        return None;
    }
    let prefix = text[..open].trim();
    if prefix != name && prefix != format!("{name}a") {
        return None;
    }
    let body = text[open + 1..text.len() - 1].trim();
    if body.is_empty() {
        return None;
    }
    let (main, slash) = match body.split_once('/') {
        Some((m, s)) => (m, Some(s.trim())),
        None => (body, None),
    };
    let mut parts: Vec<&str> = if main.contains(',') {
        if slash.is_some() {
            return None;
        }
        main.split(',').map(str::trim).collect()
    } else {
        main.split_whitespace().collect()
    };
    if let Some(a) = slash {
        if parts.len() != 3 || a.is_empty() {
            return None;
        }
        parts.push(a);
    }
    if !(3..=4).contains(&parts.len()) || parts.iter().any(|p| p.is_empty()) {
        return None;
    }
    Some(parts)
}

/// Parses `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`, `hsl()`, and `hsla()`
/// (comma or space syntax, optional `/ alpha`, percentage channels, angle units) into [`Rgba`].
pub fn parse_color(input: &str) -> Option<Rgba> {
    let text = input.trim().to_ascii_lowercase();
    if text.is_empty() {
        return None;
    }

    let hex_digits = text.strip_prefix('#').unwrap_or(&text);
    if matches!(hex_digits.len(), 3 | 4 | 6 | 8)
        && hex_digits.bytes().all(|b| b.is_ascii_hexdigit())
    {
        let byte_at = |i: usize| -> Option<u8> {
            if hex_digits.len() <= 4 {
                let d = u8::from_str_radix(&hex_digits[i..=i], 16).ok()?;
                Some(d * 17)
            } else {
                u8::from_str_radix(&hex_digits[i..i + 2], 16).ok()
            }
        };
        let (r, g, b, a) = if hex_digits.len() <= 4 {
            (
                byte_at(0)?,
                byte_at(1)?,
                byte_at(2)?,
                if hex_digits.len() == 4 {
                    f32::from(byte_at(3)?) / 255.0
                } else {
                    1.0
                },
            )
        } else {
            (
                byte_at(0)?,
                byte_at(2)?,
                byte_at(4)?,
                if hex_digits.len() == 8 {
                    f32::from(byte_at(6)?) / 255.0
                } else {
                    1.0
                },
            )
        };
        return Some(Rgba {
            r: f32::from(r) / 255.0,
            g: f32::from(g) / 255.0,
            b: f32::from(b) / 255.0,
            a,
        });
    }

    if let Some(parts) = split_func_args(&text, "rgb") {
        let r = (parse_number_scaled(parts[0], 255.0)? / 255.0).clamp(0.0, 1.0);
        let g = (parse_number_scaled(parts[1], 255.0)? / 255.0).clamp(0.0, 1.0);
        let b = (parse_number_scaled(parts[2], 255.0)? / 255.0).clamp(0.0, 1.0);
        let a = parse_alpha(parts.get(3).copied())?;
        return Some(Rgba { r, g, b, a });
    }

    if let Some(parts) = split_func_args(&text, "hsl") {
        let h_deg = parse_angle_deg(parts[0])?;
        let s = parse_hsl_pct(parts[1])?;
        let l = parse_hsl_pct(parts[2])?;
        let a = parse_alpha(parts.get(3).copied())?;
        return Some(hsla_to_rgba(Hsla {
            h: h_deg / 360.0,
            s,
            l,
            a,
        }));
    }

    None
}

fn to_byte(v: f32) -> u8 {
    (clamp01(v) * 255.0).round() as u8
}

fn format_alpha(a: f32) -> String {
    let rounded = (clamp01(a) * 100.0).round() / 100.0;
    let s = format!("{rounded:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Formats `color` in the requested [`ColorFormat`].
///
/// When `alpha` is `false`, the output is always opaque; when `alpha` is `true`, the alpha
/// component is included whenever `color.a` rounds below `255/255`.
pub fn format_color(color: Rgba, format: ColorFormat, alpha: bool) -> String {
    let a = if alpha { clamp01(color.a) } else { 1.0 };
    let r_b = to_byte(color.r);
    let g_b = to_byte(color.g);
    let b_b = to_byte(color.b);
    let a_b = to_byte(a);
    let show_alpha = alpha && a_b < 255;

    match format {
        ColorFormat::Hex => {
            if show_alpha {
                format!("#{r_b:02x}{g_b:02x}{b_b:02x}{a_b:02x}")
            } else {
                format!("#{r_b:02x}{g_b:02x}{b_b:02x}")
            }
        }
        ColorFormat::Rgb => {
            if show_alpha {
                format!("rgb({r_b} {g_b} {b_b} / {})", format_alpha(a))
            } else {
                format!("rgb({r_b} {g_b} {b_b})")
            }
        }
        ColorFormat::Hsl => {
            let hsl = rgba_to_hsla(Rgba { a, ..color });
            let h = (hsl.h * 360.0).round() as u32 % 360;
            let s = (hsl.s * 100.0).round() as u32;
            let l = (hsl.l * 100.0).round() as u32;
            if show_alpha {
                format!("hsl({h} {s}% {l}% / {})", format_alpha(a))
            } else {
                format!("hsl({h} {s}% {l}%)")
            }
        }
    }
}

/// Returns `true` when two colors represent the same 8-bit RGBA value.
pub fn same_color_8bit(a: Rgba, b: Rgba) -> bool {
    to_byte(a.r) == to_byte(b.r)
        && to_byte(a.g) == to_byte(b.g)
        && to_byte(a.b) == to_byte(b.b)
        && to_byte(a.a) == to_byte(b.a)
}

fn linear_channel(v: f32) -> f32 {
    let v = clamp01(v);
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG relative luminance (`0.0..=1.0`), ignoring alpha.
pub fn relative_luminance(c: Rgba) -> f32 {
    0.2126 * linear_channel(c.r) + 0.7152 * linear_channel(c.g) + 0.0722 * linear_channel(c.b)
}

/// WCAG contrast ratio between two opaque colors (`1.0..=21.0`).
pub fn contrast_ratio(a: Rgba, b: Rgba) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Porter-Duff `fg` composited over `bg`.
pub fn composite_over(fg: Rgba, bg: Rgba) -> Rgba {
    let a = clamp01(fg.a);
    let inv = 1.0 - a;
    Rgba {
        r: clamp01(fg.r) * a + clamp01(bg.r) * inv,
        g: clamp01(fg.g) * a + clamp01(bg.g) * inv,
        b: clamp01(fg.b) * a + clamp01(bg.b) * inv,
        a: (a + clamp01(bg.a) * inv).clamp(0.0, 1.0),
    }
}

/// Returns white (`#FFFFFF`) or black (`#000000`), whichever gives higher WCAG contrast on `bg`.
pub fn contrasting_text(bg: Rgba) -> Rgba {
    let white = Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    let black = Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };
    if contrast_ratio(bg, white) >= contrast_ratio(bg, black) {
        white
    } else {
        black
    }
}

/// Returns white or black for text sitting on top of a potentially translucent `swatch` over `backdrop`.
pub fn contrasting_text_on(swatch: Rgba, backdrop: Rgba) -> Rgba {
    contrasting_text(composite_over(swatch, backdrop))
}

/// Paints a crisp `#FFFFFF` / `#D4D4D4` checkerboard clipped strictly inside a rounded rectangle of `radius`.
pub(crate) fn paint_checkerboard(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    radius: f32,
    cell: f32,
) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w <= 0.0 || h <= 0.0 || cell <= 0.0 {
        return;
    }
    let r = radius.clamp(0.0, w.min(h) * 0.5);
    let white = Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    let grey = Rgba {
        r: 0.831,
        g: 0.831,
        b: 0.831,
        a: 1.0,
    };
    window.paint_quad(fill(bounds, white).corner_radii(px(r)));

    let left = f32::from(bounds.left());
    let top = f32::from(bounds.top());
    let cols = (w / cell).ceil() as usize;
    let rows = (h / cell).ceil() as usize;

    for row in 0..rows {
        let y0 = row as f32 * cell;
        let y1 = ((row + 1) as f32 * cell).min(h);
        if y1 <= y0 {
            continue;
        }
        // Chord inset so cells never protrude past the rounded corners.
        let dy = if y0 < r {
            r - y0
        } else if y1 > h - r {
            y1 - (h - r)
        } else {
            0.0
        };
        let inset = if dy > 0.0 && r > 0.0 {
            r - (r * r - dy * dy).max(0.0).sqrt()
        } else {
            0.0
        };
        let min_x = inset;
        let max_x = w - inset;
        if max_x <= min_x {
            continue;
        }
        for col in 0..cols {
            if (row + col) % 2 != 0 {
                continue;
            }
            let x0 = (col as f32 * cell).max(min_x);
            let x1 = ((col + 1) as f32 * cell).min(max_x);
            if x1 <= x0 {
                continue;
            }
            window.paint_quad(quad(
                Bounds::new(
                    point(px(left + x0), px(top + y0)),
                    size(px(x1 - x0), px(y1 - y0)),
                ),
                Corners::all(px(0.0)),
                grey,
                Edges::all(px(0.0)),
                transparent_black(),
                BorderStyle::Solid,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mk_theme::rgb;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-2
    }

    #[test]
    fn hsva_rgba_round_trip() {
        let samples = [
            Hsva::new(0.0, 1.0, 1.0, 1.0),
            Hsva::new(32.0, 1.0, 1.0, 1.0),
            Hsva::new(145.0, 0.64, 0.80, 0.75),
            Hsva::new(240.0, 0.5, 0.4, 1.0),
            Hsva::new(315.0, 0.85, 0.9, 0.5),
        ];
        for hsv in samples {
            let rgba = hsva_to_rgba(hsv);
            let back = rgba_to_hsva(rgba);
            assert!(close(back.h, hsv.h), "h: {} vs {}", back.h, hsv.h);
            assert!(close(back.s, hsv.s), "s: {} vs {}", back.s, hsv.s);
            assert!(close(back.v, hsv.v), "v: {} vs {}", back.v, hsv.v);
            assert!(close(back.a, hsv.a), "a: {} vs {}", back.a, hsv.a);
        }
    }

    #[test]
    fn hsla_rgba_round_trip() {
        let samples = [
            rgb(0xFF8800),
            rgb(0x00AAFF),
            rgb(0x7FCB8F),
            rgb(0xFFFFFF),
            rgb(0x000000),
            Rgba {
                r: 0.25,
                g: 0.5,
                b: 0.75,
                a: 0.4,
            },
        ];
        for c in samples {
            let hsl = rgba_to_hsla(c);
            let back = hsla_to_rgba(hsl);
            assert!(
                (c.r - back.r).abs() < 1e-4
                    && (c.g - back.g).abs() < 1e-4
                    && (c.b - back.b).abs() < 1e-4
                    && (c.a - back.a).abs() < 1e-4,
                "{c:?} -> {hsl:?} -> {back:?}"
            );
        }
    }

    #[test]
    fn grey_and_black_preserve_hue_when_requested() {
        let grey = rgb(0x808080);
        let hsv = rgba_to_hsva_preserving(grey, 210.0, 0.5);
        assert!(close(hsv.h, 210.0));
        assert!(close(hsv.s, 0.0));

        let black = rgb(0x000000);
        let hsv_black = rgba_to_hsva_preserving(black, 140.0, 0.75);
        assert!(close(hsv_black.h, 140.0));
        assert!(close(hsv_black.s, 0.75));
        assert!(close(hsv_black.v, 0.0));
    }

    #[test]
    fn parse_color_accepts_all_css_formats() {
        assert_eq!(parse_color("#f80"), Some(rgb(0xFF8800)));
        assert_eq!(parse_color("  #FF8800  "), Some(rgb(0xFF8800)));
        assert_eq!(parse_color("ff8800"), Some(rgb(0xFF8800)));
        assert!(same_color_8bit(
            parse_color("#f808").unwrap(),
            Rgba {
                r: 1.0,
                g: 0x88 as f32 / 255.0,
                b: 0.0,
                a: 0x88 as f32 / 255.0,
            }
        ));
        assert!(same_color_8bit(
            parse_color("#ff880080").unwrap(),
            Rgba {
                r: 1.0,
                g: 0x88 as f32 / 255.0,
                b: 0.0,
                a: 0x80 as f32 / 255.0,
            }
        ));
        assert!(same_color_8bit(
            parse_color("rgb(255, 136, 0)").unwrap(),
            rgb(0xFF8800)
        ));
        assert!(same_color_8bit(
            parse_color("rgba(255, 136, 0, 0.5)").unwrap(),
            Rgba {
                r: 1.0,
                g: 0x88 as f32 / 255.0,
                b: 0.0,
                a: 0.5,
            }
        ));
        assert!(same_color_8bit(
            parse_color("rgb(255 136 0 / 50%)").unwrap(),
            Rgba {
                r: 1.0,
                g: 0x88 as f32 / 255.0,
                b: 0.0,
                a: 0.5,
            }
        ));
        assert!(same_color_8bit(
            parse_color("rgb(100%, 0%, 0%)").unwrap(),
            rgb(0xFF0000)
        ));
        assert!(same_color_8bit(
            parse_color("hsl(0, 100%, 50%)").unwrap(),
            rgb(0xFF0000)
        ));
        assert!(same_color_8bit(
            parse_color("hsla(120deg, 100%, 50%, 0.5)").unwrap(),
            Rgba {
                r: 0.0,
                g: 1.0,
                b: 0.0,
                a: 0.5,
            }
        ));
        assert!(same_color_8bit(
            parse_color("hsl(0.5turn 100% 50%)").unwrap(),
            rgb(0x00FFFF)
        ));
    }

    #[test]
    fn parse_color_rejects_invalid_inputs() {
        for bad in [
            "",
            "   ",
            "#12",
            "#12345",
            "#gggggg",
            "rgb(1, 2)",
            "rgb(1, 2 / 0.5)",
            "rgb(1, 2, 3, 4, 5)",
            "hsl(10, 20)",
            "not-a-color",
        ] {
            assert_eq!(parse_color(bad), None, "expected None for `{bad}`");
        }
    }

    #[test]
    fn format_color_respects_format_and_alpha_flag() {
        let orange = rgb(0xFF8800);
        assert_eq!(format_color(orange, ColorFormat::Hex, false), "#ff8800");
        assert_eq!(
            format_color(orange, ColorFormat::Rgb, false),
            "rgb(255 136 0)"
        );
        assert_eq!(
            format_color(orange, ColorFormat::Hsl, true),
            "hsl(32 100% 50%)"
        );

        let translucent = Rgba {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 0.5,
        };
        assert_eq!(
            format_color(translucent, ColorFormat::Hex, false),
            "#ff0000"
        );
        assert_eq!(
            format_color(translucent, ColorFormat::Hex, true),
            "#ff000080"
        );
        assert_eq!(
            format_color(translucent, ColorFormat::Rgb, true),
            "rgb(255 0 0 / 0.5)"
        );
        assert_eq!(
            format_color(translucent, ColorFormat::Hsl, true),
            "hsl(0 100% 50% / 0.5)"
        );
    }

    #[test]
    fn contrasting_text_picks_accessible_ink() {
        assert_eq!(contrasting_text(rgb(0x000000)), rgb(0xFFFFFF));
        assert_eq!(contrasting_text(rgb(0xFFFFFF)), rgb(0x000000));
        assert_eq!(contrasting_text(rgb(0x005EEB)), rgb(0xFFFFFF));
        assert_eq!(contrasting_text(rgb(0xF2D58E)), rgb(0x000000));
        let translucent_white = Rgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 0.1,
        };
        assert_eq!(
            contrasting_text_on(translucent_white, rgb(0x131316)),
            rgb(0xFFFFFF)
        );
    }
}
