//! `RadarChart`: profiles over several measures on radial axes, in the chart family
//! (web `radar-chart`, `components/radar-chart/engine.ts`, `radar-chart.css`).
//!
//! Look: hairline rings (polygons or circles) and spokes (`chart.css:79-83`), a name per axis
//! (`radar-chart.css:31-39`), and each series as an 18 % area with a 2 px edge and its points
//! (`radar-chart.css:41-54`). The axis under the pointer gets chart's dotted guide and a bolder
//! name (`engine.ts:193-203`); a legend pill brings its series forward and dims the rest to 20 %
//! (`engine.ts:213-222`, `radar-chart.css:56-62`).
//!
//! Motion: the first appearance grows each shape out of the middle for 700 ms `SWATCH`, 90 ms
//! apart (`engine.ts:250-263`); new data glides from the drawn values for 600 ms `SWATCH`
//! (`engine.ts:246-248`); the selected axis' point pops `3 -> 5` over 300 ms `POP` (`engine.ts:184-187`).
//! Reduced motion shows every final state at once and nothing asks for frames at rest.
//!
//! ```ignore
//! RadarChart::new("profile", &theme)
//!     .axes(["Diseño", "Rapidez", "Calidad", "Soporte", "Alcance"])
//!     .series(vec![RadarSeries::from_values("Ana", [8.0, 6.0, 7.0, 9.0, 5.0])])
//!     .max(10.0)
//!     .selected(axis)
//!     .on_select(|axis, _, cx| { /* update axis */ })
//! ```

use std::cell::Cell;
use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Div, ElementId, FontWeight, Hsla, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement, Path, PathBuilder, Pixels, RenderOnce,
    SharedString, StyleRefinement, Styled, Window, canvas, div, point, prelude::*, px,
};
use mk_theme::{Radius, Rgba, Theme};

use super::{FormatFn, chart_series_color};
use crate::chart_tooltip::{ChartTooltip, ChartTooltipEntry};
use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::motion as kit_motion;
use crate::paint::{paint_disc, paint_ring};

/// Each shape's first-appearance growth (`0.7`, `radar-chart/engine.ts:252`).
pub const RADAR_ENTER_DURATION: Duration = Duration::from_millis(700);
/// The stagger between series (`stagger = 0.09`, `radar-chart/engine.ts:251`).
pub const RADAR_STAGGER: Duration = Duration::from_millis(90);
/// New data glides (`duration: 0.6`, `radar-chart/engine.ts:247`).
pub const RADAR_GLIDE_DURATION: Duration = Duration::from_millis(600);
/// The axis point's pop (`duration: 0.3`, `radar-chart/engine.ts:186`).
pub const RADAR_DOT_POP_DURATION: Duration = Duration::from_millis(300);
/// A deselected dot shrinks back, `duration: 0.2`, `power2.out` (`engine.ts:186`).
pub const RADAR_DOT_SHRINK_DURATION: Duration = Duration::from_millis(200);
/// Point radii at rest and when selected (`r: 3` / `r: 5`, `radar-chart/engine.ts:149,184`).
pub const RADAR_DOT_RADIUS: f32 = 3.0;
pub const RADAR_DOT_ACTIVE_RADIUS: f32 = 5.0;
/// Opacity of the series outside the legend focus (`opacity: 0.2`, `radar-chart.css:60-62`).
pub const RADAR_DIM_OPACITY: f32 = 0.2;
/// The area's fill (`fill-opacity: 0.18`, `radar-chart.css:41-43`).
mod style {
    pub const AREA_FILL: f32 = 0.18;
    pub const EDGE_WIDTH: f32 = 2.0;
    pub const DOT_RING: f32 = 1.5;
    pub const LABEL_SIZE: f32 = 11.0;
    pub const LABEL_GAP: f32 = 14.0;
}

type SelectFn = Rc<dyn Fn(Option<usize>, &mut Window, &mut App) + 'static>;

/// The ring shape (`grid`, `radar-chart/engine.ts:31`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RadarGrid {
    #[default]
    Polygon,
    Circle,
}

/// One series of a [`RadarChart`].
#[derive(Clone, Debug, PartialEq)]
pub struct RadarSeries {
    pub name: SharedString,
    pub values: Vec<Option<f32>>,
    pub color: Option<Rgba>,
}

impl RadarSeries {
    pub fn new(name: impl Into<SharedString>, values: Vec<Option<f32>>) -> Self {
        Self {
            name: name.into(),
            values,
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

    pub fn color(mut self, color: Rgba) -> Self {
        self.color = Some(color);
        self
    }
}

#[derive(Clone)]
struct ResolvedSeries {
    name: SharedString,
    values: Vec<Option<f32>>,
    color: Rgba,
}

/// Radially arranged multi-series chart with animated growth, an axis guide, hover/keyboard
/// selection, a legend that focuses a series, and an optional integrated [`ChartTooltip`].
#[derive(IntoElement)]
pub struct RadarChart {
    base: Div,
    id: ElementId,
    theme: Theme,
    axes: Vec<SharedString>,
    series: Vec<RadarSeries>,
    max: Option<f32>,
    levels: Option<usize>,
    grid: RadarGrid,
    size: Option<f32>,
    label: SharedString,
    show_legend: Option<bool>,
    empty_label: SharedString,
    selected: Option<usize>,
    animate_from: Option<Instant>,
    format_value: Option<FormatFn>,
    focusable: bool,
    disabled: bool,
    on_select: Option<SelectFn>,
}

impl RadarChart {
    pub fn new(id: impl Into<ElementId>, theme: &Theme) -> Self {
        Self {
            base: div().flex().flex_col().items_center().w_full().min_w_0(),
            id: id.into(),
            theme: *theme,
            axes: Vec::new(),
            series: Vec::new(),
            max: None,
            levels: None,
            grid: RadarGrid::Polygon,
            size: None,
            label: SharedString::default(),
            show_legend: None,
            empty_label: SharedString::new_static("Sin datos para mostrar"),
            selected: None,
            animate_from: None,
            format_value: None,
            focusable: true,
            disabled: false,
            on_select: None,
        }
    }

    /// The measures, clockwise from the top (`axes`, `radar-chart/engine.ts:25`).
    pub fn axes<S: Into<SharedString>>(mut self, axes: impl IntoIterator<Item = S>) -> Self {
        self.axes = axes.into_iter().map(Into::into).collect();
        self
    }

    pub fn series(mut self, series: Vec<RadarSeries>) -> Self {
        self.series = series;
        self
    }

    /// The outer ring's value (default: the largest value, rounded up, `engine.ts:80`).
    pub fn max(mut self, max: f32) -> Self {
        self.max = Some(max);
        self
    }

    /// Number of rings (default 4, `radar-chart/engine.ts:27`).
    pub fn levels(mut self, levels: usize) -> Self {
        self.levels = Some(levels);
        self
    }

    /// Ring shape (default polygon, `radar-chart/engine.ts:29`).
    pub fn grid(mut self, grid: RadarGrid) -> Self {
        self.grid = grid;
        self
    }

    /// Diameter in px (default 300, `radar-chart/engine.ts:93`).
    pub fn size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }

    /// Accessible name (the web canvas title); also names the layout probe.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    pub fn legend(mut self, show: bool) -> Self {
        self.show_legend = Some(show);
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

impl Styled for RadarChart {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

fn polar(cx: f32, cy: f32, r: f32, angle: f32) -> (f32, f32) {
    (cx + r * angle.sin(), cy - r * angle.cos())
}

/// The largest value rounded up to a friendly step (`niceMax`, `radar-chart/engine.ts:48-53`).
pub fn nice_max(value: f32) -> f32 {
    if !value.is_finite() || value <= 0.0 {
        return 1.0;
    }
    let power = 10.0_f32.powf(value.log10().floor());
    let fraction = value / power;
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

/// Radius of the rings, leaving room for the axis names (`radar-chart/engine.ts:96-97`).
fn radar_radius(size: f32, max_chars: usize) -> f32 {
    let reserve = (max_chars as f32 * 3.6 + style::LABEL_GAP).clamp(36.0, 64.0);
    (size / 2.0 - reserve).max(40.0)
}

/// The angle of axis `k` (clockwise from the top, `engine.ts:83`).
pub fn radar_angle(k: usize, n: usize) -> f32 {
    if n == 0 {
        0.0
    } else {
        (k as f32 / n as f32) * TAU
    }
}

/// The point of `value` on axis `k` of `n` (`pointOf`, `radar-chart/engine.ts:105`).
#[allow(clippy::too_many_arguments)]
pub fn radar_point(
    value: f32,
    k: usize,
    n: usize,
    cx: f32,
    cy: f32,
    r: f32,
    max: f32,
) -> (f32, f32) {
    let safe_max = if max.is_finite() && max > 0.0 {
        max
    } else {
        1.0
    };
    let ratio = (value.min(safe_max) / safe_max).clamp(0.0, 1.0);
    polar(cx, cy, ratio * r, radar_angle(k, n))
}

/// The axis nearest the pointer's angle around the middle, or `active` right at the middle
/// (`axisAt`, `radar-chart/engine.ts:279-287`).
fn radar_hit(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    r: f32,
    n: usize,
    active: Option<usize>,
) -> Option<usize> {
    if n == 0 {
        return None;
    }
    let cx = width / 2.0;
    let cy = height / 2.0;
    let dx = x - cx;
    let dy = y - cy;
    if (dx * dx + dy * dy).sqrt() < r * 0.12 {
        return active;
    }
    let a = dx.atan2(-dy).rem_euclid(TAU);
    let step = TAU / n as f32;
    Some((((a / step).round() as isize).rem_euclid(n as isize)) as usize)
}

fn polygon(points: &[(f32, f32)], stroke: Option<f32>) -> Option<Path<Pixels>> {
    if points.len() < 2 {
        return None;
    }
    let mut builder = match stroke {
        Some(width) => PathBuilder::stroke(px(width)),
        None => PathBuilder::fill(),
    };
    builder.move_to(point(px(points[0].0), px(points[0].1)));
    for &(x, y) in &points[1..] {
        builder.line_to(point(px(x), px(y)));
    }
    builder.close();
    builder.build().ok()
}

fn line_path(x0: f32, y0: f32, x1: f32, y1: f32, dotted: bool) -> Option<Path<Pixels>> {
    let mut builder = PathBuilder::stroke(px(1.0));
    if dotted {
        builder = builder.dash_array(&[px(2.0), px(4.0)]);
    }
    builder.move_to(point(px(x0), px(y0)));
    builder.line_to(point(px(x1), px(y1)));
    builder.build().ok()
}

/// One frame of the radar's motion.
struct RadarFrame {
    shown: Vec<Vec<f32>>,
    dot_radius: f32,
    shrink: Option<(usize, f32)>,
    running: bool,
}

struct RadarGlide {
    from: Vec<Vec<f32>>,
    started: Instant,
}

struct RadarMotion {
    entered_at: Option<Instant>,
    last_animate_from: Option<Instant>,
    raw: Vec<Vec<Option<f32>>>,
    shown: Vec<Vec<f32>>,
    glide: Option<RadarGlide>,
    active: Option<usize>,
    dot_at: Option<Instant>,
    shrink: Option<(usize, Instant)>,
}

impl RadarMotion {
    fn new(
        raw: &[Vec<Option<f32>>],
        shown: &[Vec<f32>],
        entered_at: Option<Instant>,
        animate_from: Option<Instant>,
        active: Option<usize>,
    ) -> Self {
        Self {
            entered_at,
            last_animate_from: animate_from,
            raw: raw.to_vec(),
            shown: shown.to_vec(),
            glide: None,
            active,
            dot_at: None,
            shrink: None,
        }
    }
}

fn share_seconds(elapsed: Duration, total: Duration) -> f32 {
    if total.is_zero() {
        return 1.0;
    }
    (elapsed.as_secs_f32() / total.as_secs_f32()).clamp(0.0, 1.0)
}

fn ease_swatch(t: f32) -> f32 {
    mk_theme::motion::ease::SWATCH.solve(t.clamp(0.0, 1.0))
}

/// Everything the radar canvas needs for one frame.
struct RadarCanvasData {
    axes: Vec<SharedString>,
    series: Vec<ResolvedSeries>,
    shown: Vec<Vec<f32>>,
    max: f32,
    levels: usize,
    grid: RadarGrid,
    active: Option<usize>,
    dot_radius: f32,
    shrink: Option<(usize, f32)>,
    focus_series: Option<usize>,
    grid_color: Rgba,
    guide_color: Rgba,
    surface: Rgba,
}

fn paint_radar_canvas(bounds: Bounds<Pixels>, data: &RadarCanvasData, window: &mut Window) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    let n = data.axes.len();
    if w <= 4.0 || h <= 4.0 || n == 0 {
        return;
    }
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let size = w.min(h);
    let cx = ox + w / 2.0;
    let cy = oy + h / 2.0;
    let max_chars = data
        .axes
        .iter()
        .map(|a| a.chars().count())
        .max()
        .unwrap_or(0);
    let r = radar_radius(size, max_chars);

    // Rings.
    let grid: Hsla = data.grid_color.into();
    let levels = data.levels.max(1);
    for level in 1..=levels {
        let radius = r * level as f32 / levels as f32;
        match data.grid {
            RadarGrid::Circle => paint_ring(window, point(px(cx), px(cy)), radius, 1.0, grid),
            RadarGrid::Polygon => {
                let points: Vec<(f32, f32)> = (0..n)
                    .map(|k| polar(cx, cy, radius, radar_angle(k, n)))
                    .collect();
                if let Some(path) = polygon(&points, Some(1.0)) {
                    window.paint_path(path, grid);
                }
            }
        }
    }

    // Spokes.
    for k in 0..n {
        let (x, y) = polar(cx, cy, r, radar_angle(k, n));
        if let Some(path) = line_path(cx, cy, x, y, false) {
            window.paint_path(path, grid);
        }
    }

    // The selected axis' dotted guide, behind the shapes (`engine.ts:137-139`).
    if let Some(k) = data.active {
        let (x, y) = polar(cx, cy, r, radar_angle(k, n));
        if let Some(path) = line_path(cx, cy, x, y, true) {
            window.paint_path(path, Hsla::from(data.guide_color));
        }
    }

    // Series.
    for (s, series) in data.series.iter().enumerate() {
        let values = data.shown.get(s);
        let points: Vec<(f32, f32)> = (0..n)
            .map(|k| {
                let value = values.and_then(|list| list.get(k).copied()).unwrap_or(0.0);
                radar_point(value, k, n, cx, cy, r, data.max)
            })
            .collect();
        let dim = data.focus_series.is_some_and(|f| f != s);
        let group_a = if dim { RADAR_DIM_OPACITY } else { 1.0 };
        let color = series.color;

        if let Some(path) = polygon(&points, None) {
            let fill = Rgba {
                a: color.a * style::AREA_FILL * group_a,
                ..color
            };
            window.paint_path(path, Hsla::from(fill));
        }
        if let Some(path) = polygon(&points, Some(style::EDGE_WIDTH)) {
            let stroke = Rgba {
                a: color.a * group_a,
                ..color
            };
            window.paint_path(path, Hsla::from(stroke));
        }
        for (k, &(x, y)) in points.iter().enumerate() {
            if !series
                .values
                .get(k)
                .copied()
                .flatten()
                .is_some_and(f32::is_finite)
            {
                continue;
            }
            let radius = if data.active == Some(k) {
                data.dot_radius
            } else if let Some((ix, r)) = data.shrink
                && ix == k
            {
                r
            } else {
                RADAR_DOT_RADIUS
            };
            let ring = Rgba {
                a: data.surface.a * group_a,
                ..data.surface
            };
            let dot = Rgba {
                a: color.a * group_a,
                ..color
            };
            paint_disc(window, x, y, radius + style::DOT_RING / 2.0, ring);
            paint_disc(window, x, y, (radius - style::DOT_RING / 2.0).max(0.5), dot);
        }
    }
}

impl RenderOnce for RadarChart {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = self.theme;
        let c = t.colors;
        let ty = t.typography;
        let id = self.id.clone();
        let enabled = !self.disabled;
        let at = kit_motion::now();
        let reduced = kit_motion::reduced_motion();

        let axes: Vec<SharedString> = self.axes.clone();
        let raw_series = self.series.clone();
        let total_series = raw_series.len();
        let series: Vec<ResolvedSeries> = raw_series
            .iter()
            .enumerate()
            .map(|(i, s)| ResolvedSeries {
                name: s.name.clone(),
                values: s.values.clone(),
                color: s
                    .color
                    .unwrap_or_else(|| chart_series_color(&t, i, total_series)),
            })
            .collect();
        let has_data = axes.len() >= 3
            && series
                .iter()
                .any(|s| s.values.iter().any(|v| v.is_some_and(f32::is_finite)));
        let size = self.size.unwrap_or(300.0).max(180.0);
        let levels = self.levels.unwrap_or(4).max(1);
        let grid = self.grid;
        let max_value = series
            .iter()
            .flat_map(|s| s.values.iter().filter_map(|v| v.filter(|x| x.is_finite())))
            .fold(0.0_f32, f32::max);
        let max = self
            .max
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or_else(|| nice_max(max_value));
        let format_value = self.format_value.clone();
        let probe_label = if self.label.is_empty() {
            id.to_string()
        } else {
            self.label.to_string()
        };
        let focus = (enabled && self.focusable).then(|| focus::handle(window, cx, &id));

        if !has_data {
            let empty = self
                .base
                .id(id.clone())
                .font_family(ty.ui_family)
                .gap(px(12.0))
                .when(self.disabled, |d| d.opacity(crate::DISABLED_OPACITY))
                .child(
                    div()
                        .w_full()
                        .min_h(px(160.0))
                        .rounded(px(24.0))
                        .bg(c.surface_2)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(ty.ui_size_sm))
                        .text_color(c.muted)
                        .child(self.empty_label.clone()),
                );
            let marked = layout_probe::mark(empty, BoxKind::Region, probe_label, false);
            return focus::wire(marked, focus, &id, Radius::SM, t.focus_ring());
        }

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
        let focus_series_state = window.use_keyed_state(
            ElementId::NamedChild(
                Box::new(id.clone()),
                SharedString::new_static("focus-series"),
            ),
            cx,
            |_, _| Option::<usize>::None,
        );
        let bounds_cell = window
            .use_keyed_state(
                ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("bounds")),
                cx,
                |_, _| Rc::new(Cell::new(Option::<Bounds<Pixels>>::None)),
            )
            .read(cx)
            .clone();

        let cur_hover = *hovered_state.read(cx);
        let local_sel = *local_sel_state.read(cx);
        let focus_series = *focus_series_state.read(cx);
        let effective_selected = if self.on_select.is_some() {
            self.selected
        } else {
            self.selected.or(local_sel)
        };
        let active = effective_selected
            .or(cur_hover)
            .filter(|&ix| ix < axes.len());

        let raw: Vec<Vec<Option<f32>>> = series.iter().map(|s| s.values.clone()).collect();
        let target: Vec<Vec<f32>> = raw
            .iter()
            .map(|list| {
                list.iter()
                    .map(|v| v.filter(|x| x.is_finite()).unwrap_or(0.0))
                    .collect()
            })
            .collect();
        let animate_from = self.animate_from;
        let motion_entity = window.use_keyed_state(
            ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("motion")),
            cx,
            |_, _| {
                let entered = (!reduced).then(|| animate_from.unwrap_or(at));
                RadarMotion::new(&raw, &target, entered, animate_from, active)
            },
        );
        let reduced_motion = reduced;
        let frame = motion_entity.update(cx, |s, _| {
            if s.last_animate_from != animate_from {
                s.last_animate_from = animate_from;
                if let Some(start) = animate_from {
                    s.entered_at = (!reduced_motion).then_some(start);
                    s.glide = None;
                }
            }
            let changed = s.raw != raw;
            if changed {
                let comparable = !reduced_motion
                    && s.raw.len() == raw.len()
                    && s.shown.len() == raw.len()
                    && s.raw
                        .iter()
                        .zip(&raw)
                        .zip(&s.shown)
                        .all(|((a, b), shown)| a.len() == b.len() && shown.len() == b.len())
                    && !raw.is_empty();
                if comparable {
                    s.entered_at = None;
                    s.glide = Some(RadarGlide {
                        from: s.shown.clone(),
                        started: at,
                    });
                } else if !reduced_motion {
                    s.glide = None;
                    s.entered_at = Some(at);
                } else {
                    s.glide = None;
                    s.entered_at = None;
                }
                s.raw = raw.clone();
            }

            let shown = if let Some(start) = s.entered_at {
                let elapsed = at.saturating_duration_since(start).as_secs_f32();
                let total = RADAR_ENTER_DURATION.as_secs_f32()
                    + RADAR_STAGGER.as_secs_f32() * target.len().saturating_sub(1) as f32;
                if !reduced_motion && elapsed < total {
                    target
                        .iter()
                        .enumerate()
                        .map(|(series_ix, list)| {
                            let delay = RADAR_STAGGER.as_secs_f32() * series_ix as f32;
                            let local = ((elapsed - delay) / RADAR_ENTER_DURATION.as_secs_f32())
                                .clamp(0.0, 1.0);
                            let k = ease_swatch(local);
                            list.iter().map(|v| v * k).collect()
                        })
                        .collect()
                } else {
                    s.entered_at = None;
                    target.clone()
                }
            } else if let Some(g) = &s.glide {
                if reduced_motion {
                    s.glide = None;
                    target.clone()
                } else {
                    let p = share_seconds(
                        at.saturating_duration_since(g.started),
                        RADAR_GLIDE_DURATION,
                    );
                    if p < 1.0 {
                        let k = ease_swatch(p);
                        target
                            .iter()
                            .enumerate()
                            .map(|(series_ix, list)| {
                                let from = g.from.get(series_ix);
                                list.iter()
                                    .enumerate()
                                    .map(|(axis_ix, &to)| {
                                        let start = from
                                            .and_then(|l| l.get(axis_ix).copied())
                                            .unwrap_or(0.0);
                                        start + (to - start) * k
                                    })
                                    .collect()
                            })
                            .collect()
                    } else {
                        s.glide = None;
                        target.clone()
                    }
                }
            } else {
                target.clone()
            };
            s.shown = shown.clone();

            if s.active != active {
                // The dot left behind shrinks back to 3 (`engine.ts:186`).
                s.shrink = s.active.filter(|_| !reduced_motion).map(|ix| (ix, at));
                s.active = active;
                s.dot_at = (active.is_some() && !reduced_motion).then_some(at);
            }
            let shrink = s.shrink.and_then(|(ix, start)| {
                let elapsed = at.saturating_duration_since(start);
                (!reduced_motion && elapsed < RADAR_DOT_SHRINK_DURATION).then(|| {
                    let k = mk_theme::motion::gsap::POWER2_OUT
                        .solve(share_seconds(elapsed, RADAR_DOT_SHRINK_DURATION));
                    (
                        ix,
                        RADAR_DOT_ACTIVE_RADIUS + (RADAR_DOT_RADIUS - RADAR_DOT_ACTIVE_RADIUS) * k,
                    )
                })
            });
            if shrink.is_none() {
                s.shrink = None;
            }
            let dot_radius = match active {
                Some(_) if reduced_motion => RADAR_DOT_ACTIVE_RADIUS,
                Some(_) => match s.dot_at {
                    Some(start) => {
                        let p = share_seconds(
                            at.saturating_duration_since(start),
                            RADAR_DOT_POP_DURATION,
                        );
                        let k = mk_theme::motion::ease::POP.solve(p).clamp(0.0, 1.0);
                        RADAR_DOT_RADIUS + (RADAR_DOT_ACTIVE_RADIUS - RADAR_DOT_RADIUS) * k
                    }
                    None => RADAR_DOT_ACTIVE_RADIUS,
                },
                None => RADAR_DOT_RADIUS,
            };
            let popping = active.is_some()
                && !reduced_motion
                && s.dot_at
                    .is_some_and(|st| at.saturating_duration_since(st) < RADAR_DOT_POP_DURATION);
            let running = (!reduced_motion && (s.entered_at.is_some() || s.glide.is_some()))
                || popping
                || shrink.is_some();
            RadarFrame {
                shown,
                dot_radius,
                shrink,
                running,
            }
        });
        let RadarFrame {
            shown,
            dot_radius,
            shrink,
            running,
        } = frame;
        if running {
            kit_motion::request_frame(window);
        }

        let grid_color = Rgba {
            a: c.text.a * 0.14,
            ..c.text
        };
        let guide_color = Rgba {
            a: c.text.a * 0.45,
            ..c.text
        };
        let canvas_data = RadarCanvasData {
            axes: axes.clone(),
            series: series.clone(),
            shown: shown.clone(),
            max,
            levels,
            grid,
            active,
            dot_radius,
            shrink,
            focus_series,
            grid_color,
            guide_color,
            surface: c.surface_1,
        };
        let bounds_writer = bounds_cell.clone();
        let plot_canvas = canvas(
            move |bounds, _, _| {
                bounds_writer.set(Some(bounds));
            },
            move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
                paint_radar_canvas(bounds, &canvas_data, window);
            },
        )
        .size_full();

        // Axis names, over the canvas (`radar-chart/engine.ts:126-136`).
        let geom_r = radar_radius(
            size,
            axes.iter().map(|a| a.chars().count()).max().unwrap_or(0),
        );
        let axis_labels = axes.iter().enumerate().map(|(k, axis)| {
            let a = radar_angle(k, axes.len());
            let (x, y) = polar(size / 2.0, size / 2.0, geom_r + style::LABEL_GAP, a);
            let sin = a.sin();
            let chars = axis.chars().count();
            let active_label = active == Some(k);
            let mut el = div()
                .absolute()
                .top(px(y - 7.0))
                .h(px(14.0))
                .line_height(px(14.0))
                .text_size(px(style::LABEL_SIZE))
                .text_color(if active_label { c.text } else { c.muted })
                .when(active_label, |d| d.font_weight(FontWeight::SEMIBOLD))
                .whitespace_nowrap()
                .child(axis.clone());
            if sin.abs() < 0.2 {
                el = el.left(px(x - chars as f32 * 3.1));
            } else if sin > 0.0 {
                el = el.left(px(x));
            } else {
                el = el.right(px(size - x));
            }
            el
        });

        // The tooltip near the axis (`parts.ts:121-167`, `radar-chart/engine.ts:190-203`).
        let tip = if enabled && let Some(k) = active {
            let angle = radar_angle(k, axes.len());
            let (axis_x, axis_y) = polar(size / 2.0, size / 2.0, geom_r, angle);
            let top_point = shown
                .iter()
                .map(|list| {
                    radar_point(
                        list.get(k).copied().unwrap_or(0.0),
                        k,
                        axes.len(),
                        size / 2.0,
                        size / 2.0,
                        geom_r,
                        max,
                    )
                    .1
                })
                .fold(axis_y, f32::min);
            let rows: Vec<ChartTooltipEntry> = series
                .iter()
                .map(|s| {
                    let value = s
                        .values
                        .get(k)
                        .copied()
                        .flatten()
                        .filter(|v| v.is_finite())
                        .unwrap_or(f32::NAN);
                    ChartTooltipEntry::new(s.name.clone(), value, s.color)
                })
                .collect();
            let est_w = 200.0_f32;
            let est_h = 60.0 + rows.len() as f32 * 20.0;
            let left = if axis_x > size * 0.5 {
                (axis_x - 16.0 - est_w).clamp(4.0, (size - est_w - 4.0).max(4.0))
            } else {
                (axis_x + 16.0).min((size - est_w - 4.0).max(4.0))
            };
            let y = top_point.min(axis_y);
            let top = (y - est_h - 12.0).clamp(0.0, (size - est_h - 4.0).max(0.0));
            let mut tip = ChartTooltip::new(
                ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("tip")),
                &t,
                axes[k].clone(),
                rows,
            )
            .delta(false)
            .share(false)
            .total(false)
            .focusable(false);
            if let Some(fmt) = &format_value {
                let f = fmt.clone();
                tip = tip.format(move |v| {
                    if v.is_finite() {
                        f(v)
                    } else {
                        SharedString::new_static("—")
                    }
                });
            }
            Some(
                div()
                    .absolute()
                    .top(px(top))
                    .left(px(left))
                    .occlude()
                    .child(tip),
            )
        } else {
            None
        };

        let plot_id = ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("plot"));
        let mut plot = div()
            .id(plot_id)
            .relative()
            .flex_none()
            .w(px(size))
            .h(px(size))
            .when(enabled, |d| d.cursor_crosshair())
            .child(plot_canvas)
            .children(axis_labels)
            .children(tip);

        if enabled {
            let axes_hit = axes.clone();
            let hov_move = hovered_state.clone();
            let bounds_move = bounds_cell.clone();
            plot = plot.on_mouse_move(move |ev: &MouseMoveEvent, _, cx| {
                let Some(b) = bounds_move.get() else {
                    return;
                };
                let size_px = f32::from(b.size.width).min(f32::from(b.size.height));
                let r = radar_radius(
                    size_px,
                    axes_hit
                        .iter()
                        .map(|a| a.chars().count())
                        .max()
                        .unwrap_or(0),
                );
                let next = radar_hit(
                    f32::from(ev.position.x - b.origin.x),
                    f32::from(ev.position.y - b.origin.y),
                    f32::from(b.size.width),
                    f32::from(b.size.height),
                    r,
                    axes_hit.len(),
                    *hov_move.read(cx),
                );
                if *hov_move.read(cx) != next {
                    hov_move.update(cx, |slot, cx| {
                        *slot = next;
                        cx.notify();
                    });
                }
            });

            let hov_leave = hovered_state;
            plot = plot.on_hover(move |inside, _, cx| {
                if !*inside {
                    hov_leave.update(cx, |slot, cx| {
                        if slot.is_some() {
                            *slot = None;
                            cx.notify();
                        }
                    });
                }
            });

            let axes_click = axes.clone();
            let on_sel = self.on_select.clone();
            let sel_click = local_sel_state.clone();
            let bounds_click = bounds_cell;
            plot = plot.on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, window, cx| {
                window.prevent_default();
                let Some(b) = bounds_click.get() else {
                    return;
                };
                let size_px = f32::from(b.size.width).min(f32::from(b.size.height));
                let r = radar_radius(
                    size_px,
                    axes_click
                        .iter()
                        .map(|a| a.chars().count())
                        .max()
                        .unwrap_or(0),
                );
                let next = radar_hit(
                    f32::from(ev.position.x - b.origin.x),
                    f32::from(ev.position.y - b.origin.y),
                    f32::from(b.size.width),
                    f32::from(b.size.height),
                    r,
                    axes_click.len(),
                    None,
                );
                if let Some(cb) = &on_sel {
                    cb(next, window, cx);
                } else {
                    sel_click.update(cx, |slot, cx| {
                        *slot = next;
                        cx.notify();
                    });
                }
            });
        }

        let show_legend = self.show_legend.unwrap_or(series.len() > 1);
        let legend = (show_legend && !series.is_empty()).then(|| {
            let focus_state = focus_series_state.clone();
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap(px(6.4))
                .children(series.iter().enumerate().map(|(i, s)| {
                    let fs = focus_state.clone();
                    div()
                        .id(ElementId::NamedInteger(
                            SharedString::from(format!("{}-legend", id)),
                            i as u64,
                        ))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(7.2))
                        .px(px(11.2))
                        .py(px(3.2))
                        .border_1()
                        .border_color(c.outline_soft)
                        .rounded_full()
                        .when(enabled, |d| d.cursor_pointer())
                        .child(
                            div()
                                .flex_none()
                                .w(px(14.4))
                                .h(px(2.0))
                                .rounded(px(2.0))
                                .bg(s.color),
                        )
                        .child(
                            div()
                                .text_size(px(ty.ui_size_sm))
                                .text_color(c.text)
                                .whitespace_nowrap()
                                .child(s.name.clone()),
                        )
                        .on_hover(move |inside, _, cx| {
                            if !enabled {
                                return;
                            }
                            let next = if *inside { Some(i) } else { None };
                            fs.update(cx, |slot, cx| {
                                if *inside {
                                    *slot = next;
                                } else if *slot == Some(i) {
                                    *slot = None;
                                } else {
                                    return;
                                }
                                cx.notify();
                            });
                        })
                }))
        });

        let mut root = self
            .base
            .id(id.clone())
            .font_family(ty.ui_family)
            .gap(px(12.0))
            .when(self.disabled, |d| d.opacity(crate::DISABLED_OPACITY))
            .child(plot)
            .children(legend);

        if enabled {
            let on_sel_key = self.on_select;
            let sel_key = local_sel_state;
            let active_now = active;
            let count = axes.len();
            root = root.on_key_down(move |ev: &KeyDownEvent, window, cx| {
                let m = ev.keystroke.modifiers;
                if m.control || m.alt || m.platform || m.function {
                    return;
                }
                let next: Option<Option<usize>> = match ev.keystroke.key.as_str() {
                    "right" | "down" => Some(Some(match active_now {
                        None => 0,
                        Some(i) => (i + 1) % count,
                    })),
                    "left" | "up" => Some(Some(match active_now {
                        None => count - 1,
                        Some(i) => (i + count - 1) % count,
                    })),
                    "home" => Some(Some(0)),
                    "end" => Some(Some(count - 1)),
                    "escape" => Some(None),
                    _ => None,
                };
                if let Some(next_sel) = next {
                    cx.stop_propagation();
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

        let marked = layout_probe::mark(root, BoxKind::Region, probe_label, false);
        focus::wire(marked, focus, &id, Radius::SM, t.focus_ring())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gpui::{Context, Render, TestAppContext};
    use mk_theme::Theme;

    use std::f32::consts::PI;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{self, BoxKind};
    use crate::motion::testing::{advance, assert_idle, freeze_clock, reduced_motion_override};
    use crate::testing::{open_window, press};

    #[test]
    fn geometry_matches_the_web() {
        // radar-chart/engine.ts:48-53 / :251-252 / :247 / :184-187.
        assert_eq!(nice_max(0.0), 1.0);
        assert_eq!(nice_max(96.0), 100.0);
        assert_eq!(nice_max(100.0), 100.0);
        assert_eq!(nice_max(26.0), 50.0);
        assert_eq!(nice_max(2.2), 2.5);
        assert_eq!(RADAR_ENTER_DURATION.as_millis(), 700);
        assert_eq!(RADAR_STAGGER.as_millis(), 90);
        assert_eq!(RADAR_GLIDE_DURATION.as_millis(), 600);
        assert_eq!(RADAR_DOT_POP_DURATION.as_millis(), 300);
        assert_eq!((RADAR_DOT_RADIUS, RADAR_DOT_ACTIVE_RADIUS), (3.0, 5.0));
        assert_eq!(RADAR_DIM_OPACITY, 0.2);
    }

    #[test]
    fn radar_vertices_sit_on_the_axes() {
        let (cx, cy, r, max) = (150.0, 150.0, 100.0, 100.0);
        // Axis 0 is straight up.
        let (x, y) = radar_point(100.0, 0, 4, cx, cy, r, max);
        assert!((x - 150.0).abs() < 1e-4 && (y - 50.0).abs() < 1e-4);
        // Axis 1 of 4 is to the right.
        let (x, y) = radar_point(100.0, 1, 4, cx, cy, r, max);
        assert!((x - 250.0).abs() < 1e-4 && (y - 150.0).abs() < 1e-4);
        // Half the value is half the radius.
        let (x, y) = radar_point(50.0, 0, 4, cx, cy, r, max);
        assert!((x - 150.0).abs() < 1e-4 && (y - 100.0).abs() < 1e-4);
        // Values are clamped to the axis.
        let (x, y) = radar_point(400.0, 0, 4, cx, cy, r, max);
        assert!((x - 150.0).abs() < 1e-4 && (y - 50.0).abs() < 1e-4);
        assert!((radar_angle(0, 4) - 0.0).abs() < 1e-5);
        assert!((radar_angle(1, 4) - PI / 2.0).abs() < 1e-5);
    }

    #[test]
    fn hit_test_picks_the_nearest_axis() {
        // Over the top edge is axis 0; over the right is axis 1 of 4.
        assert_eq!(
            radar_hit(150.0, 10.0, 300.0, 300.0, 100.0, 4, None),
            Some(0)
        );
        assert_eq!(
            radar_hit(290.0, 150.0, 300.0, 300.0, 100.0, 4, None),
            Some(1)
        );
        // Right in the middle keeps the current selection.
        assert_eq!(
            radar_hit(150.0, 150.0, 300.0, 300.0, 100.0, 4, Some(2)),
            Some(2)
        );
    }

    struct RadarHarness {
        selected: Rc<Cell<Option<usize>>>,
        animate_from: Option<Instant>,
        grid: RadarGrid,
    }

    impl Render for RadarHarness {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let sel = self.selected.clone();
            let view = cx.entity();
            let root = div().size_full().p(px(16.0)).bg(t.colors.bg).child(
                RadarChart::new("radar-test", &t)
                    .axes([
                        "Diseño", "Rapidez", "Calidad", "Soporte", "Alcance", "Claridad",
                    ])
                    .series(vec![
                        RadarSeries::from_values(
                            "Proyecto Norte",
                            [88.0, 64.0, 92.0, 72.0, 68.0, 80.0],
                        ),
                        RadarSeries::from_values(
                            "Proyecto Sur",
                            [62.0, 90.0, 70.0, 88.0, 56.0, 64.0],
                        ),
                    ])
                    .max(100.0)
                    .size(300.0)
                    .grid(self.grid)
                    .selected(self.selected.get())
                    .animate_from(self.animate_from)
                    .on_select(move |ix, _, cx| {
                        sel.set(ix);
                        view.update(cx, |_, cx| cx.notify());
                    }),
            );
            layout_probe::mark(root, BoxKind::Region, "root", false)
        }
    }

    #[gpui::test]
    fn radar_settles_idle_and_honors_reduced_motion(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let t0 = kit_motion::now();
        let (_, vcx) = open_window(cx, move |_, _| RadarHarness {
            selected: Rc::new(Cell::new(None)),
            animate_from: Some(t0),
            grid: RadarGrid::Polygon,
        });
        // 0.7 s + 0.09 s between the two shapes.
        let probe = crate::motion::testing::FrameProbe::start();
        crate::motion::testing::render_frame(vcx);
        assert!(probe.requested() > 0, "the shapes must grow");
        advance(Duration::from_millis(850));
        assert_idle(vcx);

        let _r2 = reduced_motion_override(true);
        let t1 = kit_motion::now();
        let (_, vcx2) = open_window(cx, move |_, _| RadarHarness {
            selected: Rc::new(Cell::new(None)),
            animate_from: Some(t1),
            grid: RadarGrid::Circle,
        });
        assert_idle(vcx2);
    }

    #[gpui::test]
    fn keyboard_walks_the_axes(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let selected = Rc::new(Cell::new(None));
        let sel_ref = selected.clone();
        let (_, vcx) = open_window(cx, move |_, _| RadarHarness {
            selected: sel_ref,
            animate_from: None,
            grid: RadarGrid::Polygon,
        });

        press(vcx, "tab right");
        assert_eq!(selected.get(), Some(0));
        press(vcx, "right");
        assert_eq!(selected.get(), Some(1));
        press(vcx, "end");
        assert_eq!(selected.get(), Some(5));
        press(vcx, "right");
        assert_eq!(selected.get(), Some(0));
        press(vcx, "left");
        assert_eq!(selected.get(), Some(5));
        press(vcx, "home");
        assert_eq!(selected.get(), Some(0));
        press(vcx, "escape");
        assert_eq!(selected.get(), None);

        // The growth and the point pop land; nothing asks for frames at rest.
        advance(Duration::from_millis(1000));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn radar_passes_layout_audit(cx: &mut TestAppContext) {
        let (_, vcx) = open_window(cx, |_, _| RadarHarness {
            selected: Rc::new(Cell::new(None)),
            animate_from: None,
            grid: RadarGrid::Polygon,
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
}
