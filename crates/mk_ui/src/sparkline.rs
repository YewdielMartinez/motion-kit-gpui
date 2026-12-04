//! `Sparkline`: compact inline area/line chart in `canvas` (the stat card's sparkline,
//! `stat-card/engine.ts`).
//!
//! Motion (web `stat-card/engine.ts:181-185,234-236`):
//! - **Entrance** (from [`Sparkline::animate_from`]): the line draws itself in 900 ms `WIPE`
//!   (`stroke-dashoffset`), the area fades in 500 ms `power1.out` after 400 ms, and the end dot
//!   pops `scale 0 -> 1` in 300 ms `POP` after 850 ms.
//! - **New data** of the same length: the points morph from where they are drawn to the new ones
//!   in 600 ms `SWATCH`. Another length is drawn at once.
//! - Reduced motion: the final state at once; nothing asks for frames at rest.
//!
//! ```ignore
//! Sparkline::new(&theme, vec![12.0, 18.0, 14.0, 26.0, 31.0])
//!     .width(px(120.0))
//!     .height(px(36.0))
//! ```

use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ElementId, Hsla, IntoElement, PathBuilder, Pixels, RenderOnce, SharedString,
    Styled, Window, canvas, point, px,
};
use mk_theme::{Rgba, Theme};

use crate::motion::{self, ease, gsap, polyline_length, trim_polyline};
use crate::paint::paint_disc;

/// Line draw-in of the entrance (`900 ms`, `WIPE`, `stat-card/engine.ts:234`).
pub const SPARKLINE_DRAW_DURATION: Duration = Duration::from_millis(900);

/// End-dot pop (`300 ms`, `POP`, after 850 ms, `stat-card/engine.ts:236`).
pub const SPARKLINE_DOT_POP_DURATION: Duration = Duration::from_millis(300);

/// Area fade (`500 ms` `power1.out` after `400 ms`, `stat-card/engine.ts:235`).
const AREA_FADE: Duration = Duration::from_millis(500);
const AREA_DELAY: Duration = Duration::from_millis(400);
const DOT_DELAY: Duration = Duration::from_millis(850);
/// Point morph on new data (`600 ms`, `SWATCH`, `stat-card/engine.ts:181-185`).
const MORPH_DURATION: Duration = Duration::from_millis(600);
const DOT_RADIUS: f32 = 3.5;

/// `(line, area opacity, dot scale)` of the entrance `elapsed` after it started, for a draw-in
/// of `draw` (900 ms by default).
fn entrance_at(elapsed: Duration, draw: Duration) -> (f32, f32, f32) {
    let share = |e: Duration, total: Duration| {
        if total.is_zero() {
            1.0
        } else {
            (e.as_secs_f32() / total.as_secs_f32()).clamp(0.0, 1.0)
        }
    };
    let line = ease::WIPE.solve(share(elapsed, draw)).clamp(0.0, 1.0);
    let area = gsap::POWER1_OUT.solve(share(elapsed.saturating_sub(AREA_DELAY), AREA_FADE));
    let dot = ease::POP
        .solve(share(
            elapsed.saturating_sub(DOT_DELAY),
            SPARKLINE_DOT_POP_DURATION,
        ))
        .max(0.0);
    (line, area, dot)
}

/// Length of the whole entrance (the latest of line, area and dot).
fn entrance_len(draw: Duration) -> Duration {
    draw.max(AREA_DELAY + AREA_FADE)
        .max(DOT_DELAY + SPARKLINE_DOT_POP_DURATION)
}

/// Normalizes `values` into `[x, y]` canvas points inside `[pad..=width-pad, pad..=height-pad]`.
///
/// Higher numeric values map to smaller `y` coordinates (visual top).
///
/// ```
/// use mk_ui::sparkline::sparkline_points;
///
/// let pts = sparkline_points(&[10.0, 20.0, 30.0], 100.0, 40.0, 4.0);
/// assert_eq!(pts.len(), 3);
/// assert!(pts[0][1] > pts[2][1]);
/// ```
pub fn sparkline_points(values: &[f32], width: f32, height: f32, pad: f32) -> Vec<[f32; 2]> {
    if values.is_empty() || width <= 0.0 || height <= 0.0 {
        return Vec::new();
    }
    let usable_w = (width - pad * 2.0).max(1.0);
    let usable_h = (height - pad * 2.0).max(1.0);
    if values.len() == 1 {
        let mid_y = pad + usable_h * 0.5;
        return vec![[pad, mid_y], [pad + usable_w, mid_y]];
    }
    let min_v = values.iter().copied().fold(f32::INFINITY, f32::min);
    let max_v = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let span = max_v - min_v;
    let denom = (values.len() - 1) as f32;
    values
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let x = pad + (i as f32 / denom) * usable_w;
            let norm = if span.abs() <= f32::EPSILON {
                0.5
            } else {
                (v - min_v) / span
            };
            let y = pad + (1.0 - norm) * usable_h;
            [x, y]
        })
        .collect()
}

/// Points of `values` normalised to the unit box (`sparkline_points` with no padding).
fn unit_points(values: &[f32]) -> Vec<[f32; 2]> {
    sparkline_points(values, 1.0, 1.0, 0.0)
}

struct SparklineState {
    prev_values: Vec<f32>,
    prev_prev_values: Vec<f32>,
    colliding: bool,
    last_animate_from: Option<Instant>,
    entered_at: Option<Instant>,
    /// The unit points drawn when the data changed, and when (the morph's start).
    morph: Option<(Vec<[f32; 2]>, Instant)>,
}

/// What one frame of a sparkline paints besides its values.
#[derive(Clone, Copy)]
struct SparkFrame {
    line: f32,
    area: f32,
    dot: f32,
    morph: f32,
}

/// Compact inline trend line / area sparkline.
#[derive(IntoElement)]
pub struct Sparkline {
    id: Option<ElementId>,
    values: Vec<f32>,
    width: Pixels,
    height: Pixels,
    color: Rgba,
    stroke_width: Pixels,
    fill_area: bool,
    show_last_dot: bool,
    animate_from: Option<Instant>,
    duration: Duration,
}

impl Sparkline {
    pub fn new(theme: &Theme, values: Vec<f32>) -> Self {
        Self {
            id: None,
            values,
            width: px(108.0),
            height: px(36.0),
            color: theme.colors.accent,
            stroke_width: px(1.75),
            fill_area: true,
            show_last_dot: true,
            animate_from: None,
            duration: SPARKLINE_DRAW_DURATION,
        }
    }

    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn width(mut self, width: Pixels) -> Self {
        self.width = width.max(px(16.0));
        self
    }

    pub fn height(mut self, height: Pixels) -> Self {
        self.height = height.max(px(12.0));
        self
    }

    pub fn color(mut self, color: Rgba) -> Self {
        self.color = color;
        self
    }

    pub fn stroke_width(mut self, width: Pixels) -> Self {
        self.stroke_width = width.max(px(0.5));
        self
    }

    pub fn fill_area(mut self, fill: bool) -> Self {
        self.fill_area = fill;
        self
    }

    pub fn show_last_dot(mut self, show: bool) -> Self {
        self.show_last_dot = show;
        self
    }

    /// Shows or hides the final point dot (it pops `scale 0 -> 1` at the end of the entrance).
    /// Enabled by default.
    pub fn show_end_dot(mut self, show: bool) -> Self {
        self.show_last_dot = show;
        self
    }

    /// Plays the entrance from `started` (a new instant replays it).
    pub fn animate_from(mut self, started: Option<Instant>) -> Self {
        self.animate_from = started;
        self
    }

    /// Length of the line draw-in (default [`SPARKLINE_DRAW_DURATION`]).
    pub fn duration(mut self, dur: Duration) -> Self {
        self.duration = dur.max(Duration::from_millis(1));
        self
    }
}

impl RenderOnce for Sparkline {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let at = motion::now();
        let reduced = motion::reduced_motion();
        let has_explicit_id = self.id.is_some();
        let state_key = match self.id {
            Some(id) => {
                ElementId::NamedChild(Box::new(id), SharedString::new_static("spark-state"))
            }
            None => ElementId::Name(SharedString::new_static("mk-sparkline-state")),
        };

        let init_anim = self.animate_from;
        let state = window.use_keyed_state(state_key, cx, |_, _| SparklineState {
            prev_values: self.values.clone(),
            prev_prev_values: self.values.clone(),
            colliding: false,
            last_animate_from: init_anim,
            entered_at: init_anim.filter(|_| !reduced),
            morph: None,
        });

        let draw = self.duration;
        let (frame, morph_from) = state.update(cx, |st, _| {
            if self.animate_from != st.last_animate_from {
                st.last_animate_from = self.animate_from;
                st.entered_at = self.animate_from.filter(|_| !reduced);
                st.morph = None;
                st.prev_values.clone_from(&self.values);
                st.prev_prev_values.clone_from(&self.values);
            } else if st.prev_values != self.values {
                if !has_explicit_id && self.values == st.prev_prev_values {
                    st.colliding = true;
                }
                // Morph from what is drawn now (mid-morph included) when the length holds.
                let from = (!reduced && !st.colliding && st.prev_values.len() == self.values.len())
                    .then(|| {
                        let target = unit_points(&st.prev_values);
                        match &st.morph {
                            Some((from, start)) => {
                                let k = ease::SWATCH.solve(motion::progress(
                                    *start,
                                    MORPH_DURATION,
                                    at,
                                ));
                                from.iter()
                                    .zip(&target)
                                    .map(|(a, b)| {
                                        [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]
                                    })
                                    .collect()
                            }
                            None => target,
                        }
                    });
                st.morph = from.map(|f| (f, at));
                st.prev_prev_values = std::mem::replace(&mut st.prev_values, self.values.clone());
            } else if st.prev_prev_values != st.prev_values {
                st.prev_prev_values.clone_from(&st.prev_values);
            }

            let (line, area, dot) = match st.entered_at {
                Some(start)
                    if !reduced && at.saturating_duration_since(start) < entrance_len(draw) =>
                {
                    entrance_at(at.saturating_duration_since(start), draw)
                }
                _ => {
                    st.entered_at = None;
                    (1.0, 1.0, 1.0)
                }
            };
            let morph = match &st.morph {
                Some((_, start)) if !reduced => {
                    let p = motion::progress(*start, MORPH_DURATION, at);
                    if p >= 1.0 {
                        st.morph = None;
                        1.0
                    } else {
                        ease::SWATCH.solve(p)
                    }
                }
                _ => {
                    st.morph = None;
                    1.0
                }
            };
            let from = st.morph.as_ref().map(|(f, _)| f.clone());
            (
                SparkFrame {
                    line,
                    area,
                    dot,
                    morph,
                },
                from,
            )
        });
        if frame.line < 1.0 || frame.area < 1.0 || frame.dot != 1.0 || morph_from.is_some() {
            motion::request_frame(window);
        }

        let values = self.values;
        let show_dot = self.show_last_dot;
        let stroke_w = self.stroke_width;
        let stroke_hsla: Hsla = self.color.into();
        let fill_hsla: Hsla = gpui::Rgba {
            a: self.color.a * 0.16 * frame.area,
            ..self.color
        }
        .into();
        let fill_area = self.fill_area;
        let pad = (f32::from(stroke_w) + 2.5).max(4.0);

        canvas(
            move |_, _, _| {},
            move |bounds: Bounds<Pixels>, (), window: &mut Window, _cx: &mut App| {
                let w = f32::from(bounds.size.width);
                let h = f32::from(bounds.size.height);
                let mut pts = sparkline_points(&values, w, h, pad);
                if pts.len() < 2 {
                    return;
                }
                if let Some(from) = &morph_from
                    && from.len() == pts.len()
                {
                    let uw = (w - pad * 2.0).max(1.0);
                    let uh = (h - pad * 2.0).max(1.0);
                    for (p, f) in pts.iter_mut().zip(from) {
                        let fx = pad + f[0] * uw;
                        let fy = pad + f[1] * uh;
                        p[0] = fx + (p[0] - fx) * frame.morph;
                        p[1] = fy + (p[1] - fy) * frame.morph;
                    }
                }
                let ox = f32::from(bounds.origin.x);
                let oy = f32::from(bounds.origin.y);
                let map = |p: [f32; 2]| point(px(ox + p[0]), px(oy + p[1]));

                // The area is the whole shape, fading in on its own (not clipped by the draw).
                if fill_area && frame.area > 0.001 {
                    let mut area = PathBuilder::fill();
                    let baseline_y = oy + h - pad * 0.5;
                    area.move_to(point(px(ox + pts[0][0]), px(baseline_y)));
                    for p in &pts {
                        area.line_to(map(*p));
                    }
                    if let Some(last) = pts.last() {
                        area.line_to(point(px(ox + last[0]), px(baseline_y)));
                    }
                    area.close();
                    if let Ok(path) = area.build() {
                        window.paint_path(path, fill_hsla);
                    }
                }

                let mut stroke = PathBuilder::stroke(stroke_w);
                if frame.line >= 1.0 {
                    stroke.move_to(map(pts[0]));
                    for p in &pts[1..] {
                        stroke.line_to(map(*p));
                    }
                } else {
                    let vis_len = polyline_length(&pts) * frame.line;
                    let mut first = true;
                    trim_polyline(&pts, vis_len, |p| {
                        if first {
                            stroke.move_to(map(p));
                            first = false;
                        } else {
                            stroke.line_to(map(p));
                        }
                    });
                }
                if let Ok(path) = stroke.build() {
                    window.paint_path(path, stroke_hsla);
                }

                if show_dot
                    && frame.dot > 0.0
                    && let Some(last) = pts.last()
                {
                    paint_disc(
                        window,
                        ox + last[0],
                        oy + last[1],
                        DOT_RADIUS * frame.dot,
                        stroke_hsla,
                    );
                }
            },
        )
        .w(self.width)
        .h(self.height)
        .flex_none()
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, ParentElement, TestAppContext, div};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{self, BoxKind};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::open_window;

    #[test]
    fn sparkline_points_handles_empty_single_constant_and_ramp() {
        assert!(sparkline_points(&[], 100.0, 32.0, 2.0).is_empty());
        let single = sparkline_points(&[5.0], 100.0, 32.0, 2.0);
        assert_eq!(single.len(), 2);
        assert_eq!(single[0][1], single[1][1]);

        let flat = sparkline_points(&[7.0, 7.0, 7.0], 100.0, 32.0, 2.0);
        assert_eq!(flat[0][1], flat[2][1]);

        let ramp = sparkline_points(&[0.0, 50.0, 100.0], 100.0, 40.0, 4.0);
        assert!(ramp[0][1] > ramp[1][1] && ramp[1][1] > ramp[2][1]);
    }

    #[test]
    fn entrance_follows_the_stat_card_engine() {
        // stat-card/engine.ts:234-236.
        let ms = Duration::from_millis;
        let draw = SPARKLINE_DRAW_DURATION;
        assert_eq!(draw.as_millis(), 900);
        assert_eq!(entrance_at(ms(0), draw), (0.0, 0.0, 0.0));
        let (line, area, dot) = entrance_at(ms(400), draw);
        assert!(line > 0.0 && line < 1.0 && area == 0.0 && dot == 0.0);
        let (_, area, dot) = entrance_at(ms(850), draw);
        assert!(area > 0.5 && dot == 0.0);
        assert_eq!(entrance_at(ms(1150), draw), (1.0, 1.0, 1.0));
        assert_eq!(entrance_len(draw).as_millis(), 1150);
    }

    struct SparkHarness {
        id: Option<&'static str>,
        values: Vec<f32>,
        animate_from: Option<Instant>,
        show_end_dot: bool,
    }

    impl gpui::Render for SparkHarness {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            let mut sp = Sparkline::new(&theme, self.values.clone())
                .show_end_dot(self.show_end_dot)
                .animate_from(self.animate_from);
            if let Some(id) = self.id {
                sp = sp.id(id);
            }
            layout_probe::mark(
                div().size_full().p(px(12.0)).child(sp),
                BoxKind::Region,
                "root",
                false,
            )
        }
    }

    #[gpui::test]
    fn sparkline_settles_idle_and_honors_reduced_motion(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let t0 = motion::now();
        let (_, vcx) = open_window(cx, move |_, _| SparkHarness {
            id: None,
            values: vec![10.0, 14.0, 11.0, 22.0, 28.0],
            animate_from: Some(t0),
            show_end_dot: true,
        });

        // At 900 ms the stroke has drawn, and the end-dot pop (850 + 300 ms) still runs.
        advance(Duration::from_millis(900));
        let mid_probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            mid_probe.requested() > 0,
            "end-dot pop should still request frames at 900 ms"
        );

        // Once the pop finishes (1150 ms total), it settles cleanly to 0 frames.
        advance(Duration::from_millis(260));
        assert_idle(vcx);

        let frame = measure(vcx, 320.0, 120.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "layout issues: {bad:?}");

        let _r2 = reduced_motion_override(true);
        let t1 = motion::now();
        let (_, vcx2) = open_window(cx, move |_, _| SparkHarness {
            id: None,
            values: vec![10.0, 14.0, 11.0, 22.0, 28.0],
            animate_from: Some(t1),
            show_end_dot: true,
        });
        assert_idle(vcx2);
    }

    #[gpui::test]
    fn sparkline_data_change_in_keyed_state_animates_and_settles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, move |_, _| SparkHarness {
            id: Some("sp-keyed"),
            values: vec![8.0, 12.0, 10.0, 18.0, 24.0],
            animate_from: None,
            show_end_dot: true,
        });
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.values = vec![12.0, 19.0, 16.0, 28.0, 36.0];
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "data change should morph the points");
        settle(vcx);
        assert_idle(vcx);

        // Reduced motion on data change: 0 frames requested.
        let _r2 = reduced_motion_override(true);
        view.update(vcx, |h, cx| {
            h.values = vec![20.0, 14.0, 18.0, 11.0, 9.0];
            cx.notify();
        });
        assert_idle(vcx);
    }
}
