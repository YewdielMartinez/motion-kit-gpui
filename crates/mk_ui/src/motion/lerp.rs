//! [`Lerp`]: linear interpolation for the values the kit animates.

use std::fmt::Debug;

use gpui::{Bounds, Hsla, Pixels, Point, Rgba, Size};

/// Linear interpolation: `t = 0` gives `a`, `t = 1` gives `b`. `t` may leave `0..=1` (overshooting
/// curves such as `SWATCH`), and the geometry extrapolates; colours clamp their channels.
///
/// Implemented for `f32`, [`Pixels`], [`Point`], [`Size`], [`Bounds`] (of any `Lerp` unit),
/// [`Rgba`] and [`Hsla`] (shortest way round the hue). Implement it for your own value to put it in a
/// [`Tween`](super::Tween).
///
/// ```
/// use gpui::{point, px};
/// use mk_ui::motion::lerp;
/// assert_eq!(lerp(10.0_f32, 20.0, 0.5), 15.0);
/// assert_eq!(lerp(point(px(0.), px(0.)), point(px(10.), px(4.)), 0.5), point(px(5.), px(2.)));
/// ```
pub trait Lerp: Copy {
    fn lerp(a: Self, b: Self, t: f32) -> Self;
}

/// `T::lerp(a, b, t)` as a free function.
pub fn lerp<T: Lerp>(a: T, b: T, t: f32) -> T {
    T::lerp(a, b, t)
}

impl Lerp for f32 {
    fn lerp(a: Self, b: Self, t: f32) -> Self {
        a + (b - a) * t
    }
}

impl Lerp for Pixels {
    fn lerp(a: Self, b: Self, t: f32) -> Self {
        a + (b - a) * t
    }
}

impl<T: Lerp + Clone + Debug + Default + PartialEq> Lerp for Point<T> {
    fn lerp(a: Self, b: Self, t: f32) -> Self {
        Point {
            x: T::lerp(a.x, b.x, t),
            y: T::lerp(a.y, b.y, t),
        }
    }
}

impl<T: Lerp + Clone + Debug + Default + PartialEq> Lerp for Size<T> {
    fn lerp(a: Self, b: Self, t: f32) -> Self {
        Size {
            width: T::lerp(a.width, b.width, t),
            height: T::lerp(a.height, b.height, t),
        }
    }
}

impl<T: Lerp + Clone + Debug + Default + PartialEq> Lerp for Bounds<T> {
    fn lerp(a: Self, b: Self, t: f32) -> Self {
        Bounds {
            origin: Point::lerp(a.origin, b.origin, t),
            size: Size::lerp(a.size, b.size, t),
        }
    }
}

impl Lerp for Rgba {
    fn lerp(a: Self, b: Self, t: f32) -> Self {
        let ch = |x: f32, y: f32| (x + (y - x) * t).clamp(0.0, 1.0);
        Rgba {
            r: ch(a.r, b.r),
            g: ch(a.g, b.g),
            b: ch(a.b, b.b),
            a: ch(a.a, b.a),
        }
    }
}

impl Lerp for Hsla {
    fn lerp(a: Self, b: Self, t: f32) -> Self {
        // A grey (or invisible) end has no meaningful hue: take the other end's.
        const GREY: f32 = 1e-3;
        let (ha, hb) = match (a.s < GREY || a.a <= 0.0, b.s < GREY || b.a <= 0.0) {
            (true, false) => (b.h, b.h),
            (false, true) => (a.h, a.h),
            _ => (a.h, b.h),
        };
        // Shortest way round the hue circle (h is 0..1).
        let mut dh = hb - ha;
        if dh > 0.5 {
            dh -= 1.0;
        } else if dh < -0.5 {
            dh += 1.0;
        }
        let ch = |x: f32, y: f32| (x + (y - x) * t).clamp(0.0, 1.0);
        Hsla {
            h: (ha + dh * t).rem_euclid(1.0),
            s: ch(a.s, b.s),
            l: ch(a.l, b.l),
            a: ch(a.a, b.a),
        }
    }
}
