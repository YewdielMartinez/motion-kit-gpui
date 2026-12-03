//! `Sparkline`: compact inline area/line chart in `canvas` using `PathBuilder` and
//! [`trim_polyline`](crate::motion::draw_path::trim_polyline) for optional `450 ms` draw-in.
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

use crate::motion::{self, ease, polyline_length, trim_polyline};

/// Default draw-in duration (`450 ms`).
pub const SPARKLINE_DRAW_DURATION: Duration = Duration::from_millis(450);

/// End-dot pop/bounce duration (`300 ms`) with `ease::POP` once the stroke reaches `progress >= 0.99`.
pub const SPARKLINE_DOT_POP_DURATION: Duration = Duration::from_millis(300);

const SPARKLINE_DOT_REST_RADIUS: f32 = 3.5;
const SPARKLINE_DOT_START_RADIUS: f32 = 2.5;
const SPARKLINE_DOT_PEAK_RADIUS: f32 = 5.5;
/// Linear progress fraction at which `ease::SIGNATURE` reaches `0.99`.
const SIGNATURE_T99: f32 = 0.6625;

/// Computes `(dot_radius_px, halo_alpha)` for a `0.0..=1.0` dot-pop progress.
///
/// The radius bounces `2.5 -> 5.5 -> 3.5 px` using `ease::POP`, accompanied by a soft halo
/// that fades cleanly to `0.0` at rest.
pub(crate) fn end_dot_pose(dot_t: f32) -> (f32, f32) {
    let t = dot_t.clamp(0.0, 1.0);
    if t >= 1.0 {
        return (SPARKLINE_DOT_REST_RADIUS, 0.0);
    }
    let radius = if t < 0.5 {
        let u = t * 2.0;
        SPARKLINE_DOT_START_RADIUS
            + (SPARKLINE_DOT_PEAK_RADIUS - SPARKLINE_DOT_START_RADIUS) * ease::POP.solve(u)
    } else {
        let u = (t - 0.5) * 2.0;
        SPARKLINE_DOT_PEAK_RADIUS
            - (SPARKLINE_DOT_PEAK_RADIUS - SPARKLINE_DOT_REST_RADIUS) * ease::POP.solve(u)
    };
    let halo_alpha = 0.28 * (1.0 - t);
    (radius.max(0.5), halo_alpha.max(0.0))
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

fn paint_circle(window: &mut Window, cx_p: f32, cy_p: f32, r: f32, color: Hsla) {
    if r <= 0.0 {
        return;
    }
    let mut dot = PathBuilder::fill();
    let steps = 16;
    for s in 0..steps {
        let a = (s as f32 / steps as f32) * std::f32::consts::TAU;
        let p = point(px(cx_p + r * a.cos()), px(cy_p + r * a.sin()));
        if s == 0 {
            dot.move_to(p);
        } else {
            dot.line_to(p);
        }
    }
    dot.close();
    if let Ok(path) = dot.build() {
        window.paint_path(path, color);
    }
}

struct SparklineState {
    prev_values: Vec<f32>,
    prev_prev_values: Vec<f32>,
    colliding: bool,
    last_animate_from: Option<Instant>,
    effective_animate_from: Option<Instant>,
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

    /// Shows or hides the final point dot (bounces `2.5 -> 5.5 -> 3.5 px` with `ease::POP` when
    /// draw-in completes). Enabled by default.
    pub fn show_end_dot(mut self, show: bool) -> Self {
        self.show_last_dot = show;
        self
    }

    pub fn animate_from(mut self, started: Option<Instant>) -> Self {
        self.animate_from = started;
        self
    }

    pub fn duration(mut self, dur: Duration) -> Self {
        self.duration = dur.max(Duration::from_millis(1));
        self
    }
}

impl RenderOnce for Sparkline {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let at = motion::now();
        let has_explicit_id = self.id.is_some();
        let state_key = match self.id {
            Some(id) => {
                ElementId::NamedChild(Box::new(id), SharedString::new_static("spark-state"))
            }
            None => ElementId::Name(SharedString::new_static("mk-sparkline-state")),
        };

        let init_values = self.values.clone();
        let init_anim = self.animate_from;
        let state = window.use_keyed_state(state_key, cx, |_, _| SparklineState {
            prev_values: init_values.clone(),
            prev_prev_values: init_values,
            colliding: false,
            last_animate_from: init_anim,
            effective_animate_from: if motion::reduced_motion() {
                None
            } else {
                init_anim
            },
        });

        let effective_start = state.update(cx, |st, _| {
            if self.animate_from != st.last_animate_from {
                st.last_animate_from = self.animate_from;
                st.effective_animate_from = if motion::reduced_motion() {
                    None
                } else {
                    self.animate_from
                };
                st.prev_values = self.values.clone();
                st.prev_prev_values = self.values.clone();
            } else if st.prev_values != self.values {
                if !has_explicit_id && self.values == st.prev_prev_values {
                    st.colliding = true;
                }
                st.prev_prev_values = std::mem::replace(&mut st.prev_values, self.values.clone());
                if motion::reduced_motion() {
                    st.effective_animate_from = None;
                } else if !st.colliding {
                    st.effective_animate_from = Some(at);
                }
            } else {
                st.prev_prev_values = st.prev_values.clone();
            }
            st.effective_animate_from
        });

        let reduced = motion::reduced_motion();
        let show_dot = self.show_last_dot;
        let (progress, draw_running, dot_radius, halo_alpha, dot_running) =
            match (effective_start, reduced) {
                (_, true) | (None, false) => {
                    let r = if show_dot {
                        SPARKLINE_DOT_REST_RADIUS
                    } else {
                        0.0
                    };
                    (1.0, false, r, 0.0, false)
                }
                (Some(start), false) => {
                    let linear = motion::progress(start, self.duration, at);
                    let eased = ease::SIGNATURE.solve(linear).clamp(0.0, 1.0);
                    let draw_run = linear < 1.0;
                    if show_dot && eased >= 0.99 {
                        let dot_start = start + self.duration.mul_f32(SIGNATURE_T99);
                        let dot_t = motion::progress(dot_start, SPARKLINE_DOT_POP_DURATION, at);
                        let (r, halo) = end_dot_pose(dot_t);
                        (eased, draw_run, r, halo, dot_t < 1.0)
                    } else {
                        (eased, draw_run, 0.0, 0.0, false)
                    }
                }
            };
        if draw_running || dot_running {
            motion::request_frame(window);
        }

        let values = self.values;
        let stroke_w = self.stroke_width;
        let stroke_hsla: Hsla = self.color.into();
        let fill_hsla: Hsla = gpui::Rgba {
            a: self.color.a * 0.16,
            ..self.color
        }
        .into();
        let halo_hsla: Hsla = gpui::Rgba {
            a: self.color.a * halo_alpha,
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
                let pts = sparkline_points(&values, w, h, pad);
                if pts.len() < 2 {
                    return;
                }
                let total_len = polyline_length(&pts);
                let vis_len = total_len * progress;
                if vis_len <= 0.0 {
                    return;
                }
                let ox = f32::from(bounds.origin.x);
                let oy = f32::from(bounds.origin.y);
                let map = |p: [f32; 2]| point(px(ox + p[0]), px(oy + p[1]));

                let mut visible_pts = Vec::new();
                trim_polyline(&pts, vis_len, |p| visible_pts.push(p));
                if visible_pts.len() < 2 {
                    return;
                }

                if fill_area {
                    let mut area = PathBuilder::fill();
                    let baseline_y = oy + h - pad * 0.5;
                    area.move_to(point(px(ox + visible_pts[0][0]), px(baseline_y)));
                    for p in &visible_pts {
                        area.line_to(map(*p));
                    }
                    if let Some(last) = visible_pts.last() {
                        area.line_to(point(px(ox + last[0]), px(baseline_y)));
                    }
                    area.close();
                    if let Ok(path) = area.build() {
                        window.paint_path(path, fill_hsla);
                    }
                }

                let mut stroke = PathBuilder::stroke(stroke_w);
                stroke.move_to(map(visible_pts[0]));
                for p in &visible_pts[1..] {
                    stroke.line_to(map(*p));
                }
                if let Ok(path) = stroke.build() {
                    window.paint_path(path, stroke_hsla);
                }

                if show_dot
                    && progress >= 0.99
                    && dot_radius > 0.0
                    && let Some(last) = pts.last()
                {
                    let cx_p = ox + last[0];
                    let cy_p = oy + last[1];
                    if halo_alpha > 0.001 {
                        paint_circle(window, cx_p, cy_p, dot_radius + 3.5, halo_hsla);
                    }
                    paint_circle(window, cx_p, cy_p, dot_radius, stroke_hsla);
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
    fn end_dot_pose_bounces_from_2_5_to_5_5_to_3_5_and_fades_halo() {
        let (r0, h0) = end_dot_pose(0.0);
        assert!((r0 - 2.5).abs() < 1e-4, "start radius {r0}");
        assert!(h0 > 0.2, "initial halo {h0}");

        let (r_peak, h_mid) = end_dot_pose(0.5);
        assert!((r_peak - 5.5).abs() < 1e-4, "peak radius {r_peak}");
        assert!(h_mid > 0.0 && h_mid < h0);

        let (r_end, h_end) = end_dot_pose(1.0);
        assert!((r_end - 3.5).abs() < 1e-4, "rest radius {r_end}");
        assert_eq!(h_end, 0.0);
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

        // At 450 ms the stroke finished drawing, and the 300 ms end-dot pop is still running.
        advance(Duration::from_millis(450));
        let mid_probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            mid_probe.requested() > 0,
            "end-dot bounce should still request frames at 450 ms"
        );

        // Once the bounce finishes (~600 ms total), it settles cleanly to 0 frames.
        advance(Duration::from_millis(250));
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
        assert!(
            probe.requested() > 0,
            "data change should trigger draw + end-dot bounce"
        );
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
