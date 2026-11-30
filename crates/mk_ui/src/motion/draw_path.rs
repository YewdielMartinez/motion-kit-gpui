//! Lote 1e: `DrawPath` (a stroke drawn by progress `0..=1`: check draw-in, timeline lines,
//! branches), the web `stroke-dashoffset` / `drawSVG` trick on a canvas.
//!
//! A path is one or more **polylines** (points in a "view box" such as the web's `0 0 24 24`),
//! given as points ([`DrawPath::polyline`]) or as an SVG path string ([`DrawPath::svg`]). The view
//! box is scaled to fit the canvas and centred. The stroke is trimmed to `progress` of the total
//! length: it grows from the first point; with several polylines they are drawn one after the
//! other ([`DrawMode::Sequential`], a line then its branch) or together ([`DrawMode::Parallel`],
//! each by the same fraction of its own length).
//!
//! - **Progress is explicit or timed.** [`DrawPath::progress`] paints a given `0..=1` (a scroll
//!   or an external value drives it). [`DrawPath::animate`] times it from an `Option<Instant>`
//!   with a duration and a curve: `None` means "at rest, fully drawn" (so a checked box that
//!   was checked long ago needs no state), `Some(start)` draws in and asks for frames only until
//!   it lands.
//! - **Reduced motion** shows the final state (progress 1) instantly and asks for no frames.
//! - **Cheap.** No allocation per frame beyond the tessellated stroke the `PathBuilder` makes.
//!   Round caps are two dots (gpui's `StrokeOptions` cap setting is not reachable from this
//!   crate), mitre joins are the default.
//!
//! ```no_run
//! use std::time::Instant;
//! use gpui::{IntoElement, ParentElement, Styled, div, px};
//! use mk_ui::motion::{DrawPath, duration, ease};
//! use mk_theme::Theme;
//!
//! // `checked_at: Option<Instant>` is set to `Some(now())` when the box becomes checked.
//! fn check_mark(theme: &Theme, checked_at: Option<Instant>) -> impl IntoElement {
//!     div().relative().size(px(18.)).child(
//!         DrawPath::check(theme.colors.on_accent_strong)
//!             .width(px(2.5))
//!             .animate(checked_at, duration::FAST, ease::SIGNATURE),
//!     )
//! }
//! ```

use std::borrow::Cow;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Hsla, IntoElement, PathBuilder, Pixels, RenderOnce, Styled, Window, canvas, point,
    px, size, transparent_black,
};
use mk_theme::motion::Ease;

use super::{now, progress, reduced_motion, request_frame};

/// A point in the path's view box.
pub type PathPoint = [f32; 2];

/// How several polylines share the progress.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrawMode {
    /// One after the other, by their lengths (a line, then the branch that leaves it). Default.
    #[default]
    Sequential,
    /// All at once, each by the same fraction of its own length.
    Parallel,
}

/// Length of a polyline.
pub fn polyline_length(points: &[PathPoint]) -> f32 {
    points
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum()
}

/// Calls `emit` with the points of `points` trimmed to `length` from its start: the vertices that
/// fit, then the point where the length runs out. Lengths beyond the total give the whole line;
/// zero or less gives just the first point. Allocates nothing.
pub fn trim_polyline(points: &[PathPoint], length: f32, mut emit: impl FnMut(PathPoint)) {
    let Some(&first) = points.first() else {
        return;
    };
    emit(first);
    let mut left = length;
    for w in points.windows(2) {
        if left <= 0.0 {
            return;
        }
        let seg = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        if seg <= left {
            emit(w[1]);
            left -= seg;
        } else {
            let f = left / seg;
            emit([
                w[0][0] + (w[1][0] - w[0][0]) * f,
                w[0][1] + (w[1][1] - w[0][1]) * f,
            ]);
            return;
        }
    }
}

/// A stroke drawn along one or more polylines by progress. See the [module docs](self).
///
/// ```
/// use mk_ui::motion::{DrawPath, trim_polyline};
///
/// // The web check, `M5 12.5l4.5 4.5L19 7.5` in a 24 x 24 view box.
/// let check = DrawPath::check(gpui::hsla(0.0, 0.0, 1.0, 1.0)).progress(0.5);
/// assert_eq!(check.polylines().len(), 1);
/// assert_eq!(check.polylines()[0].len(), 3);
///
/// let mut seen = Vec::new();
/// trim_polyline(&check.polylines()[0], 0.0, |p| seen.push(p));
/// assert_eq!(seen, vec![[5.0, 12.5]]);
/// ```
#[derive(Clone, Debug, IntoElement)]
pub struct DrawPath {
    view: [f32; 2],
    lines: Vec<Cow<'static, [PathPoint]>>,
    width: f32,
    color: Hsla,
    mode: DrawMode,
    round_caps: bool,
    drive: Drive,
}

#[derive(Clone, Copy, Debug)]
enum Drive {
    Value(f32),
    Timed {
        started: Option<Instant>,
        dur: Duration,
        ease: Ease,
    },
}

/// The web check mark (`M5 12.5l4.5 4.5L19 7.5`, view box 24 x 24).
const CHECK: [PathPoint; 3] = [[5.0, 12.5], [9.5, 17.0], [19.0, 7.5]];

impl DrawPath {
    /// An empty path in a `view_w` x `view_h` view box (add lines with [`DrawPath::polyline`] or
    /// build it from [`DrawPath::svg`]). Fully drawn, 2 px wide.
    pub fn new(view_w: f32, view_h: f32, color: impl Into<Hsla>) -> Self {
        Self {
            view: [view_w.max(f32::EPSILON), view_h.max(f32::EPSILON)],
            lines: Vec::new(),
            width: 2.0,
            color: color.into(),
            mode: DrawMode::Sequential,
            round_caps: true,
            drive: Drive::Value(1.0),
        }
    }

    /// The web check mark in a 24 x 24 view box. Typical widths: 2 to 2.5 px.
    pub fn check(color: impl Into<Hsla>) -> Self {
        Self::new(24.0, 24.0, color).polyline(Cow::Borrowed(&CHECK[..]))
    }

    /// A path from SVG path data: `M`, `L`, `H`, `V`, `C`, `Q` and `Z` (absolute and relative).
    /// Curves are flattened to straight segments; parsing stops at the first command it does not
    /// know (`A`, `S`, `T`), keeping what it read.
    pub fn svg(view_w: f32, view_h: f32, d: &str, color: impl Into<Hsla>) -> Self {
        let mut path = Self::new(view_w, view_h, color);
        path.lines = parse_svg(d).into_iter().map(Cow::Owned).collect();
        path
    }

    /// Adds a polyline (`&'static [[f32; 2]]` costs nothing; a `Vec` is moved in).
    #[must_use]
    pub fn polyline(mut self, points: impl Into<Cow<'static, [PathPoint]>>) -> Self {
        let points = points.into();
        if points.len() >= 2 {
            self.lines.push(points);
        }
        self
    }

    /// Stroke width in pixels (default 2).
    #[must_use]
    pub fn width(mut self, width: Pixels) -> Self {
        self.width = f32::from(width).max(0.0);
        self
    }

    /// Whether the two ends get a round cap (default `true`).
    #[must_use]
    pub fn round_caps(mut self, round: bool) -> Self {
        self.round_caps = round;
        self
    }

    /// How the polylines share the progress (default [`DrawMode::Sequential`]).
    #[must_use]
    pub fn mode(mut self, mode: DrawMode) -> Self {
        self.mode = mode;
        self
    }

    /// Paints exactly this much of the stroke (`0..=1`, clamped). No time, no frames: the caller
    /// drives it (a scroll position, a [`Tween`](super::Tween) of its own).
    #[must_use]
    pub fn progress(mut self, progress: f32) -> Self {
        self.drive = Drive::Value(progress.clamp(0.0, 1.0));
        self
    }

    /// Draws in over `dur` from `started` with `ease` (the curve may overshoot; the progress is
    /// clamped). `None` is at rest: fully drawn. Under reduced motion it is fully drawn at once.
    #[must_use]
    pub fn animate(
        mut self,
        started: impl Into<Option<Instant>>,
        dur: Duration,
        ease: Ease,
    ) -> Self {
        self.drive = Drive::Timed {
            started: started.into(),
            dur,
            ease,
        };
        self
    }

    /// The polylines, in view-box coordinates.
    pub fn polylines(&self) -> &[Cow<'static, [PathPoint]>] {
        &self.lines
    }

    /// Whether a timed draw-in is still running at `at` (so the element asks for frames).
    pub fn is_running_at(&self, at: Instant) -> bool {
        match self.drive {
            Drive::Timed {
                started: Some(s),
                dur,
                ..
            } => !reduced_motion() && progress(s, dur, at) < 1.0,
            _ => false,
        }
    }

    /// The `0..=1` progress painted at `at`.
    pub fn progress_at(&self, at: Instant) -> f32 {
        match self.drive {
            Drive::Value(v) => v,
            Drive::Timed { started: None, .. } => 1.0,
            Drive::Timed {
                started: Some(s),
                dur,
                ease,
            } => ease.solve(progress(s, dur, at)).clamp(0.0, 1.0),
        }
    }

    /// How much of line `index` (view-box length) is visible at `progress`.
    fn visible_len(&self, index: usize, progress: f32) -> f32 {
        match self.mode {
            DrawMode::Parallel => polyline_length(&self.lines[index]) * progress,
            DrawMode::Sequential => {
                let total: f32 = self.lines.iter().map(|l| polyline_length(l)).sum();
                let before: f32 = self.lines[..index].iter().map(|l| polyline_length(l)).sum();
                (total * progress - before).clamp(0.0, polyline_length(&self.lines[index]))
            }
        }
    }

    /// The visible points of every polyline at `progress`, in view-box coordinates (what the
    /// canvas strokes). Allocates; meant for tests and for callers that draw it themselves.
    pub fn visible(&self, progress: f32) -> Vec<Vec<PathPoint>> {
        let progress = progress.clamp(0.0, 1.0);
        (0..self.lines.len())
            .map(|i| {
                let mut out = Vec::new();
                trim_polyline(&self.lines[i], self.visible_len(i, progress), |p| {
                    out.push(p)
                });
                out
            })
            .collect()
    }

    fn paint(&self, progress: f32, bounds: Bounds<Pixels>, window: &mut Window) {
        let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let scale = (bw / self.view[0]).min(bh / self.view[1]);
        if !scale.is_finite() || scale <= 0.0 || self.width <= 0.0 {
            return;
        }
        let ox = f32::from(bounds.origin.x) + (bw - self.view[0] * scale) * 0.5;
        let oy = f32::from(bounds.origin.y) + (bh - self.view[1] * scale) * 0.5;
        let map = |p: PathPoint| point(px(ox + p[0] * scale), px(oy + p[1] * scale));

        for i in 0..self.lines.len() {
            let len = self.visible_len(i, progress);
            let line = &self.lines[i];
            // Not reached yet (a later branch, or progress 0): nothing, not even a cap dot.
            if len <= 0.0 {
                continue;
            }
            let mut builder = PathBuilder::stroke(px(self.width));
            let mut first = true;
            let mut tip = line[0];
            trim_polyline(line, len, |p| {
                if first {
                    builder.move_to(map(p));
                    first = false;
                } else {
                    builder.line_to(map(p));
                }
                tip = p;
            });
            // A single point has no stroke; only the cap dots show.
            if len > 1e-4
                && let Ok(path) = builder.build()
            {
                window.paint_path(path, self.color);
            }
            if self.round_caps {
                let r = px(self.width * 0.5);
                for p in [line[0], tip] {
                    window.paint_quad(gpui::quad(
                        Bounds::centered_at(map(p), size(r * 2.0, r * 2.0)),
                        r,
                        self.color,
                        px(0.),
                        transparent_black(),
                        gpui::BorderStyle::default(),
                    ));
                }
            }
        }
    }
}

impl RenderOnce for DrawPath {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let at = now();
        let p = self.progress_at(at);
        if self.is_running_at(at) {
            request_frame(window);
        }
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                self.paint(p, bounds, window);
            },
        )
        .absolute()
        .size_full()
    }
}

// ---------------------------------------------------------------------------------------------
// SVG path data

const CURVE_STEPS: usize = 12;

/// A minimal SVG path parser (see [`DrawPath::svg`]). Each `M` starts a polyline; `Z` closes it.
fn parse_svg(d: &str) -> Vec<Vec<PathPoint>> {
    let b = d.as_bytes();
    let mut i = 0;
    let mut out: Vec<Vec<PathPoint>> = Vec::new();
    let mut cur: Vec<PathPoint> = Vec::new();
    let mut pos = [0.0_f32; 2];
    let mut start = [0.0_f32; 2];
    let mut cmd = b'M';

    let flush = |cur: &mut Vec<PathPoint>, out: &mut Vec<Vec<PathPoint>>| {
        if cur.len() >= 2 {
            out.push(std::mem::take(cur));
        } else {
            cur.clear();
        }
    };

    loop {
        skip_sep(b, &mut i);
        if i >= b.len() {
            break;
        }
        if b[i].is_ascii_alphabetic() {
            cmd = b[i];
            i += 1;
            if matches!(cmd, b'Z' | b'z') {
                if !cur.is_empty() {
                    cur.push(start);
                }
                flush(&mut cur, &mut out);
                pos = start;
                continue;
            }
        } else if matches!(cmd, b'M') {
            cmd = b'L';
        } else if matches!(cmd, b'm') {
            cmd = b'l';
        }
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (pos[0], pos[1]) } else { (0.0, 0.0) };
        let n = |i: &mut usize| number(b, i);
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let (Some(x), Some(y)) = (n(&mut i), n(&mut i)) else {
                    break;
                };
                flush(&mut cur, &mut out);
                pos = [ox + x, oy + y];
                start = pos;
                cur.push(pos);
            }
            b'L' => {
                let (Some(x), Some(y)) = (n(&mut i), n(&mut i)) else {
                    break;
                };
                pos = [ox + x, oy + y];
                if cur.is_empty() {
                    cur.push(start);
                }
                cur.push(pos);
            }
            b'H' => {
                let Some(x) = n(&mut i) else { break };
                pos[0] = ox + x;
                if cur.is_empty() {
                    cur.push(start);
                }
                cur.push(pos);
            }
            b'V' => {
                let Some(y) = n(&mut i) else { break };
                pos[1] = oy + y;
                if cur.is_empty() {
                    cur.push(start);
                }
                cur.push(pos);
            }
            b'Q' => {
                let (Some(x1), Some(y1), Some(x), Some(y)) =
                    (n(&mut i), n(&mut i), n(&mut i), n(&mut i))
                else {
                    break;
                };
                let (c, e) = ([ox + x1, oy + y1], [ox + x, oy + y]);
                if cur.is_empty() {
                    cur.push(start);
                }
                for s in 1..=CURVE_STEPS {
                    let t = s as f32 / CURVE_STEPS as f32;
                    let u = 1.0 - t;
                    cur.push([
                        u * u * pos[0] + 2.0 * u * t * c[0] + t * t * e[0],
                        u * u * pos[1] + 2.0 * u * t * c[1] + t * t * e[1],
                    ]);
                }
                pos = e;
            }
            b'C' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    n(&mut i),
                    n(&mut i),
                    n(&mut i),
                    n(&mut i),
                    n(&mut i),
                    n(&mut i),
                ) else {
                    break;
                };
                let (c1, c2, e) = ([ox + x1, oy + y1], [ox + x2, oy + y2], [ox + x, oy + y]);
                if cur.is_empty() {
                    cur.push(start);
                }
                for s in 1..=CURVE_STEPS {
                    let t = s as f32 / CURVE_STEPS as f32;
                    let u = 1.0 - t;
                    let (a, bb, c, dd) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                    cur.push([
                        a * pos[0] + bb * c1[0] + c * c2[0] + dd * e[0],
                        a * pos[1] + bb * c1[1] + c * c2[1] + dd * e[1],
                    ]);
                }
                pos = e;
            }
            _ => break,
        }
    }
    flush(&mut cur, &mut out);
    out
}

fn skip_sep(b: &[u8], i: &mut usize) {
    while *i < b.len() && (b[*i].is_ascii_whitespace() || b[*i] == b',') {
        *i += 1;
    }
}

/// Reads one SVG number (`-1.5`, `.5`, `1e-3`), skipping separators first.
fn number(b: &[u8], i: &mut usize) -> Option<f32> {
    skip_sep(b, i);
    let s = *i;
    let mut j = s;
    if j < b.len() && matches!(b[j], b'+' | b'-') {
        j += 1;
    }
    let mut dot = false;
    while j < b.len() {
        match b[j] {
            b'0'..=b'9' => j += 1,
            b'.' if !dot => {
                dot = true;
                j += 1;
            }
            _ => break,
        }
    }
    if j < b.len() && matches!(b[j], b'e' | b'E') {
        let mut k = j + 1;
        if k < b.len() && matches!(b[k], b'+' | b'-') {
            k += 1;
        }
        if k < b.len() && b[k].is_ascii_digit() {
            while k < b.len() && b[k].is_ascii_digit() {
                k += 1;
            }
            j = k;
        }
    }
    let v = std::str::from_utf8(&b[s..j]).ok()?.parse::<f32>().ok()?;
    *i = j;
    Some(v)
}

#[cfg(test)]
mod tests {
    use gpui::{Context, IntoElement, ParentElement, Render, Styled, TestAppContext, div, px};

    use super::*;
    use crate::motion::testing::{
        self, FrameProbe, advance, freeze_clock, reduced_motion_override,
    };
    use crate::motion::{duration, ease};

    const WHITE: Hsla = Hsla {
        h: 0.0,
        s: 0.0,
        l: 1.0,
        a: 1.0,
    };

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn trimming_follows_the_length() {
        let line = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]];
        assert!(close(polyline_length(&line), 20.0));
        let collect = |len| {
            let mut v = Vec::new();
            trim_polyline(&line, len, |p| v.push(p));
            v
        };
        assert_eq!(collect(0.0), vec![[0.0, 0.0]]);
        assert_eq!(collect(5.0), vec![[0.0, 0.0], [5.0, 0.0]]);
        assert_eq!(collect(10.0), vec![[0.0, 0.0], [10.0, 0.0]]);
        assert_eq!(collect(15.0), vec![[0.0, 0.0], [10.0, 0.0], [10.0, 5.0]]);
        assert_eq!(collect(99.0), line.to_vec());
        assert!(collect(-1.0).len() == 1);
    }

    #[test]
    fn sequential_and_parallel_share_the_progress() {
        let a = [[0.0, 0.0], [10.0, 0.0]];
        let b = [[0.0, 5.0], [0.0, 25.0]];
        let seq = DrawPath::new(24.0, 24.0, WHITE)
            .polyline(a.to_vec())
            .polyline(b.to_vec());
        // 30 long in total: at 1/3 the first line is complete and the branch has not started.
        let v = seq.visible(1.0 / 3.0);
        assert_eq!(v[0], a.to_vec());
        assert_eq!(v[1], vec![[0.0, 5.0]]);
        let v = seq.visible(0.5);
        assert!(close(v[1].last().unwrap()[1], 10.0));
        // Parallel: both at half of their own length.
        let par = seq.mode(DrawMode::Parallel);
        let v = par.visible(0.5);
        assert!(close(v[0].last().unwrap()[0], 5.0));
        assert!(close(v[1].last().unwrap()[1], 15.0));
    }

    #[test]
    fn svg_paths_parse() {
        let p = DrawPath::svg(24.0, 24.0, "M5 12.5l4.5 4.5L19 7.5", WHITE);
        assert_eq!(p.polylines().len(), 1);
        assert_eq!(p.polylines()[0].as_ref(), &CHECK[..]);

        // Two subpaths, H / V, closed shape, comma and sign separators.
        let p = DrawPath::svg(24.0, 24.0, "M2,2 H10 v8 z M20-20 L20 -10", WHITE);
        assert_eq!(p.polylines().len(), 2);
        assert_eq!(
            p.polylines()[0].as_ref(),
            &[[2.0, 2.0], [10.0, 2.0], [10.0, 10.0], [2.0, 2.0]][..]
        );
        assert_eq!(
            p.polylines()[1].as_ref(),
            &[[20.0, -20.0], [20.0, -10.0]][..]
        );

        // A curve flattens; an unknown command stops the parse but keeps what was read.
        let p = DrawPath::svg(10.0, 10.0, "M0 0 Q5 10 10 0 A1 1 0 0 1 5 5", WHITE);
        assert_eq!(p.polylines().len(), 1);
        assert_eq!(p.polylines()[0].len(), 1 + CURVE_STEPS);
        assert!(close(p.polylines()[0][CURVE_STEPS][0], 10.0));
        assert!(DrawPath::svg(10.0, 10.0, "", WHITE).polylines().is_empty());
        assert!(
            DrawPath::svg(10.0, 10.0, "M1", WHITE)
                .polylines()
                .is_empty()
        );
    }

    #[test]
    fn timed_progress_lands_and_reduced_motion_is_final() {
        let _clock = freeze_clock();
        let start = now();
        {
            let _r = reduced_motion_override(false);
            let p = DrawPath::check(WHITE).animate(start, duration::BASE, ease::WIPE);
            assert_eq!(p.progress_at(start), 0.0);
            assert!(p.is_running_at(start));
            let mid = p.progress_at(start + Duration::from_millis(225));
            assert!(mid > 0.0 && mid < 1.0, "{mid}");
            advance(Duration::from_millis(450));
            assert_eq!(p.progress_at(now()), 1.0);
            assert!(!p.is_running_at(now()));
            // At rest (never started) it is fully drawn and quiet.
            let rest = DrawPath::check(WHITE).animate(None, duration::BASE, ease::WIPE);
            assert_eq!(rest.progress_at(now()), 1.0);
            assert!(!rest.is_running_at(now()));
            // An overshooting curve is clamped.
            let pop = DrawPath::check(WHITE).animate(start, duration::BASE, ease::SWATCH);
            for ms in (0..450).step_by(10) {
                let v = pop.progress_at(start + Duration::from_millis(ms));
                assert!((0.0..=1.0).contains(&v));
            }
        }
        let _r = reduced_motion_override(true);
        let p = DrawPath::check(WHITE).animate(now(), duration::BASE, ease::WIPE);
        assert_eq!(p.progress_at(now()), 1.0);
        assert!(!p.is_running_at(now()));
    }

    struct Host {
        path: DrawPath,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .relative()
                .size(px(24.))
                .child(self.path.clone().width(px(2.5)))
        }
    }

    #[gpui::test]
    fn it_requests_frames_only_while_it_runs(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Host {
            path: DrawPath::check(WHITE),
        });
        testing::assert_idle(vcx);

        view.update(vcx, |v, _| {
            v.path = DrawPath::check(WHITE).animate(now(), duration::BASE, ease::SIGNATURE);
        });
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert!(probe.requested() > 0);

        testing::settle(vcx);
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn an_explicit_progress_never_requests_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let (_view, vcx) = crate::testing::open_window(cx, |_, _| Host {
            path: DrawPath::check(WHITE).progress(0.4),
        });
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_never_requests_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Host {
            path: DrawPath::check(WHITE),
        });
        view.update(vcx, |v, _| {
            v.path = DrawPath::check(WHITE).animate(now(), duration::SLOW, ease::SIGNATURE);
        });
        testing::assert_idle(vcx);
    }
}
