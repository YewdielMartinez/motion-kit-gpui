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
    App, Bounds, Hsla, IntoElement, PathBuilder, Pixels, RenderOnce, Styled, Window, canvas, point,
    px,
};
use mk_theme::{Rgba, Theme};

use crate::motion::{self, ease, polyline_length, trim_polyline};

/// Default draw-in duration (`450 ms`).
pub const SPARKLINE_DRAW_DURATION: Duration = Duration::from_millis(450);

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

/// Compact inline trend line / area sparkline.
#[derive(IntoElement)]
pub struct Sparkline {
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
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let at = motion::now();
        let (progress, running) = match (self.animate_from, motion::reduced_motion()) {
            (_, true) | (None, false) => (1.0, false),
            (Some(start), false) => {
                let linear = motion::progress(start, self.duration, at);
                let eased = ease::SIGNATURE.solve(linear).clamp(0.0, 1.0);
                (eased, linear < 1.0)
            }
        };
        if running {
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
        let fill_area = self.fill_area;
        let show_dot = self.show_last_dot;
        let pad = f32::from(stroke_w) + 2.0;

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
                    && progress >= 0.999
                    && let Some(last) = pts.last()
                {
                    let mut dot = PathBuilder::fill();
                    let cx_p = ox + last[0];
                    let cy_p = oy + last[1];
                    let r = f32::from(stroke_w) + 1.25;
                    let steps = 12;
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
                        window.paint_path(path, stroke_hsla);
                    }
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
    use crate::motion::testing::{advance, assert_idle, freeze_clock, reduced_motion_override};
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

    struct SparkHarness {
        animate_from: Option<Instant>,
    }

    impl gpui::Render for SparkHarness {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            div().size_full().p(px(12.0)).child(
                Sparkline::new(&theme, vec![10.0, 14.0, 11.0, 22.0, 28.0])
                    .animate_from(self.animate_from),
            )
        }
    }

    #[gpui::test]
    fn sparkline_settles_idle_and_honors_reduced_motion(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let t0 = motion::now();
        let (_, vcx) = open_window(cx, move |_, _| SparkHarness {
            animate_from: Some(t0),
        });

        advance(Duration::from_millis(500));
        assert_idle(vcx);

        let _r2 = reduced_motion_override(true);
        let t1 = motion::now();
        let (_, vcx2) = open_window(cx, move |_, _| SparkHarness {
            animate_from: Some(t1),
        });
        assert_idle(vcx2);
    }
}
