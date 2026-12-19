//! The canvas painter of `AiMascot`.
//!
//! The web draws the character as SVG with `linearGradient` / `radialGradient` fills, a
//! `clip-path` to the body and the goo filter of `blob-nav`. GPUI's canvas has none of those, so
//! everything is approximated here:
//!
//! - **No radial gradients.** A radial fill becomes a stack of concentric elliptical bands, each
//!   painted at the alpha the gradient has at its radius (outer bands faint, inner bands strong).
//!   With 14-18 bands over a 96 px mascot the steps are around 1-2 px and read as a soft falloff.
//! - **No arbitrary-path clip.** Interior light is drawn where it fits inside the body (the core,
//!   the volumes and the motes stay inside by construction) and, instead of clipping, the body's
//!   edge is darkened with a stroke of the contour in the depth tone and lit with two or three
//!   inset white rim strokes. Sound rings are capped so they do not leave the body.
//! - **`linear-gradient` has two stops here** (gpui's `Background` carries two). The three-stop body
//!   gradient (`c1 -> c2 -> c3`, `ai-mascot/jelly.ts:260-263`) is approximated with a solid `c2`
//!   base plus a `c1`-to-transparent and a transparent-to-`c3` overlay in the same direction.
//! - **No `blur()` / goo.** Typing melts into three beads by fading the body and showing three
//!   discs with soft (banded) highlights; the web's goo necks are not drawn. See the module docs
//!   of [`super`].
//! - **Paths stay exact**: the outline is the same closed Catmull-Rom through the 32 ring samples,
//!   and eyes/mouth are the same "lens" cubic as `lens()` in `ai-mascot/types.ts`.

use std::f32::consts::TAU;

use gpui::{
    Background, Bounds, Hsla, Path, PathBuilder, Pixels, Point, Window, linear_color_stop,
    linear_gradient, point, px,
};

use super::palette::{PaletteColors, Tone};

/// A point of the 120-wide view box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PointF {
    pub x: f32,
    pub y: f32,
}

impl PointF {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// A closed shape with cubic segments: `start` then `curves` of `[control_a, control_b, end]`.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cubic {
    pub start: PointF,
    pub curves: Vec<[PointF; 3]>,
}

/// A radial-gradient stand-in: concentric bands centred at `(cx, cy)`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Radial {
    pub cx: f32,
    pub cy: f32,
    pub rx: f32,
    pub ry: f32,
    /// Alpha at the centre (multiplied by the body's opacity when painted).
    pub peak: f32,
    pub tone: Tone,
    /// Alpha falloff exponent (`2.0` for the soft volumes, `1.4` for the core).
    pub falloff: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct EllipseStroke {
    pub cx: f32,
    pub cy: f32,
    pub rx: f32,
    pub ry: f32,
    pub rot: f32,
    pub width: f32,
    pub alpha: f32,
    pub tone: Tone,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Brow {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub alpha: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Dot {
    pub cx: f32,
    pub cy: f32,
    pub rx: f32,
    pub ry: f32,
    pub tone: Tone,
}

/// Everything the painter needs for one frame, in the web view box (0 0 120 120).
#[derive(Clone, Debug, Default)]
pub(crate) struct Scene {
    pub body: Option<Cubic>,
    pub body_opacity: f32,
    /// Direction of the body gradient in CSS degrees (0 = up, clockwise).
    pub fill_angle: f32,
    pub depth_rim: Option<(Cubic, f32, f32)>,
    /// Inset white rim strokes: `(outline, width, alpha)`.
    pub rims: Vec<(Cubic, f32, f32)>,
    /// `(cx, cy, radius, alpha)` of the halo behind the body.
    pub halo: (f32, f32, f32, f32),
    /// `(cx, cy, rx, ry, alpha)` of the light on the floor.
    pub shadow: (f32, f32, f32, f32, f32),
    pub core: Option<Radial>,
    pub volumes: Vec<Radial>,
    pub orbits: Vec<EllipseStroke>,
    pub sounds: Vec<EllipseStroke>,
    /// `(cx, cy, r, alpha)`.
    pub motes: Vec<(f32, f32, f32, f32)>,
    pub under: Option<Radial>,
    pub shine: Vec<Radial>,
    /// `(cx, cy, r, alpha)` of the small hard highlight.
    pub shine_dot: Option<(f32, f32, f32, f32)>,
    pub alert: f32,
    pub dim: f32,
    pub dots: Vec<Dot>,
    /// `(cx, cy, rx, ry, alpha)` of the white bead highlights of `typing`.
    pub beads: Vec<(f32, f32, f32, f32, f32)>,
    pub eyes: Vec<Cubic>,
    pub brows: Vec<Brow>,
    pub gems: Vec<Radial>,
    /// `(cx, cy, r, alpha)` of the eye sparkles.
    pub sparkles: Vec<(f32, f32, f32, f32)>,
    pub mouth: Option<Cubic>,
    /// `(cx, cy, rx, ry, alpha)`.
    pub cheeks: Vec<(f32, f32, f32, f32, f32)>,
    /// `(x, y, scale, alpha)`.
    pub zeds: Vec<(f32, f32, f32, f32)>,
    /// `(x, y, scale, rotation, alpha, tone)`.
    pub stars: Vec<(f32, f32, f32, f32, f32, Tone)>,
    pub features_opacity: f32,
}

/// Maps the 120-wide view box onto the canvas bounds (keeps the aspect, centred).
struct Map {
    ox: f32,
    oy: f32,
    s: f32,
}

impl Map {
    fn new(bounds: Bounds<Pixels>) -> Self {
        let w = f32::from(bounds.size.width);
        let h = f32::from(bounds.size.height);
        let s = (w.min(h) / 120.0).max(f32::EPSILON);
        Self {
            ox: f32::from(bounds.origin.x) + (w - 120.0 * s) * 0.5,
            oy: f32::from(bounds.origin.y) + (h - 120.0 * s) * 0.5,
            s,
        }
    }

    fn pt(&self, p: PointF) -> Point<Pixels> {
        point(px(self.ox + p.x * self.s), px(self.oy + p.y * self.s))
    }
}

fn rgba_alpha(c: mk_theme::Rgba, a: f32) -> Hsla {
    Hsla::from(c).opacity(a.clamp(0.0, 1.0))
}

fn build_cubic(map: &Map, shape: &Cubic) -> Option<Path<Pixels>> {
    if shape.curves.is_empty() {
        return None;
    }
    let mut b = PathBuilder::fill();
    b.move_to(map.pt(shape.start));
    for [c1, c2, end] in &shape.curves {
        b.cubic_bezier_to(map.pt(*end), map.pt(*c1), map.pt(*c2));
    }
    b.close();
    b.build().ok()
}

fn build_cubic_stroke(map: &Map, shape: &Cubic, width: f32) -> Option<Path<Pixels>> {
    if shape.curves.is_empty() || width <= 0.0 {
        return None;
    }
    let mut b = PathBuilder::stroke(px(width * map.s));
    b.move_to(map.pt(shape.start));
    for [c1, c2, end] in &shape.curves {
        b.cubic_bezier_to(map.pt(*end), map.pt(*c1), map.pt(*c2));
    }
    b.close();
    b.build().ok()
}

fn ellipse_points(map: &Map, cx: f32, cy: f32, rx: f32, ry: f32, rot: f32) -> Vec<Point<Pixels>> {
    const SEGMENTS: usize = 40;
    let (sin, cos) = rot.to_radians().sin_cos();
    (0..SEGMENTS)
        .map(|i| {
            let a = TAU * (i as f32 / SEGMENTS as f32);
            let (sa, ca) = a.sin_cos();
            let x = ca * rx;
            let y = sa * ry;
            map.pt(PointF::new(cx + x * cos - y * sin, cy + x * sin + y * cos))
        })
        .collect()
}

fn build_polygon(points: &[Point<Pixels>]) -> Option<Path<Pixels>> {
    if points.len() < 3 {
        return None;
    }
    let mut b = PathBuilder::fill();
    b.move_to(points[0]);
    for p in &points[1..] {
        b.line_to(*p);
    }
    b.close();
    b.build().ok()
}

fn fill_polygon(window: &mut Window, points: &[Point<Pixels>], color: impl Into<Background>) {
    if let Some(path) = build_polygon(points) {
        window.paint_path(path, color);
    }
}

#[allow(clippy::too_many_arguments)]
fn fill_ellipse(
    window: &mut Window,
    map: &Map,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    rot: f32,
    color: impl Into<Background>,
) {
    if rx <= 0.0 || ry <= 0.0 {
        return;
    }
    fill_polygon(window, &ellipse_points(map, cx, cy, rx, ry, rot), color);
}

fn stroke_ellipse(window: &mut Window, map: &Map, e: &EllipseStroke, color: Hsla, alpha: f32) {
    if e.rx <= 0.0 || e.ry <= 0.0 || alpha <= 0.001 {
        return;
    }
    let points = ellipse_points(map, e.cx, e.cy, e.rx, e.ry, e.rot);
    let mut b = PathBuilder::stroke(px((e.width * map.s).max(0.35)));
    b.move_to(points[0]);
    for p in &points[1..] {
        b.line_to(*p);
    }
    b.close();
    if let Ok(path) = b.build() {
        window.paint_path(path, Hsla { a: alpha, ..color });
    }
}

/// The radial-gradient stand-in: concentric bands, outer to inner, each at the alpha of its
/// radius. `steps` controls how visibly banded it is (more is softer and costlier).
fn paint_radial(window: &mut Window, map: &Map, r: &Radial, colors: &PaletteColors, alpha: f32) {
    if alpha <= 0.001 || r.rx <= 0.0 || r.ry <= 0.0 {
        return;
    }
    const STEPS: usize = 16;
    let rx = r.rx;
    let ry = r.ry;
    let color = colors.tone(r.tone);
    for k in 0..STEPS {
        let outer = 1.0 - k as f32 / STEPS as f32;
        let inner = 1.0 - (k + 1) as f32 / STEPS as f32;
        let mid = (outer + inner) * 0.5;
        let a = alpha * (1.0 - mid).powf(r.falloff.max(0.5));
        if a <= 0.002 {
            continue;
        }
        let c = Hsla {
            a,
            ..Hsla::from(color)
        };
        if inner <= 0.0001 {
            fill_ellipse(window, map, r.cx, r.cy, rx * outer, ry * outer, 0.0, c);
        } else {
            let outer_pts = ellipse_points(map, r.cx, r.cy, rx * outer, ry * outer, 0.0);
            let inner_pts = ellipse_points(map, r.cx, r.cy, rx * inner, ry * inner, 0.0);
            let mut points = outer_pts;
            points.extend(inner_pts.iter().rev().copied());
            fill_polygon(window, &points, c);
        }
    }
}

fn star_path(map: &Map, x: f32, y: f32, scale: f32, rot: f32) -> Option<Path<Pixels>> {
    let (sin, cos) = rot.to_radians().sin_cos();
    let map_pt = |px_: f32, py_: f32| {
        let sx = px_ * scale;
        let sy = py_ * scale;
        map.pt(PointF::new(
            x + sx * cos - sy * sin,
            y + sx * sin + sy * cos,
        ))
    };
    let mut b = PathBuilder::fill();
    b.move_to(map_pt(0.0, -1.0));
    b.cubic_bezier_to(map_pt(1.0, 0.0), map_pt(0.12, -0.32), map_pt(0.32, -0.12));
    b.cubic_bezier_to(map_pt(0.0, 1.0), map_pt(0.32, 0.12), map_pt(0.12, 0.32));
    b.cubic_bezier_to(map_pt(-1.0, 0.0), map_pt(-0.12, 0.32), map_pt(-0.32, 0.12));
    b.cubic_bezier_to(
        map_pt(0.0, -1.0),
        map_pt(-0.32, -0.12),
        map_pt(-0.12, -0.32),
    );
    b.close();
    b.build().ok()
}

fn zed_path(map: &Map, x: f32, y: f32, scale: f32) -> Option<Path<Pixels>> {
    let p = |x_: f32, y_: f32| map.pt(PointF::new(x + x_ * scale, y + y_ * scale));
    let mut b = PathBuilder::stroke(px(1.7 * scale * map.s));
    b.move_to(p(0.0, 0.0));
    b.line_to(p(5.6, 0.0));
    b.line_to(p(0.0, 6.6));
    b.line_to(p(5.6, 6.6));
    b.build().ok()
}

fn paint_body(window: &mut Window, map: &Map, scene: &Scene, colors: &PaletteColors) {
    let bo = scene.body_opacity.clamp(0.0, 1.0);
    let Some(body) = scene.body.as_ref() else {
        return;
    };
    let Some(path) = build_cubic(map, body) else {
        return;
    };
    let c1 = rgba_alpha(colors.body1, bo);
    let c2 = rgba_alpha(colors.body2, bo);
    let c3 = rgba_alpha(colors.body3, bo);
    if bo >= 0.995 {
        // Base `c2` plus a `c1` fade and a `c3` fade: a two-stop background cannot carry three
        // stops, so the middle of the web gradient becomes the base colour.
        window.paint_path(path.clone(), c2);
        let fade_in = linear_gradient(
            scene.fill_angle,
            linear_color_stop(c1, 0.0),
            linear_color_stop(c1.opacity(0.0), 1.0),
        );
        window.paint_path(path.clone(), fade_in);
        let fade_out = linear_gradient(
            scene.fill_angle,
            linear_color_stop(c3.opacity(0.0), 0.0),
            linear_color_stop(c3, 1.0),
        );
        window.paint_path(path, fade_out);
    } else {
        // While it melts the body only fades: a stack of translucent overlays would double-blend.
        window.paint_path(path, c2);
    }
}

/// Paints a whole `AiMascot` frame.
pub(crate) fn paint_scene(
    scene: &Scene,
    bounds: Bounds<Pixels>,
    colors: &PaletteColors,
    window: &mut Window,
) {
    let map = Map::new(bounds);
    let bo = scene.body_opacity.clamp(0.0, 1.0);

    // Behind it: the halo and the light on the floor.
    if scene.halo.3 > 0.001 {
        let (cx, cy, r, a) = scene.halo;
        let disc = Radial {
            cx,
            cy,
            rx: r,
            ry: r,
            peak: a,
            tone: Tone::Body2,
            falloff: 2.0,
        };
        paint_radial(window, &map, &disc, colors, disc.peak * colors.halo);
    }
    if scene.shadow.4 > 0.001 {
        let (cx, cy, rx, ry, a) = scene.shadow;
        let disc = Radial {
            cx,
            cy,
            rx,
            ry,
            peak: a,
            tone: Tone::Body1,
            falloff: 1.8,
        };
        paint_radial(window, &map, &disc, colors, a);
    }

    // The three beads of `typing`, behind the body.
    for dot in &scene.dots {
        let color = colors.tone(dot.tone);
        fill_ellipse(
            window,
            &map,
            dot.cx,
            dot.cy,
            dot.rx,
            dot.ry,
            0.0,
            Hsla::from(color),
        );
    }

    paint_body(window, &map, scene, colors);

    // Everything inside the gel.
    if bo > 0.001 {
        if let Some((rim, width, alpha)) = &scene.depth_rim
            && let Some(path) = build_cubic_stroke(&map, rim, *width)
        {
            window.paint_path(path, rgba_alpha(colors.depth, alpha * bo));
        }
        for volume in &scene.volumes {
            paint_radial(window, &map, volume, colors, volume.peak * bo);
        }
        if let Some(core) = &scene.core {
            paint_radial(window, &map, core, colors, core.peak * bo);
        }
        for orbit in &scene.orbits {
            stroke_ellipse(
                window,
                &map,
                orbit,
                Hsla::from(colors.tone(orbit.tone)),
                orbit.alpha * bo,
            );
        }
        for sound in &scene.sounds {
            stroke_ellipse(
                window,
                &map,
                sound,
                Hsla::from(colors.tone(sound.tone)),
                sound.alpha * bo,
            );
        }
        for (x, y, r, a) in &scene.motes {
            fill_ellipse(
                window,
                &map,
                *x,
                *y,
                *r,
                *r,
                0.0,
                rgba_alpha(colors.tone(Tone::White), a * bo),
            );
        }
        if let Some(under) = &scene.under {
            paint_radial(window, &map, under, colors, under.peak * bo);
        }
        if scene.alert > 0.001
            && let Some(body) = scene.body.as_ref()
            && let Some(path) = build_cubic(&map, body)
        {
            window.paint_path(path, rgba_alpha(colors.alert, scene.alert * bo));
        }
        if scene.dim > 0.001
            && let Some(body) = scene.body.as_ref()
            && let Some(path) = build_cubic(&map, body)
        {
            window.paint_path(path, rgba_alpha(colors.ink, scene.dim * bo));
        }
        for shine in &scene.shine {
            paint_radial(window, &map, shine, colors, shine.peak * bo);
        }
        if let Some((x, y, r, a)) = scene.shine_dot {
            fill_ellipse(
                window,
                &map,
                x,
                y,
                r,
                r,
                0.0,
                rgba_alpha(colors.tone(Tone::White), a * bo),
            );
        }
        for (rim, width, alpha) in &scene.rims {
            if let Some(path) = build_cubic_stroke(&map, rim, *width) {
                window.paint_path(path, rgba_alpha(colors.tone(Tone::White), alpha * bo));
            }
        }
    }

    // The white bead highlights sit on top of the goo, so they stay sharp.
    for (cx, cy, rx, ry, a) in &scene.beads {
        fill_ellipse(
            window,
            &map,
            *cx,
            *cy,
            *rx,
            *ry,
            0.0,
            rgba_alpha(colors.tone(Tone::White), *a),
        );
    }

    // The face, on its own plane.
    let fo = scene.features_opacity.clamp(0.0, 1.0);
    if fo > 0.001 {
        for (cx, cy, rx, ry, a) in &scene.cheeks {
            fill_ellipse(
                window,
                &map,
                *cx,
                *cy,
                *rx,
                *ry,
                0.0,
                rgba_alpha(colors.cheek, a * fo),
            );
        }
        for brow in &scene.brows {
            let mut b = PathBuilder::stroke(px((2.0 * map.s).max(0.6)));
            b.move_to(map.pt(PointF::new(brow.x0, brow.y0)));
            b.line_to(map.pt(PointF::new(brow.x1, brow.y1)));
            if let Ok(path) = b.build() {
                window.paint_path(path, rgba_alpha(colors.ink, brow.alpha * fo));
            }
        }
        for eye in &scene.eyes {
            if let Some(path) = build_cubic(&map, eye) {
                window.paint_path(path.clone(), rgba_alpha(colors.ink, fo));
            }
            if let Some(path) = build_cubic_stroke(&map, eye, 1.3) {
                window.paint_path(path, rgba_alpha(colors.ink, fo));
            }
        }
        for gem in &scene.gems {
            paint_radial(window, &map, gem, colors, gem.peak * fo);
        }
        for (x, y, r, a) in &scene.sparkles {
            fill_ellipse(
                window,
                &map,
                *x,
                *y,
                *r,
                *r,
                0.0,
                rgba_alpha(colors.tone(Tone::White), a * fo),
            );
        }
        if let Some(mouth) = &scene.mouth {
            if let Some(path) = build_cubic(&map, mouth) {
                window.paint_path(path, rgba_alpha(colors.ink, fo));
            }
            // `stroke-width: 1.3` on the eye and the mouth (`ai-mascot.css:93-98`).
            if let Some(path) = build_cubic_stroke(&map, mouth, 1.3) {
                window.paint_path(path, rgba_alpha(colors.ink, fo));
            }
        }
    }

    // Sleeping z's and the sparkles that left the body.
    for (x, y, scale, a) in &scene.zeds {
        if *a <= 0.001 {
            continue;
        }
        if let Some(path) = zed_path(&map, *x, *y, *scale) {
            window.paint_path(path, rgba_alpha(colors.body2, *a));
        }
    }
    for (x, y, scale, rot, a, tone) in &scene.stars {
        if *a <= 0.001 {
            continue;
        }
        if let Some(path) = star_path(&map, *x, *y, *scale, *rot) {
            window.paint_path(path, rgba_alpha(colors.tone(*tone), *a));
        }
    }
}
