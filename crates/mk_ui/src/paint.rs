//! Canvas painters shared by the data and feedback components (progress ring, radial meter,
//! chart markers, sparkline dot) and the colour key the memoised text layers compare. Private to
//! the crate.

use std::f32::consts::{PI, TAU};

use gpui::{Hsla, PathBuilder, Pixels, Point, Rgba, Window, point, px};

/// Segments of a full circle (an arc takes its share of them).
pub(crate) const RING_SEGMENTS: usize = 72;
/// Segments of a half-circle stroke cap.
const CAP_STEPS: usize = 8;

/// The point at `angle_rad` (0 = 3 o'clock, clockwise in screen space) on a circle.
pub(crate) fn circle_point(centre: Point<Pixels>, radius: f32, angle_rad: f32) -> Point<Pixels> {
    let (sin, cos) = angle_rad.sin_cos();
    point(centre.x + px(radius * cos), centre.y + px(radius * sin))
}

/// A full circle outline (the SVG `<circle stroke>`).
pub(crate) fn paint_ring(
    window: &mut Window,
    centre: Point<Pixels>,
    radius: f32,
    stroke_w: f32,
    color: impl Into<Hsla>,
) {
    if radius <= 0.5 || stroke_w <= 0.0 {
        return;
    }
    let mut builder = PathBuilder::stroke(px(stroke_w));
    for i in 0..RING_SEGMENTS {
        let pt = circle_point(centre, radius, TAU * (i as f32 / RING_SEGMENTS as f32));
        if i == 0 {
            builder.move_to(pt);
        } else {
            builder.line_to(pt);
        }
    }
    builder.close();
    if let Ok(path) = builder.build() {
        window.paint_path(path, color.into());
    }
}

/// An arc stroke with round caps (`stroke-linecap: round`) as one closed polygon, so a
/// translucent colour does not double-blend at the caps. A sweep of a full turn is a ring.
pub(crate) fn paint_arc(
    window: &mut Window,
    centre: Point<Pixels>,
    radius: f32,
    stroke_w: f32,
    start_rad: f32,
    sweep_rad: f32,
    color: impl Into<Hsla>,
) {
    let color: Hsla = color.into();
    if sweep_rad <= 1e-4 || radius <= 0.5 || stroke_w <= 0.0 || color.a <= 0.001 {
        return;
    }
    if sweep_rad >= TAU - 1e-4 {
        paint_ring(window, centre, radius, stroke_w, color);
        return;
    }
    let half_w = stroke_w * 0.5;
    let outer_r = radius + half_w;
    let inner_r = (radius - half_w).max(0.0);
    let steps = ((sweep_rad / TAU) * RING_SEGMENTS as f32).ceil().max(6.0) as usize;
    let a0 = start_rad;
    let a1 = start_rad + sweep_rad;

    let mut builder = PathBuilder::fill();
    builder.move_to(circle_point(centre, outer_r, a0));
    for i in 1..=steps {
        builder.line_to(circle_point(
            centre,
            outer_r,
            a0 + sweep_rad * (i as f32 / steps as f32),
        ));
    }
    let end_cap = circle_point(centre, radius, a1);
    for j in 1..=CAP_STEPS {
        builder.line_to(circle_point(
            end_cap,
            half_w,
            a1 + PI * (j as f32 / CAP_STEPS as f32),
        ));
    }
    for i in 1..=steps {
        builder.line_to(circle_point(
            centre,
            inner_r,
            a1 - sweep_rad * (i as f32 / steps as f32),
        ));
    }
    let start_cap = circle_point(centre, radius, a0);
    for j in 1..=CAP_STEPS {
        builder.line_to(circle_point(
            start_cap,
            half_w,
            a0 + PI + PI * (j as f32 / CAP_STEPS as f32),
        ));
    }
    builder.close();
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

/// A filled disc of radius `r` centred on `(cx, cy)` (window coordinates).
pub(crate) fn paint_disc(window: &mut Window, cx: f32, cy: f32, r: f32, color: impl Into<Hsla>) {
    if r <= 0.0 {
        return;
    }
    let steps = if r > 6.0 { 24 } else { 16 };
    let mut dot = PathBuilder::fill();
    for s in 0..steps {
        let a = (s as f32 / steps as f32) * TAU;
        let p = point(px(cx + r * a.cos()), px(cy + r * a.sin()));
        if s == 0 {
            dot.move_to(p);
        } else {
            dot.line_to(p);
        }
    }
    dot.close();
    if let Ok(path) = dot.build() {
        window.paint_path(path, color.into());
    }
}

/// A colour packed as `0xRRGGBBAA`, for cheap equality keys of memoised layers.
pub(crate) fn rgba_bits(c: Rgba) -> u32 {
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    (ch(c.r) << 24) | (ch(c.g) << 16) | (ch(c.b) << 8) | ch(c.a)
}
