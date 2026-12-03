//! `Chart`: SVG-style canvas chart supporting `Line`, `Area` (including `lower_values` range bands),
//! `Bar`, `StackedBar`, and `Composed` multi-series with `None` gaps, zero-based nice domains,
//! `450–700 ms` entrance animations (`Tween` + `trim_polyline` / bar growth), hover/click/keyboard
//! selection, and optional integrated [`ChartTooltip`](crate::chart_tooltip::ChartTooltip).
//!
//! ```ignore
//! Chart::new("sales-chart", &theme)
//!     .kind(ChartKind::Line)
//!     .labels(["Ene", "Feb", "Mar", "Abr"])
//!     .series(vec![ChartSeries::from_values("Ingresos", [120.0, 150.0, 140.0, 185.0])])
//!     .selected(selected)
//!     .on_select(|ix, _, cx| { /* update selected */ })
//! ```

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Div, ElementId, FontWeight, Hsla, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement, PathBuilder, Pixels, RenderOnce, SharedString,
    StyleRefinement, Styled, Window, canvas, div, linear_color_stop, linear_gradient, point,
    prelude::*, px,
};
use mk_theme::{
    Mode, Radius, Rgba, Theme,
    motion::{CubicBezier, Ease},
    rgb,
};

use crate::chart_tooltip::{ChartTooltip, ChartTooltipEntry, default_format_value};
use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::motion::{self, Tween, ease};

/// Default entrance animation duration (`600 ms`, within the `450–700 ms` range).
pub const CHART_ENTER_DURATION: Duration = Duration::from_millis(600);

const MAX_BAR_WIDTH: f32 = 24.0;
const BAR_GAP: f32 = 2.0;
const BAR_RADIUS: f32 = 4.0;
const LINE_WIDTH: f32 = 2.0;
const PLOT_PAD_X: f32 = 10.0;
const PLOT_PAD_TOP: f32 = 10.0;
const PLOT_PAD_BOTTOM: f32 = 6.0;

const LIGHT_SLOTS: [u32; 8] = [
    0x2a78d6, 0xeb6834, 0x1baf7a, 0xeda100, 0xe87ba4, 0x008300, 0x6250d6, 0xe34948,
];

const DARK_SLOTS: [u32; 8] = [
    0x3987e5, 0xd95926, 0x199e70, 0xc98500, 0xd55181, 0x008300, 0x9085e9, 0xe66767,
];

type FormatFn = Rc<dyn Fn(f32) -> SharedString + 'static>;
type SelectFn = Rc<dyn Fn(Option<usize>, &mut Window, &mut App) + 'static>;

/// Chart visualization mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChartKind {
    #[default]
    Line,
    Area,
    Bar,
    StackedBar,
    Composed,
}

/// One data series inside a [`Chart`].
#[derive(Clone, Debug, PartialEq)]
pub struct ChartSeries {
    pub name: SharedString,
    pub kind: Option<ChartKind>,
    pub values: Vec<Option<f32>>,
    pub lower_values: Option<Vec<Option<f32>>>,
    pub color: Option<Rgba>,
}

impl ChartSeries {
    pub fn new(name: impl Into<SharedString>, values: Vec<Option<f32>>) -> Self {
        Self {
            name: name.into(),
            kind: None,
            values,
            lower_values: None,
            color: None,
        }
    }

    /// Convenience constructor from finite `f32` values.
    pub fn from_values(
        name: impl Into<SharedString>,
        values: impl IntoIterator<Item = f32>,
    ) -> Self {
        Self::new(name, values.into_iter().map(Some).collect())
    }

    /// Per-series rendering kind used when [`ChartKind::Composed`] is active.
    pub fn kind(mut self, kind: ChartKind) -> Self {
        self.kind = Some(kind);
        self
    }

    /// Lower boundary values for an area range band (`lower_values..=values`).
    pub fn lower_values(mut self, lower: Vec<Option<f32>>) -> Self {
        self.lower_values = Some(lower);
        self
    }

    pub fn color(mut self, color: Rgba) -> Self {
        self.color = Some(color);
        self
    }
}

/// Computed Y-axis domain with nice tick steps anchored at zero.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartDomain {
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub ticks: Vec<f32>,
}

/// Resolves the default color for series `index` out of `total_series`.
///
/// A single series defaults to monochrome `theme.colors.text`; multiple series use the web kit's
/// color-blind-checked 8-slot palette, falling back to `theme.colors.muted` from the 9th series.
pub fn chart_series_color(theme: &Theme, index: usize, total_series: usize) -> Rgba {
    if total_series <= 1 {
        return theme.colors.text;
    }
    let slots = match theme.mode {
        Mode::Light => &LIGHT_SLOTS,
        Mode::Dark | Mode::Oled => &DARK_SLOTS,
    };
    if let Some(&hex) = slots.get(index) {
        rgb(hex)
    } else {
        theme.colors.muted
    }
}

fn nice_step(raw: f32) -> f32 {
    let safe = if raw.is_finite() && raw > 0.0 {
        raw
    } else {
        1.0
    };
    let power = 10.0_f32.powf(safe.log10().floor());
    let fraction = safe / power;
    let mult = if fraction <= 1.0 {
        1.0
    } else if fraction <= 2.0 {
        2.0
    } else if fraction <= 2.5 {
        2.5
    } else if fraction <= 5.0 {
        5.0
    } else {
        10.0
    };
    mult * power
}

fn finite_val(v: Option<f32>) -> Option<f32> {
    v.filter(|x| x.is_finite())
}

/// Computes a zero-based Y domain and nice ticks for `series` under `kind`.
///
/// ```
/// use mk_ui::chart::{ChartKind, ChartSeries, compute_chart_domain};
///
/// let s = vec![ChartSeries::from_values("A", [12.0, 28.0, 19.0])];
/// let dom = compute_chart_domain(ChartKind::Bar, &s, 3);
/// assert_eq!(dom.min, 0.0);
/// assert!(dom.max >= 28.0);
/// ```
pub fn compute_chart_domain(
    kind: ChartKind,
    series: &[ChartSeries],
    point_count: usize,
) -> ChartDomain {
    let mut lo = 0.0_f32;
    let mut hi = 0.0_f32;

    for i in 0..point_count {
        if kind == ChartKind::StackedBar {
            let mut up = 0.0_f32;
            let mut down = 0.0_f32;
            for s in series {
                if let Some(v) = finite_val(s.values.get(i).copied().flatten()) {
                    if v >= 0.0 {
                        up += v;
                    } else {
                        down += v;
                    }
                }
            }
            hi = hi.max(up);
            lo = lo.min(down);
        } else {
            for s in series {
                if let Some(v) = finite_val(s.values.get(i).copied().flatten()) {
                    hi = hi.max(v);
                    lo = lo.min(v);
                }
                if let Some(lows) = &s.lower_values
                    && let Some(lv) = finite_val(lows.get(i).copied().flatten())
                {
                    hi = hi.max(lv);
                    lo = lo.min(lv);
                }
            }
        }
    }

    if (hi - lo).abs() <= f32::EPSILON {
        hi = lo + 1.0;
    }

    let step = nice_step((hi - lo) / 4.0);
    let min = ((lo / step) + 1e-6).floor() * step;
    let max = ((hi / step) - 1e-6).ceil() * step;
    let min = if min == 0.0 { 0.0 } else { min };
    let max = if max <= min { min + step } else { max };

    let steps = ((max - min) / step).round().clamp(1.0, 12.0) as usize;
    let mut ticks = Vec::with_capacity(steps + 1);
    for k in 0..=steps {
        let t = min + (k as f32) * step;
        ticks.push(if t.abs() < step * 1e-4 { 0.0 } else { t });
    }

    ChartDomain {
        min,
        max,
        step,
        ticks,
    }
}

/// Maps a numeric `value` inside `domain` to a vertical pixel coordinate in `[top, bottom]`.
pub fn value_to_y(value: f32, domain: &ChartDomain, top: f32, bottom: f32) -> f32 {
    let span = (domain.max - domain.min).max(f32::EPSILON);
    let norm = (value - domain.min) / span;
    bottom - norm * (bottom - top)
}

/// Horizontal pixel coordinate of point `ix` inside `[0..plot_width]`.
pub fn x_of_index(
    ix: usize,
    plot_width: f32,
    point_count: usize,
    slot_centered: bool,
    pad_x: f32,
) -> f32 {
    if point_count <= 1 || plot_width <= 0.0 {
        return plot_width * 0.5;
    }
    if slot_centered {
        let slot_w = plot_width / point_count as f32;
        (ix as f32 + 0.5) * slot_w
    } else {
        let usable = (plot_width - pad_x * 2.0).max(1.0);
        pad_x + (ix as f32 / (point_count - 1) as f32) * usable
    }
}

/// Maps a pointer `rel_x` inside `[0..plot_width]` to the nearest data point index.
pub fn nearest_point_index(
    rel_x: f32,
    plot_width: f32,
    point_count: usize,
    slot_centered: bool,
    pad_x: f32,
) -> Option<usize> {
    if point_count == 0 || plot_width <= 0.0 {
        return None;
    }
    if point_count == 1 {
        return Some(0);
    }
    if slot_centered {
        let slot_w = plot_width / point_count as f32;
        let ix = (rel_x / slot_w).floor() as isize;
        Some(ix.clamp(0, point_count as isize - 1) as usize)
    } else {
        let usable = (plot_width - pad_x * 2.0).max(1.0);
        let step = usable / (point_count - 1) as f32;
        let ix = ((rel_x - pad_x) / step).round() as isize;
        Some(ix.clamp(0, point_count as isize - 1) as usize)
    }
}

/// Splits a series into contiguous index runs, breaking at `None` or non-finite values.
pub fn contiguous_runs(
    values: &[Option<f32>],
    lower: Option<&[Option<f32>]>,
    count: usize,
) -> Vec<Vec<usize>> {
    let mut runs = Vec::new();
    let mut current = Vec::new();
    for i in 0..count {
        let v_ok = finite_val(values.get(i).copied().flatten()).is_some();
        let l_ok = match lower {
            Some(low) => finite_val(low.get(i).copied().flatten()).is_some(),
            None => true,
        };
        if v_ok && l_ok {
            current.push(i);
        } else if !current.is_empty() {
            runs.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        runs.push(current);
    }
    runs
}

const LINEAR_CURVE: CubicBezier = CubicBezier::new(1.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0);
const BAR_STAGGER_SPAN: f32 = 0.28;
const MARKER_POP_DUR: Duration = Duration::from_millis(280);

#[derive(Clone, PartialEq)]
struct SeriesSnapshot {
    values: Vec<Option<f32>>,
    lower_values: Option<Vec<Option<f32>>>,
}

#[derive(Clone)]
struct ChartMotionState {
    initialized: bool,
    last_animate_from: Option<Instant>,
    tween: Tween<f32>,
    last_kind: ChartKind,
    last_target: Vec<SeriesSnapshot>,
    from_values: Vec<SeriesSnapshot>,
    from_domain: ChartDomain,
    target_domain: ChartDomain,
    data_tween: Tween<f32>,
    active_initialized: bool,
    last_active_ix: Option<usize>,
    marker_pop: Tween<f32>,
}

fn bar_progress_at(point_ix: usize, point_count: usize, raw_progress: f32) -> f32 {
    if raw_progress >= 1.0 || motion::reduced_motion() || point_count <= 1 {
        return ease::SWATCH.solve(raw_progress.clamp(0.0, 1.0));
    }
    let local_dur = (1.0 - BAR_STAGGER_SPAN).max(0.05);
    let start_frac = BAR_STAGGER_SPAN * (point_ix as f32 / (point_count - 1) as f32);
    let local_t = ((raw_progress - start_frac) / local_dur).clamp(0.0, 1.0);
    ease::SWATCH.solve(local_t)
}

fn blend_opt_values(from: &[Option<f32>], to: &[Option<f32>], t: f32) -> Vec<Option<f32>> {
    to.iter()
        .enumerate()
        .map(
            |(i, target_opt)| match (from.get(i).copied().flatten(), *target_opt) {
                (Some(a), Some(b)) => Some(a + (b - a) * t),
                (_, b) => b,
            },
        )
        .collect()
}

fn blend_domain(from: &ChartDomain, to: &ChartDomain, t: f32) -> ChartDomain {
    if t >= 0.999 || (from.min == to.min && from.max == to.max) {
        return to.clone();
    }
    ChartDomain {
        min: from.min + (to.min - from.min) * t,
        max: from.max + (to.max - from.max) * t,
        step: to.step,
        ticks: to.ticks.clone(),
    }
}

struct ChartCanvasData {
    kind: ChartKind,
    domain: ChartDomain,
    point_count: usize,
    slot_centered: bool,
    series: Vec<ResolvedSeries>,
    progress: f32,
    raw_progress: f32,
    marker_scale: f32,
    active_ix: Option<usize>,
    show_grid: bool,
    grid_color: Rgba,
    zero_color: Rgba,
    guide_color: Rgba,
    surface_color: Rgba,
}

#[derive(Clone)]
struct ResolvedSeries {
    kind: ChartKind,
    color: Rgba,
    values: Vec<Option<f32>>,
    lower_values: Option<Vec<Option<f32>>>,
}

fn effective_series_kind(chart_kind: ChartKind, s: &ChartSeries) -> ChartKind {
    match chart_kind {
        ChartKind::Composed => match s.kind.unwrap_or(ChartKind::Line) {
            ChartKind::Area => ChartKind::Area,
            ChartKind::Bar | ChartKind::StackedBar => ChartKind::Bar,
            ChartKind::Line | ChartKind::Composed => ChartKind::Line,
        },
        other => other,
    }
}

fn build_bar_path(
    x: f32,
    w: f32,
    y1: f32,
    y2: f32,
    round_top: bool,
    round_bottom: bool,
    radius: f32,
) -> Option<gpui::Path<Pixels>> {
    let top = y1.min(y2);
    let bottom = y1.max(y2);
    let h = bottom - top;
    if h <= 0.25 || w <= 0.25 {
        return None;
    }
    let rt = if round_top {
        radius.min(w * 0.5).min(h)
    } else {
        0.0
    };
    let rb = if round_bottom {
        radius.min(w * 0.5).min((h - rt).max(0.0))
    } else {
        0.0
    };

    let mut b = PathBuilder::fill();
    b.move_to(point(px(x), px(top + rt)));
    if rt > 0.0 {
        b.curve_to(point(px(x + rt), px(top)), point(px(x), px(top)));
    } else {
        b.line_to(point(px(x), px(top)));
    }
    b.line_to(point(px(x + w - rt), px(top)));
    if rt > 0.0 {
        b.curve_to(point(px(x + w), px(top + rt)), point(px(x + w), px(top)));
    }
    b.line_to(point(px(x + w), px(bottom - rb)));
    if rb > 0.0 {
        b.curve_to(
            point(px(x + w - rb), px(bottom)),
            point(px(x + w), px(bottom)),
        );
    }
    b.line_to(point(px(x + rb), px(bottom)));
    if rb > 0.0 {
        b.curve_to(point(px(x), px(bottom - rb)), point(px(x), px(bottom)));
    }
    b.close();
    b.build().ok()
}

fn draw_circle(window: &mut Window, cx_p: f32, cy_p: f32, r: f32, fill: Hsla) {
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
        window.paint_path(path, fill);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_line_and_area(
    window: &mut Window,
    ox: f32,
    oy: f32,
    plot_w: f32,
    top: f32,
    bottom: f32,
    data: &ChartCanvasData,
    s: &ResolvedSeries,
    fill_area: bool,
) {
    let col = s.color;
    let stroke_hsla: Hsla = col.into();
    let zero_val = 0.0_f32.clamp(data.domain.min, data.domain.max);
    let baseline_y = value_to_y(zero_val, &data.domain, top, bottom);
    let runs = contiguous_runs(&s.values, s.lower_values.as_deref(), data.point_count);

    for run in runs {
        if run.len() == 1 {
            let ix = run[0];
            let x_local = x_of_index(ix, plot_w, data.point_count, data.slot_centered, PLOT_PAD_X);
            let frac = (x_local / plot_w.max(1.0)).clamp(0.0, 1.0);
            if data.progress >= frac
                && let Some(val) = finite_val(s.values[ix])
            {
                let py = value_to_y(val, &data.domain, top, bottom);
                draw_circle(
                    window,
                    ox + x_local,
                    oy + py,
                    5.0,
                    data.surface_color.into(),
                );
                draw_circle(window, ox + x_local, oy + py, 3.25, stroke_hsla);
            }
            continue;
        }

        let upper_pts: Vec<[f32; 2]> = run
            .iter()
            .filter_map(|&ix| {
                let val = finite_val(s.values[ix])?;
                let x = x_of_index(ix, plot_w, data.point_count, data.slot_centered, PLOT_PAD_X);
                let y = value_to_y(val, &data.domain, top, bottom);
                Some([x, y])
            })
            .collect();
        if upper_pts.len() < 2 {
            continue;
        }

        let total_len = motion::polyline_length(&upper_pts);
        let vis_len = total_len * data.progress;
        if vis_len <= 0.0 {
            continue;
        }

        let mut visible_upper = Vec::with_capacity(upper_pts.len());
        motion::trim_polyline(&upper_pts, vis_len, |p| visible_upper.push(p));
        if visible_upper.len() < 2 {
            continue;
        }

        if fill_area {
            let mut area = PathBuilder::fill();
            if let Some(lows) = &s.lower_values {
                let lower_pts: Vec<[f32; 2]> = run
                    .iter()
                    .filter_map(|&ix| {
                        let val = finite_val(lows.get(ix).copied().flatten())?;
                        let x = x_of_index(
                            ix,
                            plot_w,
                            data.point_count,
                            data.slot_centered,
                            PLOT_PAD_X,
                        );
                        let y = value_to_y(val, &data.domain, top, bottom);
                        Some([x, y])
                    })
                    .collect();

                if lower_pts.len() == upper_pts.len() {
                    let end_x = visible_upper
                        .last()
                        .map(|p| p[0])
                        .unwrap_or(upper_pts[0][0]);
                    let mut visible_lower = Vec::new();
                    for (idx, lp) in lower_pts.iter().enumerate() {
                        if lp[0] <= end_x + 0.01 {
                            visible_lower.push(*lp);
                        } else if idx > 0 {
                            let prev = lower_pts[idx - 1];
                            let dx = (lp[0] - prev[0]).abs();
                            let t = if dx > f32::EPSILON {
                                ((end_x - prev[0]) / dx).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            visible_lower.push([end_x, prev[1] + (lp[1] - prev[1]) * t]);
                            break;
                        }
                    }

                    if visible_lower.len() >= 2 {
                        area.move_to(point(
                            px(ox + visible_upper[0][0]),
                            px(oy + visible_upper[0][1]),
                        ));
                        for p in &visible_upper[1..] {
                            area.line_to(point(px(ox + p[0]), px(oy + p[1])));
                        }
                        for p in visible_lower.iter().rev() {
                            area.line_to(point(px(ox + p[0]), px(oy + p[1])));
                        }
                        area.close();
                    }
                }
            } else {
                area.move_to(point(px(ox + visible_upper[0][0]), px(oy + baseline_y)));
                for p in &visible_upper {
                    area.line_to(point(px(ox + p[0]), px(oy + p[1])));
                }
                if let Some(last) = visible_upper.last() {
                    area.line_to(point(px(ox + last[0]), px(oy + baseline_y)));
                }
                area.close();
            }

            if let Ok(path) = area.build() {
                let top_rgba = Rgba {
                    a: col.a * 0.25,
                    ..col
                };
                let bot_rgba = Rgba { a: 0.0, ..col };
                window.paint_path(
                    path,
                    linear_gradient(
                        180.0,
                        linear_color_stop(top_rgba, 0.0),
                        linear_color_stop(bot_rgba, 1.0),
                    ),
                );
            }
        }

        let mut stroke = PathBuilder::stroke(px(LINE_WIDTH));
        stroke.move_to(point(
            px(ox + visible_upper[0][0]),
            px(oy + visible_upper[0][1]),
        ));
        for p in &visible_upper[1..] {
            stroke.line_to(point(px(ox + p[0]), px(oy + p[1])));
        }
        if let Ok(path) = stroke.build() {
            window.paint_path(path, stroke_hsla);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_grouped_bars(
    window: &mut Window,
    ox: f32,
    oy: f32,
    plot_w: f32,
    top: f32,
    bottom: f32,
    data: &ChartCanvasData,
    bar_series: &[&ResolvedSeries],
) {
    if bar_series.is_empty() || data.point_count == 0 {
        return;
    }
    let slot_w = plot_w / data.point_count as f32;
    let n = bar_series.len();
    let usable_slot = (slot_w - 6.0).max(4.0);
    let total_gaps = BAR_GAP * (n.saturating_sub(1)) as f32;
    let bar_w = ((usable_slot - total_gaps) / n as f32).clamp(2.0, MAX_BAR_WIDTH);
    let group_w = bar_w * n as f32 + total_gaps;
    let zero_val = 0.0_f32.clamp(data.domain.min, data.domain.max);
    let zero_y = value_to_y(zero_val, &data.domain, top, bottom);

    for i in 0..data.point_count {
        let slot_left = i as f32 * slot_w + (slot_w - group_w) * 0.5;
        let bar_prog = bar_progress_at(i, data.point_count, data.raw_progress);
        for (bi, s) in bar_series.iter().enumerate() {
            let Some(val) = finite_val(s.values.get(i).copied().flatten()) else {
                continue;
            };
            let target_y = value_to_y(val, &data.domain, top, bottom);
            let anim_y = zero_y + (target_y - zero_y) * bar_prog;
            let bx = ox + slot_left + bi as f32 * (bar_w + BAR_GAP);
            let is_pos = val >= 0.0;
            if let Some(path) = build_bar_path(
                bx,
                bar_w,
                oy + zero_y,
                oy + anim_y,
                is_pos,
                !is_pos,
                BAR_RADIUS,
            ) {
                window.paint_path(path, Hsla::from(s.color));
            }
        }
    }
}

fn draw_stacked_bars(
    window: &mut Window,
    ox: f32,
    oy: f32,
    plot_w: f32,
    top: f32,
    bottom: f32,
    data: &ChartCanvasData,
) {
    if data.series.is_empty() || data.point_count == 0 {
        return;
    }
    let slot_w = plot_w / data.point_count as f32;
    let bar_w = (slot_w * 0.64).clamp(3.0, MAX_BAR_WIDTH);

    for i in 0..data.point_count {
        let bx = ox + i as f32 * slot_w + (slot_w - bar_w) * 0.5;
        let bar_prog = bar_progress_at(i, data.point_count, data.raw_progress);
        let last_pos = data
            .series
            .iter()
            .enumerate()
            .rev()
            .find(|(_, s)| finite_val(s.values.get(i).copied().flatten()).is_some_and(|v| v > 0.0))
            .map(|(idx, _)| idx);
        let last_neg = data
            .series
            .iter()
            .enumerate()
            .rev()
            .find(|(_, s)| finite_val(s.values.get(i).copied().flatten()).is_some_and(|v| v < 0.0))
            .map(|(idx, _)| idx);

        let mut pos_acc = 0.0_f32;
        let mut neg_acc = 0.0_f32;

        for (si, s) in data.series.iter().enumerate() {
            let Some(val) = finite_val(s.values.get(i).copied().flatten()) else {
                continue;
            };
            if val >= 0.0 {
                let start_y = value_to_y(pos_acc * bar_prog, &data.domain, top, bottom);
                pos_acc += val;
                let end_y = value_to_y(pos_acc * bar_prog, &data.domain, top, bottom);
                let round_top = last_pos == Some(si);
                let gap = if pos_acc > val { 1.0 } else { 0.0 };
                let seg_base = (oy + start_y - gap).max(oy + end_y);
                if let Some(path) = build_bar_path(
                    bx,
                    bar_w,
                    seg_base,
                    oy + end_y,
                    round_top,
                    false,
                    BAR_RADIUS,
                ) {
                    window.paint_path(path, Hsla::from(s.color));
                }
            } else {
                let start_y = value_to_y(neg_acc * bar_prog, &data.domain, top, bottom);
                neg_acc += val;
                let end_y = value_to_y(neg_acc * bar_prog, &data.domain, top, bottom);
                let round_bottom = last_neg == Some(si);
                if let Some(path) = build_bar_path(
                    bx,
                    bar_w,
                    oy + start_y,
                    oy + end_y,
                    false,
                    round_bottom,
                    BAR_RADIUS,
                ) {
                    window.paint_path(path, Hsla::from(s.color));
                }
            }
        }
    }
}

fn paint_chart_canvas(bounds: Bounds<Pixels>, data: &ChartCanvasData, window: &mut Window) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w <= 4.0 || h <= 4.0 || data.point_count == 0 {
        return;
    }
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let top = PLOT_PAD_TOP;
    let bottom = (h - PLOT_PAD_BOTTOM).max(top + 4.0);

    // 1. Horizontal grid & zero baseline
    if data.show_grid {
        for &tick in &data.domain.ticks {
            let y = oy + value_to_y(tick, &data.domain, top, bottom);
            let mut line = PathBuilder::stroke(px(1.0));
            line.move_to(point(px(ox), px(y)));
            line.line_to(point(px(ox + w), px(y)));
            if let Ok(path) = line.build() {
                let col = if tick.abs() <= f32::EPSILON {
                    data.zero_color
                } else {
                    data.grid_color
                };
                window.paint_path(path, Hsla::from(col));
            }
        }
    } else {
        let zero_val = 0.0_f32.clamp(data.domain.min, data.domain.max);
        let y = oy + value_to_y(zero_val, &data.domain, top, bottom);
        let mut line = PathBuilder::stroke(px(1.0));
        line.move_to(point(px(ox), px(y)));
        line.line_to(point(px(ox + w), px(y)));
        if let Ok(path) = line.build() {
            window.paint_path(path, Hsla::from(data.zero_color));
        }
    }

    // 2. Series rendering (areas -> bars -> lines)
    match data.kind {
        ChartKind::StackedBar => {
            draw_stacked_bars(window, ox, oy, w, top, bottom, data);
        }
        ChartKind::Bar => {
            let refs: Vec<&ResolvedSeries> = data.series.iter().collect();
            draw_grouped_bars(window, ox, oy, w, top, bottom, data, &refs);
        }
        ChartKind::Line => {
            for s in &data.series {
                draw_line_and_area(window, ox, oy, w, top, bottom, data, s, false);
            }
        }
        ChartKind::Area => {
            for s in &data.series {
                draw_line_and_area(window, ox, oy, w, top, bottom, data, s, true);
            }
        }
        ChartKind::Composed => {
            for s in &data.series {
                if s.kind == ChartKind::Area {
                    draw_line_and_area(window, ox, oy, w, top, bottom, data, s, true);
                }
            }
            let bar_refs: Vec<&ResolvedSeries> = data
                .series
                .iter()
                .filter(|s| s.kind == ChartKind::Bar)
                .collect();
            if !bar_refs.is_empty() {
                draw_grouped_bars(window, ox, oy, w, top, bottom, data, &bar_refs);
            }
            for s in &data.series {
                if s.kind == ChartKind::Line {
                    draw_line_and_area(window, ox, oy, w, top, bottom, data, s, false);
                }
            }
        }
    }

    // 3. Active point vertical guide + markers
    if let Some(ix) = data.active_ix.filter(|&i| i < data.point_count) {
        let gx = ox + x_of_index(ix, w, data.point_count, data.slot_centered, PLOT_PAD_X);
        let mut guide = PathBuilder::stroke(px(1.5)).dash_array(&[px(2.0), px(4.0)]);
        guide.move_to(point(px(gx), px(oy + top)));
        guide.line_to(point(px(gx), px(oy + bottom)));
        if let Ok(path) = guide.build() {
            window.paint_path(path, Hsla::from(data.guide_color));
        }

        if data.kind == ChartKind::StackedBar {
            let mut pos_acc = 0.0_f32;
            let mut has_any = false;
            for s in &data.series {
                if let Some(v) = finite_val(s.values.get(ix).copied().flatten()) {
                    has_any = true;
                    if v >= 0.0 {
                        pos_acc += v;
                    }
                }
            }
            if has_any {
                let bar_prog = bar_progress_at(ix, data.point_count, data.raw_progress);
                let py = oy + value_to_y(pos_acc * bar_prog, &data.domain, top, bottom);
                let col = data
                    .series
                    .last()
                    .map(|s| s.color)
                    .unwrap_or(data.guide_color);
                draw_circle(
                    window,
                    gx,
                    py,
                    6.0 * data.marker_scale,
                    data.surface_color.into(),
                );
                draw_circle(window, gx, py, 4.0 * data.marker_scale, col.into());
            }
        } else {
            for s in &data.series {
                if let Some(val) = finite_val(s.values.get(ix).copied().flatten()) {
                    let py = oy + value_to_y(val, &data.domain, top, bottom);
                    draw_circle(
                        window,
                        gx,
                        py,
                        6.0 * data.marker_scale,
                        data.surface_color.into(),
                    );
                    draw_circle(window, gx, py, 4.0 * data.marker_scale, s.color.into());
                }
                if let Some(lows) = &s.lower_values
                    && let Some(lv) = finite_val(lows.get(ix).copied().flatten())
                {
                    let py = oy + value_to_y(lv, &data.domain, top, bottom);
                    draw_circle(
                        window,
                        gx,
                        py,
                        5.5 * data.marker_scale,
                        data.surface_color.into(),
                    );
                    draw_circle(window, gx, py, 3.5 * data.marker_scale, s.color.into());
                }
            }
        }
    }
}

fn format_value_with(format_value: &Option<FormatFn>, v: f32) -> SharedString {
    match format_value {
        Some(f) => f(v),
        None => default_format_value(v),
    }
}

/// Interactive multi-series chart (`Line`, `Area`, `Bar`, `StackedBar`, `Composed`) with animated
/// entry, active-point guide/markers, keyboard navigation, and optional integrated [`ChartTooltip`].
#[derive(IntoElement)]
pub struct Chart {
    base: Div,
    id: ElementId,
    theme: Theme,
    kind: ChartKind,
    labels: Vec<SharedString>,
    series: Vec<ChartSeries>,
    height: Pixels,
    show_legend: Option<bool>,
    show_axis: bool,
    show_tooltip: bool,
    show_end_label: bool,
    empty_label: SharedString,
    selected: Option<usize>,
    animate_from: Option<Instant>,
    duration: Duration,
    format_value: Option<FormatFn>,
    focusable: bool,
    disabled: bool,
    on_select: Option<SelectFn>,
}

impl Chart {
    pub fn new(id: impl Into<ElementId>, theme: &Theme) -> Self {
        Self {
            base: div().flex().flex_col().w_full().min_w_0(),
            id: id.into(),
            theme: *theme,
            kind: ChartKind::Line,
            labels: Vec::new(),
            series: Vec::new(),
            height: px(220.0),
            show_legend: None,
            show_axis: true,
            show_tooltip: true,
            show_end_label: true,
            empty_label: SharedString::new_static("Sin datos"),
            selected: None,
            animate_from: None,
            duration: CHART_ENTER_DURATION,
            format_value: None,
            focusable: true,
            disabled: false,
            on_select: None,
        }
    }

    pub fn kind(mut self, kind: ChartKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn labels<S: Into<SharedString>>(mut self, labels: impl IntoIterator<Item = S>) -> Self {
        self.labels = labels.into_iter().map(Into::into).collect();
        self
    }

    pub fn series(mut self, series: Vec<ChartSeries>) -> Self {
        self.series = series;
        self
    }

    pub fn height(mut self, height: Pixels) -> Self {
        self.height = height.max(px(80.0));
        self
    }

    pub fn legend(mut self, show: bool) -> Self {
        self.show_legend = Some(show);
        self
    }

    pub fn axis(mut self, show: bool) -> Self {
        self.show_axis = show;
        self
    }

    pub fn show_tooltip(mut self, show: bool) -> Self {
        self.show_tooltip = show;
        self
    }

    pub fn end_label(mut self, show: bool) -> Self {
        self.show_end_label = show;
        self
    }

    pub fn empty_label(mut self, label: impl Into<SharedString>) -> Self {
        self.empty_label = label.into();
        self
    }

    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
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

    pub fn format(mut self, f: impl Fn(f32) -> SharedString + 'static) -> Self {
        self.format_value = Some(Rc::new(f));
        self
    }

    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_select(mut self, f: impl Fn(Option<usize>, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl Styled for Chart {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Chart {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = self.theme;
        let c = t.colors;
        let ty = t.typography;
        let id = self.id.clone();
        let enabled = !self.disabled;

        let point_count = self.labels.len().max(
            self.series
                .iter()
                .map(|s| s.values.len())
                .max()
                .unwrap_or(0),
        );

        let has_data = point_count > 0
            && self
                .series
                .iter()
                .any(|s| s.values.iter().any(|v| finite_val(*v).is_some()));

        let focus = (enabled && self.focusable).then(|| focus::handle(window, cx, &id));

        if !has_data {
            let empty_el = self
                .base
                .id(id.clone())
                .font_family(ty.ui_family)
                .p(px(14.0))
                .rounded(px(Radius::SM))
                .bg(c.surface_1)
                .h(self.height)
                .items_center()
                .justify_center()
                .when(self.disabled, |d| d.opacity(crate::DISABLED_OPACITY))
                .child(
                    div()
                        .text_size(px(ty.ui_size_sm))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(self.empty_label),
                );
            let marked = layout_probe::mark(empty_el, BoxKind::Region, id.to_string(), false);
            return focus::wire(marked, focus, &id, Radius::SM, t.focus_ring());
        }

        let full_labels: Vec<SharedString> = (0..point_count)
            .map(|i| {
                self.labels
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| SharedString::from((i + 1).to_string()))
            })
            .collect();

        let total_series = self.series.len();
        let resolved: Vec<ResolvedSeries> = self
            .series
            .iter()
            .enumerate()
            .map(|(i, s)| ResolvedSeries {
                kind: effective_series_kind(self.kind, s),
                color: s
                    .color
                    .unwrap_or_else(|| chart_series_color(&t, i, total_series)),
                values: s.values.clone(),
                lower_values: s.lower_values.clone(),
            })
            .collect();

        let slot_centered = matches!(self.kind, ChartKind::Bar | ChartKind::StackedBar)
            || (self.kind == ChartKind::Composed
                && resolved.iter().any(|s| s.kind == ChartKind::Bar));

        let domain = compute_chart_domain(self.kind, &self.series, point_count);
        let current_snapshots: Vec<SeriesSnapshot> = resolved
            .iter()
            .map(|s| SeriesSnapshot {
                values: s.values.clone(),
                lower_values: s.lower_values.clone(),
            })
            .collect();

        // Motion state (entrance Tween + live data transition Tween + marker pop)
        let motion_entity = window.use_keyed_state(
            ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("motion")),
            cx,
            |_, _| ChartMotionState {
                initialized: false,
                last_animate_from: None,
                tween: Tween::new(1.0),
                last_kind: self.kind,
                last_target: current_snapshots.clone(),
                from_values: current_snapshots.clone(),
                from_domain: domain.clone(),
                target_domain: domain.clone(),
                data_tween: Tween::new(1.0),
                active_initialized: false,
                last_active_ix: None,
                marker_pop: Tween::new(1.0),
            },
        );
        let (raw_progress, display_series, display_domain) = {
            let animate_from = self.animate_from;
            let dur = self.duration;
            let kind = self.kind;
            let data_ease = if slot_centered {
                ease::SWATCH
            } else {
                ease::SIGNATURE
            };
            motion_entity.update(cx, |s, _| {
                if !s.initialized {
                    s.initialized = true;
                    s.last_animate_from = animate_from;
                    if let Some(start) = animate_from {
                        s.tween.set(0.0);
                        s.tween.to_at(1.0, dur, Ease::Cubic(LINEAR_CURVE), start);
                    } else {
                        s.tween.set(1.0);
                    }
                    s.last_kind = kind;
                    s.last_target = current_snapshots.clone();
                    s.from_values = current_snapshots.clone();
                    s.from_domain = domain.clone();
                    s.target_domain = domain.clone();
                    s.data_tween.set(1.0);
                } else {
                    if s.last_animate_from != animate_from {
                        s.last_animate_from = animate_from;
                        if let Some(start) = animate_from {
                            s.tween.set(0.0);
                            s.tween.to_at(1.0, dur, Ease::Cubic(LINEAR_CURVE), start);
                        } else {
                            s.tween.set(1.0);
                        }
                        s.last_kind = kind;
                        s.last_target = current_snapshots.clone();
                        s.from_values = current_snapshots.clone();
                        s.from_domain = domain.clone();
                        s.target_domain = domain.clone();
                        s.data_tween.set(1.0);
                    } else if s.last_target != current_snapshots {
                        let compatible = s.last_kind == kind
                            && s.last_target.len() == current_snapshots.len()
                            && s.last_target
                                .iter()
                                .zip(current_snapshots.iter())
                                .all(|(a, b)| {
                                    a.values.len() == b.values.len()
                                        && a.lower_values.as_ref().map(Vec::len)
                                            == b.lower_values.as_ref().map(Vec::len)
                                });
                        if compatible && !motion::reduced_motion() {
                            let cur_k = s.data_tween.tick(window);
                            let mid_values: Vec<SeriesSnapshot> = s
                                .from_values
                                .iter()
                                .zip(s.last_target.iter())
                                .map(|(from_s, to_s)| SeriesSnapshot {
                                    values: blend_opt_values(&from_s.values, &to_s.values, cur_k),
                                    lower_values: match (&from_s.lower_values, &to_s.lower_values) {
                                        (Some(fl), Some(tl)) => {
                                            Some(blend_opt_values(fl, tl, cur_k))
                                        }
                                        (_, tl) => tl.clone(),
                                    },
                                })
                                .collect();
                            s.from_domain = blend_domain(&s.from_domain, &s.target_domain, cur_k);
                            s.from_values = mid_values;
                            s.last_target = current_snapshots.clone();
                            s.target_domain = domain.clone();
                            s.data_tween.set(0.0);
                            s.data_tween.to(1.0, dur, data_ease);
                        } else {
                            s.last_kind = kind;
                            s.last_target = current_snapshots.clone();
                            s.from_values = current_snapshots.clone();
                            s.from_domain = domain.clone();
                            s.target_domain = domain.clone();
                            s.data_tween.set(1.0);
                        }
                    }
                }

                let raw_p = s.tween.tick(window).clamp(0.0, 1.0);
                let data_k = s.data_tween.tick(window);
                let d_domain = blend_domain(&s.from_domain, &s.target_domain, data_k);
                let d_series: Vec<ResolvedSeries> = resolved
                    .iter()
                    .enumerate()
                    .map(|(i, rs)| {
                        if let (Some(fs), Some(ts)) = (s.from_values.get(i), s.last_target.get(i))
                            && data_k < 0.999
                        {
                            ResolvedSeries {
                                kind: rs.kind,
                                color: rs.color,
                                values: blend_opt_values(&fs.values, &ts.values, data_k),
                                lower_values: match (&fs.lower_values, &ts.lower_values) {
                                    (Some(fl), Some(tl)) => Some(blend_opt_values(fl, tl, data_k)),
                                    _ => rs.lower_values.clone(),
                                },
                            }
                        } else {
                            rs.clone()
                        }
                    })
                    .collect();
                (raw_p, d_series, d_domain)
            })
        };
        let line_progress = ease::WIPE.solve(raw_progress).clamp(0.0, 1.0);

        // Interactive hover / uncontrolled selection / tooltip pin state
        let hovered_state = window.use_keyed_state(
            ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("hover")),
            cx,
            |_, _| Option::<usize>::None,
        );
        let local_sel_state = window.use_keyed_state(
            ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("local-sel")),
            cx,
            |_, _| Option::<usize>::None,
        );
        let pinned_state = window.use_keyed_state(
            ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("pinned")),
            cx,
            |_, _| false,
        );
        let tip_anim_state = window.use_keyed_state(
            ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("tip-anim")),
            cx,
            |_, _| (Option::<usize>::None, Option::<Instant>::None, false),
        );
        let plot_bounds_cell = window
            .use_keyed_state(
                ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("bounds")),
                cx,
                |_, _| Rc::new(Cell::new(Option::<Bounds<Pixels>>::None)),
            )
            .read(cx)
            .clone();

        let cur_hover = *hovered_state.read(cx);
        let local_sel = *local_sel_state.read(cx);
        let pinned = *pinned_state.read(cx);

        let effective_selected = if self.on_select.is_some() {
            self.selected
        } else {
            self.selected.or(local_sel)
        };
        let active_ix = effective_selected
            .or(cur_hover)
            .filter(|&ix| ix < point_count);

        let marker_scale = motion_entity.update(cx, |s, _| {
            if !s.active_initialized {
                s.active_initialized = true;
                s.last_active_ix = active_ix;
                s.marker_pop.set(1.0);
            } else if s.last_active_ix != active_ix {
                s.last_active_ix = active_ix;
                if active_ix.is_some() && !motion::reduced_motion() {
                    s.marker_pop.set(0.6);
                    s.marker_pop.to(1.0, MARKER_POP_DUR, ease::POP);
                } else {
                    s.marker_pop.set(1.0);
                }
            }
            s.marker_pop.tick(window).max(0.2)
        });

        let tip_appeared_at = {
            let (prev_ix, prev_at, mounted) = *tip_anim_state.read(cx);
            if !mounted {
                tip_anim_state.update(cx, |slot, _| *slot = (active_ix, None, true));
                None
            } else {
                match (prev_ix, active_ix) {
                    (None, Some(ix)) => {
                        let at = Some(motion::now());
                        tip_anim_state.update(cx, |slot, _| *slot = (Some(ix), at, true));
                        at
                    }
                    (Some(_), None) => {
                        tip_anim_state.update(cx, |slot, _| *slot = (None, None, true));
                        None
                    }
                    (Some(p), Some(ix)) if p != ix => {
                        tip_anim_state.update(cx, |slot, _| *slot = (Some(ix), prev_at, true));
                        prev_at
                    }
                    _ => prev_at,
                }
            }
        };

        let format_value = self.format_value;

        // Legend & end-label header
        let show_legend = self.show_legend.unwrap_or(total_series > 1);
        let end_pill = (self.show_end_label
            && !matches!(self.kind, ChartKind::Bar | ChartKind::StackedBar)
            && raw_progress >= 0.65)
            .then(|| {
                let pill_pop = if raw_progress >= 1.0 || motion::reduced_motion() {
                    1.0
                } else {
                    let t = ((raw_progress - 0.65) / 0.35).clamp(0.0, 1.0);
                    ease::POP.solve(t).clamp(0.0, 1.0)
                };
                self.series.first().and_then(|s| {
                    s.values
                        .iter()
                        .rev()
                        .find_map(|v| finite_val(*v))
                        .map(|last_val| {
                            let color = resolved.first().map(|r| r.color).unwrap_or(c.text);
                            div()
                                .relative()
                                .top(px((1.0 - pill_pop) * 4.0))
                                .opacity(pill_pop)
                                .flex_none()
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded_full()
                                .bg(c.surface_2)
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(5.0))
                                .child(div().size(px(6.0)).rounded_full().bg(color))
                                .child(
                                    div()
                                        .text_size(px(ty.ui_size_xs))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(c.text)
                                        .whitespace_nowrap()
                                        .child(format_value_with(&format_value, last_val)),
                                )
                        })
                })
            })
            .flatten();

        let legend_el = show_legend.then(|| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(12.0))
                .children(self.series.iter().enumerate().map(|(i, s)| {
                    let r = &resolved[i];
                    let swatch = if r.kind == ChartKind::Bar || r.kind == ChartKind::StackedBar {
                        div().size(px(8.0)).rounded(px(2.5)).bg(r.color).flex_none()
                    } else {
                        div()
                            .w(px(10.0))
                            .h(px(3.0))
                            .rounded_full()
                            .bg(r.color)
                            .flex_none()
                    };
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .child(swatch)
                        .child(
                            div()
                                .text_size(px(ty.ui_size_xs))
                                .text_color(c.muted)
                                .whitespace_nowrap()
                                .child(s.name.clone()),
                        )
                }))
        });

        let header_row = (legend_el.is_some() || end_pill.is_some()).then(|| {
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(div().flex_1().min_w_0().children(legend_el))
                .children(end_pill)
        });

        // Y-axis column (top-to-bottom ticks)
        let y_axis_col = self.show_axis.then(|| {
            div()
                .flex()
                .flex_col()
                .justify_between()
                .items_end()
                .flex_none()
                .pt(px(2.0))
                .pb(px(22.0))
                .children(domain.ticks.iter().rev().map(|&tick| {
                    div()
                        .text_size(px(11.0))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(format_value_with(&format_value, tick))
                }))
        });

        // Plot canvas
        let canvas_data = ChartCanvasData {
            kind: self.kind,
            domain: display_domain,
            point_count,
            slot_centered,
            series: display_series,
            progress: line_progress,
            raw_progress,
            marker_scale,
            active_ix,
            show_grid: self.show_axis,
            grid_color: c.outline_soft,
            zero_color: Rgba {
                a: c.text.a * 0.22,
                ..c.text
            },
            guide_color: Rgba {
                a: c.muted.a * 0.65,
                ..c.muted
            },
            surface_color: c.surface_1,
        };

        let bounds_writer = plot_bounds_cell.clone();
        let plot_canvas = canvas(
            move |bounds, _, _| {
                bounds_writer.set(Some(bounds));
            },
            move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
                paint_chart_canvas(bounds, &canvas_data, window);
            },
        )
        .size_full();

        // Integrated ChartTooltip overlay
        let integrated_tooltip = if self.show_tooltip
            && let Some(ix) = active_ix
        {
            let entries: Vec<ChartTooltipEntry> = self
                .series
                .iter()
                .enumerate()
                .filter_map(|(si, s)| {
                    let val = finite_val(s.values.get(ix).copied().flatten())?;
                    let prev = if ix > 0 {
                        finite_val(s.values.get(ix - 1).copied().flatten())
                    } else {
                        None
                    };
                    Some(
                        ChartTooltipEntry::new(s.name.clone(), val, resolved[si].color)
                            .previous(prev),
                    )
                })
                .collect();

            if entries.is_empty() {
                None
            } else {
                let plot_w = plot_bounds_cell
                    .get()
                    .map(|b| f32::from(b.size.width))
                    .unwrap_or(360.0)
                    .max(200.0);
                let x_px = x_of_index(ix, plot_w, point_count, slot_centered, PLOT_PAD_X);
                let est_w = 216.0_f32;
                let tip_left = if x_px > plot_w * 0.5 {
                    (x_px - est_w - 14.0).clamp(4.0, (plot_w - est_w - 4.0).max(4.0))
                } else {
                    (x_px + 14.0).min((plot_w - est_w - 4.0).max(4.0))
                };

                let pinned_wr = pinned_state.clone();
                let hov_wr = hovered_state.clone();
                let sel_wr = local_sel_state.clone();
                let on_sel_cb = self.on_select.clone();
                let mut tip = ChartTooltip::new(
                    ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("tip")),
                    &t,
                    full_labels[ix].clone(),
                    entries,
                )
                .pinned(pinned)
                .focusable(false)
                .appeared_at(tip_appeared_at)
                .on_pin(move |next, window, cx| {
                    pinned_wr.update(cx, |p, cx| {
                        *p = next;
                        cx.notify();
                    });
                    if next {
                        if let Some(cb) = &on_sel_cb {
                            cb(Some(ix), window, cx);
                        } else {
                            sel_wr.update(cx, |s, cx| {
                                *s = Some(ix);
                                cx.notify();
                            });
                        }
                    } else {
                        hov_wr.update(cx, |h, cx| {
                            *h = None;
                            cx.notify();
                        });
                        if let Some(cb) = &on_sel_cb {
                            cb(None, window, cx);
                        } else {
                            sel_wr.update(cx, |s, cx| {
                                *s = None;
                                cx.notify();
                            });
                        }
                    }
                });

                if let Some(fmt_fn) = &format_value {
                    let f_clone = fmt_fn.clone();
                    tip = tip.format(move |v| f_clone(v));
                }

                Some(
                    div()
                        .absolute()
                        .top(px(6.0))
                        .left(px(tip_left))
                        .occlude()
                        .child(tip),
                )
            }
        } else {
            None
        };

        let plot_id = ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("plot"));
        let mut plot_box = div()
            .id(plot_id)
            .relative()
            .w_full()
            .h(self.height)
            .when(enabled, |d| d.cursor_crosshair())
            .child(plot_canvas)
            .children(integrated_tooltip);

        if enabled {
            let bounds_hover = plot_bounds_cell.clone();
            let hov_move = hovered_state.clone();
            let pinned_move = pinned_state.clone();
            plot_box = plot_box.on_mouse_move(move |ev: &MouseMoveEvent, _, cx| {
                if *pinned_move.read(cx) {
                    return;
                }
                let Some(b) = bounds_hover.get() else {
                    return;
                };
                let rel_x = f32::from(ev.position.x - b.origin.x);
                let w = f32::from(b.size.width);
                let next = nearest_point_index(rel_x, w, point_count, slot_centered, PLOT_PAD_X);
                if *hov_move.read(cx) != next {
                    hov_move.update(cx, |slot, cx| {
                        *slot = next;
                        cx.notify();
                    });
                }
            });

            let hov_leave = hovered_state.clone();
            let pinned_leave = pinned_state.clone();
            plot_box = plot_box.on_hover(move |inside, _, cx| {
                if !*inside && !*pinned_leave.read(cx) {
                    hov_leave.update(cx, |slot, cx| {
                        if slot.is_some() {
                            *slot = None;
                            cx.notify();
                        }
                    });
                }
            });

            let bounds_click = plot_bounds_cell.clone();
            let on_sel_click = self.on_select.clone();
            let sel_click = local_sel_state.clone();
            plot_box = plot_box.on_mouse_down(
                MouseButton::Left,
                move |ev: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    let Some(b) = bounds_click.get() else {
                        return;
                    };
                    let rel_x = f32::from(ev.position.x - b.origin.x);
                    let w = f32::from(b.size.width);
                    let next =
                        nearest_point_index(rel_x, w, point_count, slot_centered, PLOT_PAD_X);
                    if let Some(cb) = &on_sel_click {
                        cb(next, window, cx);
                    } else {
                        sel_click.update(cx, |slot, cx| {
                            *slot = next;
                            cx.notify();
                        });
                    }
                },
            );
        }

        // X-axis labels row (thinned if dense so labels never wrap or overlap)
        let plot_w_est = plot_bounds_cell
            .get()
            .map(|b| f32::from(b.size.width))
            .unwrap_or(360.0)
            .max(120.0);
        let max_labels = ((plot_w_est / 54.0).floor() as usize).max(2);
        let label_step = point_count.div_ceil(max_labels).max(1);

        let x_axis = if slot_centered && label_step == 1 {
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .children(full_labels.iter().map(|lbl| {
                    div().flex_1().flex().justify_center().child(
                        div()
                            .text_size(px(11.0))
                            .text_color(c.muted)
                            .whitespace_nowrap()
                            .child(lbl.clone()),
                    )
                }))
        } else {
            div()
                .w_full()
                .px(px(if slot_centered { 4.0 } else { PLOT_PAD_X - 4.0 }))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(4.0))
                .children(full_labels.iter().enumerate().filter_map(|(i, lbl)| {
                    if i % label_step == 0 || i == point_count - 1 {
                        Some(
                            div()
                                .text_size(px(11.0))
                                .text_color(c.muted)
                                .whitespace_nowrap()
                                .child(lbl.clone()),
                        )
                    } else {
                        None
                    }
                }))
        };

        let mut root = self
            .base
            .id(id.clone())
            .font_family(ty.ui_family)
            .p(px(14.0))
            .rounded(px(Radius::SM))
            .bg(c.surface_1)
            .gap(px(10.0))
            .when(self.disabled, |d| d.opacity(crate::DISABLED_OPACITY))
            .children(header_row)
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(8.0))
                    .children(y_axis_col)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(plot_box)
                            .child(x_axis),
                    ),
            );

        if enabled {
            let on_sel_key = self.on_select;
            let sel_key = local_sel_state;
            let hov_key = hovered_state;
            let pinned_key = pinned_state;
            let cur_active = active_ix;
            root = root.on_key_down(move |ev: &KeyDownEvent, window, cx| {
                let m = ev.keystroke.modifiers;
                if m.control || m.alt || m.platform || m.function {
                    return;
                }
                let next: Option<Option<usize>> = match ev.keystroke.key.as_str() {
                    "right" => Some(Some(match cur_active {
                        None => 0,
                        Some(i) => (i + 1).min(point_count - 1),
                    })),
                    "left" => Some(Some(match cur_active {
                        None => point_count - 1,
                        Some(i) => i.saturating_sub(1),
                    })),
                    "home" => Some(Some(0)),
                    "end" => Some(Some(point_count - 1)),
                    "escape" => Some(None),
                    _ => None,
                };
                if let Some(next_sel) = next {
                    cx.stop_propagation();
                    if next_sel.is_none() {
                        pinned_key.update(cx, |p, _| *p = false);
                        hov_key.update(cx, |h, cx| {
                            *h = None;
                            cx.notify();
                        });
                    }
                    if let Some(cb) = &on_sel_key {
                        cb(next_sel, window, cx);
                    } else {
                        sel_key.update(cx, |slot, cx| {
                            *slot = next_sel;
                            cx.notify();
                        });
                    }
                }
            });
        }

        let root = layout_probe::mark(root, BoxKind::Region, id.to_string(), false);
        focus::wire(root, focus, &id, Radius::SM, t.focus_ring())
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext};
    use mk_theme::Theme;
    use std::cell::Cell;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{self, BoxKind};
    use crate::motion::testing::{advance, assert_idle, freeze_clock, reduced_motion_override};
    use crate::testing::{open_window, press};

    #[test]
    fn domain_and_scale_calculations() {
        let single = vec![ChartSeries::from_values("Ventas", [14.0, 32.0, 25.0])];
        let dom = compute_chart_domain(ChartKind::Line, &single, 3);
        assert_eq!(dom.min, 0.0);
        assert!(dom.max >= 32.0);
        assert!(dom.ticks.contains(&0.0));

        let stacked = vec![
            ChartSeries::from_values("Ana", [10.0, 20.0]),
            ChartSeries::from_values("Luis", [15.0, 25.0]),
        ];
        let s_dom = compute_chart_domain(ChartKind::StackedBar, &stacked, 2);
        assert_eq!(s_dom.min, 0.0);
        assert!(s_dom.max >= 45.0);

        let neg = vec![ChartSeries::from_values("Delta", [-12.0, 18.0])];
        let n_dom = compute_chart_domain(ChartKind::Bar, &neg, 2);
        assert!(n_dom.min <= -12.0);
        assert!(n_dom.max >= 18.0);

        assert_eq!(value_to_y(dom.min, &dom, 10.0, 110.0), 110.0);
        assert_eq!(value_to_y(dom.max, &dom, 10.0, 110.0), 10.0);
    }

    #[test]
    fn contiguous_runs_splits_none_gaps_and_lower_values() {
        let vals = vec![
            Some(10.0),
            Some(20.0),
            None,
            Some(15.0),
            Some(25.0),
            Some(30.0),
        ];
        assert_eq!(
            contiguous_runs(&vals, None, vals.len()),
            vec![vec![0, 1], vec![3, 4, 5]]
        );

        let lowers = vec![
            Some(4.0),
            None,
            Some(6.0),
            Some(8.0),
            Some(10.0),
            Some(12.0),
        ];
        assert_eq!(
            contiguous_runs(&vals, Some(&lowers), vals.len()),
            vec![vec![0], vec![3, 4, 5]]
        );
    }

    #[test]
    fn nearest_point_index_edge_and_center() {
        assert_eq!(nearest_point_index(0.0, 200.0, 4, false, 10.0), Some(0));
        assert_eq!(nearest_point_index(195.0, 200.0, 4, false, 10.0), Some(3));
        assert_eq!(nearest_point_index(25.0, 200.0, 4, true, 10.0), Some(0));
        assert_eq!(nearest_point_index(75.0, 200.0, 4, true, 10.0), Some(1));
        assert_eq!(nearest_point_index(10.0, 200.0, 0, false, 10.0), None);
    }

    struct ChartHarness {
        kind: ChartKind,
        selected: Rc<Cell<Option<usize>>>,
        animate_from: Option<Instant>,
        show_tooltip: bool,
    }

    impl Render for ChartHarness {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let sel_cell = self.selected.clone();
            let view = cx.entity();

            let series = match self.kind {
                ChartKind::Composed => vec![
                    ChartSeries::new(
                        "Rango",
                        vec![Some(24.0), Some(36.0), None, Some(32.0), Some(38.0)],
                    )
                    .kind(ChartKind::Area)
                    .lower_values(vec![
                        Some(16.0),
                        Some(24.0),
                        None,
                        Some(22.0),
                        Some(26.0),
                    ]),
                    ChartSeries::from_values("Ventas", [20.0, 32.0, 18.0, 28.0, 35.0])
                        .kind(ChartKind::Bar),
                    ChartSeries::from_values("Meta", [25.0, 30.0, 28.0, 34.0, 36.0])
                        .kind(ChartKind::Line),
                ],
                ChartKind::Area => vec![
                    ChartSeries::new("Banda", vec![Some(20.0), Some(34.0), None, Some(28.0)])
                        .lower_values(vec![Some(10.0), Some(18.0), None, Some(14.0)]),
                ],
                _ => vec![
                    ChartSeries::new("Ana", vec![Some(18.0), Some(26.0), None, Some(31.0)]),
                    ChartSeries::from_values("Luis", [12.0, 19.0, 24.0, 22.0]),
                ],
            };

            let labels = match self.kind {
                ChartKind::Composed => vec!["Lun", "Mar", "Mié", "Jue", "Vie"],
                _ => vec!["S1", "S2", "S3", "S4"],
            };

            let root = div().size_full().p(px(16.0)).bg(t.colors.bg).child(
                Chart::new("ch-test", &t)
                    .kind(self.kind)
                    .labels(labels)
                    .series(series)
                    .selected(self.selected.get())
                    .show_tooltip(self.show_tooltip)
                    .animate_from(self.animate_from)
                    .on_select(move |ix, _, cx| {
                        sel_cell.set(ix);
                        view.update(cx, |_, cx| cx.notify());
                    }),
            );
            layout_probe::mark(root, BoxKind::Region, "root", false)
        }
    }

    #[gpui::test]
    fn renders_all_chart_kinds_with_gaps_and_bands(cx: &mut TestAppContext) {
        for kind in [
            ChartKind::Line,
            ChartKind::Area,
            ChartKind::Bar,
            ChartKind::StackedBar,
            ChartKind::Composed,
        ] {
            let selected = Rc::new(Cell::new(Some(1)));
            let (_, vcx) = open_window(cx, move |_, _| ChartHarness {
                kind,
                selected,
                animate_from: None,
                show_tooltip: true,
            });
            assert_idle(vcx);
        }
    }

    #[gpui::test]
    fn keyboard_navigation_moves_and_clears_selection(cx: &mut TestAppContext) {
        let selected = Rc::new(Cell::new(None));
        let sel_ref = selected.clone();
        let (_, vcx) = open_window(cx, move |_, _| ChartHarness {
            kind: ChartKind::Composed,
            selected: sel_ref,
            animate_from: None,
            show_tooltip: true,
        });

        press(vcx, "tab right");
        assert_eq!(selected.get(), Some(0));

        press(vcx, "right");
        assert_eq!(selected.get(), Some(1));

        press(vcx, "end");
        assert_eq!(selected.get(), Some(4));

        press(vcx, "left");
        assert_eq!(selected.get(), Some(3));

        press(vcx, "home");
        assert_eq!(selected.get(), Some(0));

        press(vcx, "escape");
        assert_eq!(selected.get(), None);
    }

    #[gpui::test]
    fn chart_settles_idle_and_honors_reduced_motion(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let t0 = motion::now();
        let (_, vcx) = open_window(cx, move |_, _| ChartHarness {
            kind: ChartKind::Line,
            selected: Rc::new(Cell::new(None)),
            animate_from: Some(t0),
            show_tooltip: false,
        });

        advance(Duration::from_millis(650));
        assert_idle(vcx);

        let _r2 = reduced_motion_override(true);
        let t1 = motion::now();
        let (_, vcx2) = open_window(cx, move |_, _| ChartHarness {
            kind: ChartKind::Bar,
            selected: Rc::new(Cell::new(None)),
            animate_from: Some(t1),
            show_tooltip: false,
        });
        assert_idle(vcx2);
    }

    #[gpui::test]
    fn chart_passes_layout_audit(cx: &mut TestAppContext) {
        let (_, vcx) = open_window(cx, |_, _| ChartHarness {
            kind: ChartKind::Composed,
            selected: Rc::new(Cell::new(Some(1))),
            animate_from: None,
            show_tooltip: true,
        });
        for width in [360.0_f32, 720.0] {
            let frame = measure(vcx, width, 460.0);
            let mut bad = Vec::new();
            let at = |msg: &str| format!("width {width}: {msg}");
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "root", &[], &mut bad);
            assert!(bad.is_empty(), "layout audit failed: {bad:#?}");
        }
    }

    #[gpui::test]
    fn live_series_update_glides_and_idles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        struct LiveChartHost {
            values: Vec<Option<f32>>,
        }
        impl Render for LiveChartHost {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let t = Theme::dark();
                Chart::new("live-ch", &t)
                    .kind(ChartKind::Bar)
                    .labels(vec!["A", "B", "C", "D"])
                    .series(vec![ChartSeries::new("Serie", self.values.clone())])
            }
        }

        let (view, vcx) = open_window(cx, |_, _| LiveChartHost {
            values: vec![Some(10.0), Some(20.0), Some(15.0), Some(25.0)],
        });
        assert_idle(vcx);

        let probe = crate::motion::testing::FrameProbe::start();
        view.update(vcx, |h, cx| {
            h.values = vec![Some(30.0), Some(12.0), Some(28.0), Some(18.0)];
            cx.notify();
        });
        crate::motion::testing::render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "live data update should request smooth transition frames"
        );
        crate::motion::testing::settle(vcx);
        assert_idle(vcx);
    }
}
