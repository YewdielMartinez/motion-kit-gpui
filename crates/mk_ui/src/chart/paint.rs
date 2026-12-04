//! The chart painter: grid, bars, areas, lines, the end point, and the selection (guide and
//! markers for lines, band and dimming for bars), all on one canvas. It allocates only the point
//! buffers of the line it is drawing (no per-frame clone of the series).

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Bounds, Hsla, PathBuilder, Pixels, SharedString, Window, linear_color_stop, linear_gradient,
    point, px,
};
use mk_theme::Rgba;

use super::motion::bar_grow_at;
use super::scale::{finite_val, runs_iter};
use super::{ChartDomain, ChartKind, value_to_y, x_of_index};
use crate::paint::paint_disc;

/// Most column width (`BAR_MAX`, `engine.ts:86`).
const MAX_BAR_WIDTH: f32 = 24.0;
/// Gap between grouped columns (`GAP`, `engine.ts:87`).
const BAR_GAP: f32 = 2.0;
/// Radius at the data end of a column (`END_RADIUS`, `engine.ts:88`).
const BAR_RADIUS: f32 = 3.0;
/// Columns take 62 % of their slot (`engine.ts:435`).
const BAR_SLOT_SHARE: f32 = 0.62;
/// Stroke of the first line and of the others (`engine.ts:568`).
const FIRST_LINE_WIDTH: f32 = 2.5;
const LINE_WIDTH: f32 = 2.0;
/// The surface ring around points (`stroke-width: 2.5`, `chart.css:109`).
const POINT_RING: f32 = 2.5;
/// Radius of the end point (`r: 5`) and of a lone point (`r: 4`).
const END_POINT_RADIUS: f32 = 5.0;
const LONE_POINT_RADIUS: f32 = 4.0;
/// The selected slot band of bar charts (`rx: 12`, text at 6 %).
const BAND_RADIUS: f32 = 12.0;
/// Opacity of the bars outside the selection (`chart.css:131`).
const DIM_OPACITY: f32 = 0.35;
pub(super) const PLOT_PAD_X: f32 = 10.0;
pub(super) const PLOT_PAD_TOP: f32 = 10.0;
pub(super) const PLOT_PAD_BOTTOM: f32 = 6.0;

/// One series as drawn: its kind inside the chart, colour and (possibly gliding) values.
#[derive(Clone, Debug)]
pub(super) struct ResolvedSeries {
    pub(super) name: SharedString,
    pub(super) kind: ChartKind,
    pub(super) color: Rgba,
    pub(super) values: Vec<Option<f32>>,
    pub(super) lower_values: Option<Vec<Option<f32>>>,
}

/// The first-appearance animation at this frame.
#[derive(Clone, Copy, Debug)]
pub(super) enum Entrance {
    /// Nothing plays: everything at rest.
    Done,
    /// `elapsed` into the entrance, each part `grow` long.
    Running { elapsed: Duration },
}

/// Everything the canvas needs for one frame (moved into the paint closure).
pub(super) struct ChartCanvasData {
    pub(super) kind: ChartKind,
    pub(super) domain: ChartDomain,
    pub(super) point_count: usize,
    pub(super) slot_centered: bool,
    pub(super) series: Rc<[ResolvedSeries]>,
    /// Share of the plot width the line wipe has uncovered.
    pub(super) wipe: f32,
    pub(super) entrance: Entrance,
    pub(super) bar_grow: Duration,
    pub(super) marker_radius: f32,
    pub(super) active_ix: Option<usize>,
    pub(super) show_grid: bool,
    pub(super) grid_color: Rgba,
    pub(super) zero_color: Rgba,
    pub(super) guide_color: Rgba,
    pub(super) band_color: Rgba,
    pub(super) surface_color: Rgba,
}

impl ChartCanvasData {
    fn bar_factor(&self, i: usize) -> f32 {
        match self.entrance {
            Entrance::Done => 1.0,
            Entrance::Running { elapsed } => {
                bar_grow_at(i, self.point_count, elapsed, self.bar_grow)
            }
        }
    }

    fn bar_alpha(&self, i: usize) -> f32 {
        match self.active_ix {
            Some(a) if a != i => DIM_OPACITY,
            _ => 1.0,
        }
    }
}

fn with_alpha(c: Rgba, a: f32) -> Hsla {
    Rgba { a: c.a * a, ..c }.into()
}

/// A column from `base` to `end`, rounded (radius 3) only at the data end (`barPath`).
fn bar_path(x: f32, w: f32, base: f32, end: f32, rounded: bool) -> Option<gpui::Path<Pixels>> {
    let h = (base - end).abs();
    if h <= 0.25 || w <= 0.25 {
        return None;
    }
    let r = if rounded {
        BAR_RADIUS.min(w * 0.5).min(h)
    } else {
        0.0
    };
    let dir = if end < base { 1.0 } else { -1.0 };
    let mut b = PathBuilder::fill();
    b.move_to(point(px(x), px(base)));
    b.line_to(point(px(x), px(end + dir * r)));
    if r > 0.0 {
        b.curve_to(point(px(x + r), px(end)), point(px(x), px(end)));
    }
    b.line_to(point(px(x + w - r), px(end)));
    if r > 0.0 {
        b.curve_to(
            point(px(x + w), px(end + dir * r)),
            point(px(x + w), px(end)),
        );
    }
    b.line_to(point(px(x + w), px(base)));
    b.close();
    b.build().ok()
}

/// A point with its surface ring: a disc of `r + 1.25` in the surface, then `r - 1.25` in colour.
fn ringed_point(window: &mut Window, x: f32, y: f32, r: f32, color: Hsla, surface: Hsla) {
    if r <= 0.0 {
        return;
    }
    paint_disc(window, x, y, r + POINT_RING * 0.5, surface);
    paint_disc(window, x, y, (r - POINT_RING * 0.5).max(0.5), color);
}

/// Cuts a polyline at `x_max` (the wipe's clip rect), interpolating the last segment.
fn clip_x(points: &mut Vec<[f32; 2]>, x_max: f32) {
    let Some(cut) = points.iter().position(|p| p[0] > x_max) else {
        return;
    };
    if cut == 0 {
        points.clear();
        return;
    }
    let a = points[cut - 1];
    let b = points[cut];
    let t = if (b[0] - a[0]).abs() > f32::EPSILON {
        ((x_max - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0)
    } else {
        0.0
    };
    points.truncate(cut);
    points.push([x_max, a[1] + (b[1] - a[1]) * t]);
}

struct Plot {
    ox: f32,
    oy: f32,
    w: f32,
    top: f32,
    bottom: f32,
}

impl Plot {
    fn x(&self, data: &ChartCanvasData, i: usize) -> f32 {
        x_of_index(i, self.w, data.point_count, data.slot_centered, PLOT_PAD_X)
    }

    fn y(&self, data: &ChartCanvasData, v: f32) -> f32 {
        value_to_y(v, &data.domain, self.top, self.bottom)
    }
}

fn draw_line_and_area(
    window: &mut Window,
    plot: &Plot,
    data: &ChartCanvasData,
    index: usize,
    s: &ResolvedSeries,
) {
    let fill_area = s.kind == ChartKind::Area;
    let stroke: Hsla = s.color.into();
    let surface: Hsla = data.surface_color.into();
    let x_max = data.wipe * plot.w;
    let baseline_y = plot.y(data, 0.0_f32.clamp(data.domain.min, data.domain.max));
    let mut upper: Vec<[f32; 2]> = Vec::new();
    let mut lower: Vec<[f32; 2]> = Vec::new();

    for run in runs_iter(&s.values, s.lower_values.as_deref(), data.point_count) {
        if run.len() == 1 {
            // A lone point has no line: a ringed dot shows it.
            let ix = run.start;
            let x = plot.x(data, ix);
            if x <= x_max
                && let Some(v) = finite_val(s.values[ix])
            {
                let y = plot.y(data, v);
                ringed_point(
                    window,
                    plot.ox + x,
                    plot.oy + y,
                    LONE_POINT_RADIUS,
                    stroke,
                    surface,
                );
            }
            continue;
        }
        upper.clear();
        lower.clear();
        for ix in run.clone() {
            let Some(v) = finite_val(s.values[ix]) else {
                continue;
            };
            let x = plot.x(data, ix);
            upper.push([x, plot.y(data, v)]);
            let low = s
                .lower_values
                .as_ref()
                .and_then(|l| finite_val(l.get(ix).copied().flatten()))
                .map_or(baseline_y, |lv| plot.y(data, lv));
            lower.push([x, low]);
        }
        clip_x(&mut upper, x_max);
        clip_x(&mut lower, x_max);
        if upper.len() < 2 {
            continue;
        }

        if fill_area && lower.len() == upper.len() {
            let mut area = PathBuilder::fill();
            area.move_to(point(px(plot.ox + upper[0][0]), px(plot.oy + upper[0][1])));
            for p in &upper[1..] {
                area.line_to(point(px(plot.ox + p[0]), px(plot.oy + p[1])));
            }
            for p in lower.iter().rev() {
                area.line_to(point(px(plot.ox + p[0]), px(plot.oy + p[1])));
            }
            area.close();
            if let Ok(path) = area.build() {
                let col = s.color;
                window.paint_path(
                    path,
                    linear_gradient(
                        180.0,
                        linear_color_stop(
                            Rgba {
                                a: col.a * 0.25,
                                ..col
                            },
                            0.0,
                        ),
                        linear_color_stop(Rgba { a: 0.0, ..col }, 1.0),
                    ),
                );
            }
        }

        let width = if index == 0 {
            FIRST_LINE_WIDTH
        } else {
            LINE_WIDTH
        };
        let mut line = PathBuilder::stroke(px(width));
        line.move_to(point(px(plot.ox + upper[0][0]), px(plot.oy + upper[0][1])));
        for p in &upper[1..] {
            line.line_to(point(px(plot.ox + p[0]), px(plot.oy + p[1])));
        }
        if let Ok(path) = line.build() {
            window.paint_path(path, stroke);
        }
    }

    // The last value of the first series: a ringed point (`engine.ts:573-578`).
    if index == 0
        && let Some(last) = (0..data.point_count)
            .rev()
            .find(|&i| finite_val(s.values.get(i).copied().flatten()).is_some())
        && let Some(v) = finite_val(s.values[last])
    {
        let x = plot.x(data, last);
        if x <= x_max + 0.5 {
            let y = plot.y(data, v);
            ringed_point(
                window,
                plot.ox + x,
                plot.oy + y,
                END_POINT_RADIUS,
                stroke,
                surface,
            );
        }
    }
}

fn draw_grouped_bars(window: &mut Window, plot: &Plot, data: &ChartCanvasData) {
    let n = data
        .series
        .iter()
        .filter(|s| s.kind == ChartKind::Bar)
        .count();
    if n == 0 || data.point_count == 0 {
        return;
    }
    let slot_w = plot.w / data.point_count as f32;
    let total_gaps = BAR_GAP * (n - 1) as f32;
    let bar_w = ((slot_w * BAR_SLOT_SHARE - total_gaps) / n as f32).clamp(2.0, MAX_BAR_WIDTH);
    let group_w = bar_w * n as f32 + total_gaps;
    let zero_y = plot.y(data, 0.0_f32.clamp(data.domain.min, data.domain.max));

    for i in 0..data.point_count {
        let left = plot.x(data, i) - group_w * 0.5;
        let grow = data.bar_factor(i);
        let alpha = data.bar_alpha(i);
        for (bi, s) in data
            .series
            .iter()
            .filter(|s| s.kind == ChartKind::Bar)
            .enumerate()
        {
            let Some(v) = finite_val(s.values.get(i).copied().flatten()) else {
                continue;
            };
            let end = plot.y(data, v * grow);
            let bx = plot.ox + left + bi as f32 * (bar_w + BAR_GAP);
            if let Some(path) = bar_path(bx, bar_w, plot.oy + zero_y, plot.oy + end, true) {
                window.paint_path(path, with_alpha(s.color, alpha));
            }
        }
    }
}

fn draw_stacked_bars(window: &mut Window, plot: &Plot, data: &ChartCanvasData) {
    if data.series.is_empty() || data.point_count == 0 {
        return;
    }
    let slot_w = plot.w / data.point_count as f32;
    let bar_w = (slot_w * BAR_SLOT_SHARE).clamp(2.0, MAX_BAR_WIDTH);
    let val = |s: &ResolvedSeries, i: usize| finite_val(s.values.get(i).copied().flatten());

    for i in 0..data.point_count {
        let bx = plot.ox + plot.x(data, i) - bar_w * 0.5;
        let grow = data.bar_factor(i);
        let alpha = data.bar_alpha(i);
        let outer_up = data
            .series
            .iter()
            .rposition(|s| val(s, i).is_some_and(|v| v > 0.0));
        let outer_down = data
            .series
            .iter()
            .rposition(|s| val(s, i).is_some_and(|v| v < 0.0));
        let (mut up, mut down) = (0.0_f32, 0.0_f32);
        for (si, s) in data.series.iter().enumerate() {
            let Some(v) = val(s, i) else {
                continue;
            };
            let (start, end, outer) = if v >= 0.0 {
                let start = up;
                up += v;
                (start, up, outer_up == Some(si))
            } else {
                let start = down;
                down += v;
                (start, down, outer_down == Some(si))
            };
            let y0 = plot.oy + plot.y(data, start * grow);
            let y1 = plot.oy + plot.y(data, end * grow);
            if let Some(path) = bar_path(bx, bar_w, y0, y1, outer) {
                window.paint_path(path, with_alpha(s.color, alpha));
            }
        }
    }
}

fn hline(window: &mut Window, x0: f32, x1: f32, y: f32, color: Rgba) {
    let mut line = PathBuilder::stroke(px(1.0));
    line.move_to(point(px(x0), px(y)));
    line.line_to(point(px(x1), px(y)));
    if let Ok(path) = line.build() {
        window.paint_path(path, Hsla::from(color));
    }
}

pub(super) fn paint_chart_canvas(
    bounds: Bounds<Pixels>,
    data: &ChartCanvasData,
    window: &mut Window,
) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w <= 4.0 || h <= 4.0 || data.point_count == 0 {
        return;
    }
    let plot = Plot {
        ox: f32::from(bounds.origin.x),
        oy: f32::from(bounds.origin.y),
        w,
        top: PLOT_PAD_TOP,
        bottom: (h - PLOT_PAD_BOTTOM).max(PLOT_PAD_TOP + 4.0),
    };
    let bars = matches!(data.kind, ChartKind::Bar | ChartKind::StackedBar);

    // 1. Grid and zero line.
    if data.show_grid {
        for &tick in &data.domain.ticks {
            let y = plot.oy + plot.y(data, tick);
            let col = if tick.abs() <= f32::EPSILON {
                data.zero_color
            } else {
                data.grid_color
            };
            hline(window, plot.ox, plot.ox + w, y, col);
        }
    } else {
        let y = plot.oy + plot.y(data, 0.0_f32.clamp(data.domain.min, data.domain.max));
        hline(window, plot.ox, plot.ox + w, y, data.zero_color);
    }

    // 2. The selected slot band behind bar charts (`engine.ts:626-628`).
    if bars && let Some(ix) = data.active_ix.filter(|&i| i < data.point_count) {
        let slot = w / data.point_count as f32;
        let x = plot.ox + plot.x(data, ix) - slot * 0.5 + 2.0;
        window.paint_quad(gpui::quad(
            Bounds::new(
                point(px(x), px(plot.oy + plot.top)),
                gpui::size(px((slot - 4.0).max(0.0)), px(plot.bottom - plot.top)),
            ),
            px(BAND_RADIUS),
            data.band_color,
            px(0.0),
            gpui::transparent_black(),
            gpui::BorderStyle::default(),
        ));
    }

    // 3. Series: areas, then bars, then lines.
    for (k, s) in data.series.iter().enumerate() {
        if s.kind == ChartKind::Area {
            draw_line_and_area(window, &plot, data, k, s);
        }
    }
    match data.kind {
        ChartKind::StackedBar => draw_stacked_bars(window, &plot, data),
        ChartKind::Bar | ChartKind::Composed => draw_grouped_bars(window, &plot, data),
        ChartKind::Line | ChartKind::Area => {}
    }
    for (k, s) in data.series.iter().enumerate() {
        if s.kind == ChartKind::Line {
            draw_line_and_area(window, &plot, data, k, s);
        }
    }

    // 4. Lines: the dotted guide and a marker per series at the selection.
    if !bars && let Some(ix) = data.active_ix.filter(|&i| i < data.point_count) {
        let gx = plot.ox + plot.x(data, ix);
        let mut guide = PathBuilder::stroke(px(1.0)).dash_array(&[px(2.0), px(4.0)]);
        guide.move_to(point(px(gx), px(plot.oy + plot.top)));
        guide.line_to(point(px(gx), px(plot.oy + plot.bottom)));
        if let Ok(path) = guide.build() {
            window.paint_path(path, Hsla::from(data.guide_color));
        }
        let surface: Hsla = data.surface_color.into();
        for s in data.series.iter() {
            if let Some(v) = finite_val(s.values.get(ix).copied().flatten()) {
                let py = plot.oy + plot.y(data, v);
                ringed_point(window, gx, py, data.marker_radius, s.color.into(), surface);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wipe_clips_lines_at_x() {
        let mut pts = vec![[0.0, 0.0], [10.0, 10.0], [20.0, 0.0]];
        clip_x(&mut pts, 15.0);
        assert_eq!(pts, vec![[0.0, 0.0], [10.0, 10.0], [15.0, 5.0]]);
        let mut none = vec![[5.0, 0.0], [10.0, 0.0]];
        clip_x(&mut none, 1.0);
        assert!(none.is_empty());
    }

    #[test]
    fn web_geometry_constants() {
        // engine.ts:86-88, :568, chart.css:109.
        assert_eq!(MAX_BAR_WIDTH, 24.0);
        assert_eq!(BAR_GAP, 2.0);
        assert_eq!(BAR_RADIUS, 3.0);
        assert_eq!((FIRST_LINE_WIDTH, LINE_WIDTH), (2.5, 2.0));
        assert_eq!(POINT_RING, 2.5);
    }
}
