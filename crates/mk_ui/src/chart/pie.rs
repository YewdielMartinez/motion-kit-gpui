//! `PieChart`: parts of a whole as a donut (default) or a pie, in the chart family (colour slots,
//! outlined legend, keyboard selection). Web `pie-chart` (`components/pie-chart/engine.ts`,
//! `pie-chart.css`).
//!
//! Look: slices parted by the surface (`stroke: surface 1`, `pie-chart.css:23-25`); the chosen one
//! slides out along its middle (`PULL = 7`, `engine.ts:48`, `:157-158`) while the others dim to 40 %
//! (`pie-chart.css:31-33`). A donut (hole `0.62`, `engine.ts:76`) names the chosen slice or the
//! total in its middle (`engine.ts:132-145`); a pie (hole `0`) uses the tooltip instead
//! (`engine.ts:163-168`).
//!
//! Motion: the first appearance sweeps the slices in clockwise from 12 o'clock for 900 ms
//! `SIGNATURE` while the middle total rolls up (`engine.ts:218-228`); new data glides each slice
//! from its old angles for 600 ms `SWATCH` (`engine.ts:206-217`); the chosen slice slides out over
//! 450 ms `SWATCH` (`pie-chart.css:26-28`). Reduced motion shows every final state at once and
//! nothing asks for frames at rest.
//!
//! ```ignore
//! PieChart::new("sales-pie", &theme)
//!     .data(vec![
//!         PieSlice::new("Tienda", 420.0),
//!         PieSlice::new("En línea", 310.0),
//!     ])
//!     .donut(0.62)
//!     .selected(selected)
//!     .on_select(|ix, _, cx| { /* update selected */ })
//! ```

use std::cell::Cell;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Div, ElementId, FontWeight, Hsla, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement, Path, PathBuilder, Pixels, RenderOnce,
    SharedString, StyleRefinement, Styled, Window, canvas, div, point, prelude::*, px,
};
use mk_theme::{Radius, Rgba, Theme};

use super::{FormatFn, chart_series_color, format_value_with};
use crate::chart_tooltip::{ChartTooltip, ChartTooltipEntry};
use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::motion as kit_motion;

/// The chosen slice's pull, in px (`PULL`, `engine.ts:48`).
const PULL: f32 = 7.0;
/// The first appearance's sweep (`duration: 0.9`, `engine.ts:223`).
pub const PIE_ENTER_DURATION: Duration = Duration::from_millis(900);
/// New data glides each slice (`duration: 0.6`, `engine.ts:210`).
pub const PIE_GLIDE_DURATION: Duration = Duration::from_millis(600);
/// The chosen slice slides out (`transition: transform 0.45s`, `pie-chart.css:26-28`).
pub const PIE_PULL_DURATION: Duration = Duration::from_millis(450);
/// The middle total rolls (`rollDigits(..., 0.35)`, `engine.ts:140`).
pub const PIE_CENTER_ROLL_DURATION: Duration = Duration::from_millis(350);
/// Opacity of the slices outside the selection (`opacity: 0.4`, `pie-chart.css:31-33`).
pub const PIE_DIM_OPACITY: f32 = 0.4;
/// Default hole as a share of the radius (`0.62`, `engine.ts:76`).
pub const PIE_DEFAULT_DONUT: f32 = 0.62;
/// Default degrees of surface between slices (`gap`, `engine.ts:81`).
pub const PIE_DEFAULT_GAP: f32 = 1.5;

const CENTER_CAPTION_SIZE: f32 = 13.0;

type SelectFn = Rc<dyn Fn(Option<usize>, &mut Window, &mut App) + 'static>;

/// One slice of a [`PieChart`].
#[derive(Clone, Debug, PartialEq)]
pub struct PieSlice {
    pub label: SharedString,
    pub value: f32,
    pub color: Option<Rgba>,
}

impl PieSlice {
    pub fn new(label: impl Into<SharedString>, value: f32) -> Self {
        Self {
            label: label.into(),
            value,
            color: None,
        }
    }

    pub fn color(mut self, color: Rgba) -> Self {
        self.color = Some(color);
        self
    }
}

#[derive(Clone)]
struct ResolvedSlice {
    label: SharedString,
    value: f32,
    color: Rgba,
}

/// Interactive pie / donut chart with an animated sweep, a pull-out selection, a centred total or
/// slice name, an outlined legend, and an optional integrated [`ChartTooltip`].
#[derive(IntoElement)]
pub struct PieChart {
    base: Div,
    id: ElementId,
    theme: Theme,
    data: Vec<PieSlice>,
    donut: Option<f32>,
    gap: Option<f32>,
    size: Option<f32>,
    label: SharedString,
    total_label: SharedString,
    show_legend: Option<bool>,
    empty_label: SharedString,
    selected: Option<usize>,
    animate_from: Option<Instant>,
    format_value: Option<FormatFn>,
    focusable: bool,
    disabled: bool,
    on_select: Option<SelectFn>,
}

impl PieChart {
    pub fn new(id: impl Into<ElementId>, theme: &Theme) -> Self {
        Self {
            base: div().flex().flex_col().items_center().w_full().min_w_0(),
            id: id.into(),
            theme: *theme,
            data: Vec::new(),
            donut: None,
            gap: None,
            size: None,
            label: SharedString::default(),
            total_label: SharedString::new_static("Total"),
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

    pub fn data(mut self, data: Vec<PieSlice>) -> Self {
        self.data = data;
        self
    }

    /// Hole size as a share of the radius: `0` is a pie (`pie-chart/engine.ts:76`).
    pub fn donut(mut self, share: f32) -> Self {
        self.donut = Some(share);
        self
    }

    /// Degrees of surface between slices (`pie-chart/engine.ts:81`).
    pub fn gap(mut self, degrees: f32) -> Self {
        self.gap = Some(degrees);
        self
    }

    /// Diameter in px (default 240, `pie-chart/engine.ts:100`).
    pub fn size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }

    /// Accessible name (the web canvas title); also names the layout probe.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    /// The donut's middle when nothing is chosen (default `Total`, `engine.ts:137`).
    pub fn total_label(mut self, label: impl Into<SharedString>) -> Self {
        self.total_label = label.into();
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

impl Styled for PieChart {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

/// A point on a circle: angle `0` is 12 o'clock, clockwise (`parts.ts:29`).
fn polar(cx: f32, cy: f32, r: f32, angle: f32) -> (f32, f32) {
    (cx + r * angle.sin(), cy - r * angle.cos())
}

/// The hole share clamped to `0..=0.9` (`pie-chart/engine.ts:76`).
pub fn pie_donut(donut: Option<f32>) -> f32 {
    match donut {
        Some(v) if v.is_finite() => v.clamp(0.0, 0.9),
        _ => PIE_DEFAULT_DONUT,
    }
}

/// Each slice's `(a0, a1)` angles (radians, clockwise from 12 o'clock) for `values`, taking `gap`
/// degrees from both sides of every boundary (`anglesOf`, `pie-chart/engine.ts:79-90`).
pub fn slice_angles(values: &[f32], gap_degrees: f32) -> Vec<(f32, f32)> {
    let sum: f32 = values.iter().copied().filter(|v| *v > 0.0).sum();
    if !sum.is_finite() || sum <= 0.0 {
        return vec![(0.0, 0.0); values.len()];
    }
    let positive = values.iter().filter(|v| **v > 0.0).count();
    let pad = if positive > 1 {
        gap_degrees * PI / 180.0
    } else {
        0.0
    };
    let mut at = 0.0_f32;
    values
        .iter()
        .map(|value| {
            let sweep = (value / sum) * TAU;
            let a0 = at + (pad / 2.0).min(sweep / 4.0);
            let a1 = at + sweep - (pad / 2.0).min(sweep / 4.0);
            at += sweep;
            (a0, a0.max(a1))
        })
        .collect()
}

/// The pull-out offset for a slice whose middle is `mid` (`engine.ts:157-158`).
fn pull_offset(outer: f32, mid: f32) -> (f32, f32) {
    let dist = PULL.min(outer * 0.06);
    (dist * mid.sin(), -dist * mid.cos())
}

#[allow(clippy::too_many_arguments)]
fn pie_hit(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    donut: f32,
    angles: &[(f32, f32)],
) -> Option<usize> {
    let size = width.min(height);
    let cx = width / 2.0;
    let cy = height / 2.0;
    let outer = (size / 2.0 - PULL - 2.0).max(1.0);
    let inner = (outer * donut).max(0.0);
    let dx = x - cx;
    let dy = y - cy;
    let r = (dx * dx + dy * dy).sqrt();
    if r > outer + 1.0 || r < (inner - 1.0).max(0.0) {
        return None;
    }
    let mut a = dx.atan2(-dy);
    if a < 0.0 {
        a += TAU;
    }
    if let Some(ix) = angles
        .iter()
        .position(|&(a0, a1)| a >= a0 - 1e-4 && a <= a1 + 1e-4)
    {
        return Some(ix);
    }
    // In a gap: no slice is under the pointer (the web hit-tests the paths).
    None
}

/// One frame of the pie's motion: the drawn angles, the middle roll and the pull factor.
struct PieFrame {
    angles: Vec<(f32, f32)>,
    center_progress: f32,
    pull: f32,
    running: bool,
}

struct PieGlide {
    from: Vec<(f32, f32)>,
    started: Instant,
}

struct PieMotion {
    entered_at: Option<Instant>,
    last_animate_from: Option<Instant>,
    values: Vec<f32>,
    shown: Vec<(f32, f32)>,
    glide: Option<PieGlide>,
    active: Option<usize>,
    pull_at: Option<Instant>,
}

impl PieMotion {
    fn new(
        values: &[f32],
        shown: &[(f32, f32)],
        entered_at: Option<Instant>,
        animate_from: Option<Instant>,
        active: Option<usize>,
    ) -> Self {
        Self {
            entered_at,
            last_animate_from: animate_from,
            values: values.to_vec(),
            shown: shown.to_vec(),
            glide: None,
            active,
            pull_at: None,
        }
    }
}

fn share_seconds(elapsed: Duration, total: Duration) -> f32 {
    if total.is_zero() {
        return 1.0;
    }
    (elapsed.as_secs_f32() / total.as_secs_f32()).clamp(0.0, 1.0)
}

fn sector_points(cx: f32, cy: f32, outer: f32, inner: f32, a0: f32, a1: f32) -> Vec<(f32, f32)> {
    let sweep = a1 - a0;
    let steps = ((sweep / TAU) * 96.0).ceil().max(8.0) as usize;
    let mut points = Vec::with_capacity(steps + 4);
    if inner <= 0.0 {
        points.push((cx, cy));
        for i in 0..=steps {
            let a = a0 + sweep * (i as f32 / steps as f32);
            points.push(polar(cx, cy, outer, a));
        }
    } else {
        for i in 0..=steps {
            let a = a0 + sweep * (i as f32 / steps as f32);
            points.push(polar(cx, cy, outer, a));
        }
        for i in (0..=steps).rev() {
            let a = a0 + sweep * (i as f32 / steps as f32);
            points.push(polar(cx, cy, inner, a));
        }
    }
    points
}

fn polygon(points: &[(f32, f32)], stroke: bool) -> Option<Path<Pixels>> {
    if points.len() < 2 {
        return None;
    }
    let mut builder = if stroke {
        PathBuilder::stroke(px(1.0))
    } else {
        PathBuilder::fill()
    };
    builder.move_to(point(px(points[0].0), px(points[0].1)));
    for &(x, y) in &points[1..] {
        builder.line_to(point(px(x), px(y)));
    }
    builder.close();
    builder.build().ok()
}

#[allow(clippy::too_many_arguments)]
fn paint_sector(
    window: &mut Window,
    cx: f32,
    cy: f32,
    outer: f32,
    inner: f32,
    a0: f32,
    a1: f32,
    fill: Rgba,
    surface: Rgba,
) {
    if a1 - a0 <= 1e-4 || outer <= 0.5 {
        return;
    }
    let points = sector_points(cx, cy, outer, inner, a0, a1);
    if let Some(path) = polygon(&points, false) {
        window.paint_path(path, Hsla::from(fill));
    }
    if let Some(path) = polygon(&points, true) {
        window.paint_path(path, Hsla::from(surface));
    }
}

/// Everything the pie canvas needs for one frame.
struct PieCanvasData {
    angles: Vec<(f32, f32)>,
    colors: Vec<Rgba>,
    donut: f32,
    active: Option<usize>,
    pull: f32,
    surface: Rgba,
}

fn paint_pie_canvas(bounds: Bounds<Pixels>, data: &PieCanvasData, window: &mut Window) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w <= 4.0 || h <= 4.0 || data.angles.is_empty() {
        return;
    }
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let size = w.min(h);
    let cx = ox + w / 2.0;
    let cy = oy + h / 2.0;
    let outer = (size / 2.0 - PULL - 2.0).max(1.0);
    let inner = (outer * data.donut).max(0.0);

    for (i, &(a0, a1)) in data.angles.iter().enumerate() {
        let Some(color) = data.colors.get(i).copied() else {
            continue;
        };
        let chosen = data.active == Some(i);
        let (dx, dy) = if chosen {
            let mid = (a0 + a1) * 0.5;
            let (px_off, py_off) = pull_offset(outer, mid);
            (px_off * data.pull, py_off * data.pull)
        } else {
            (0.0, 0.0)
        };
        let dimmed = data.active.is_some() && !chosen;
        let fill = Rgba {
            a: if dimmed {
                color.a * PIE_DIM_OPACITY
            } else {
                color.a
            },
            ..color
        };
        paint_sector(
            window,
            cx + dx,
            cy + dy,
            outer,
            inner,
            a0,
            a1,
            fill,
            data.surface,
        );
    }
}

impl RenderOnce for PieChart {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = self.theme;
        let c = t.colors;
        let ty = t.typography;
        let id = self.id.clone();
        let enabled = !self.disabled;
        let at = kit_motion::now();
        let reduced = kit_motion::reduced_motion();

        let filtered: Vec<&PieSlice> = self
            .data
            .iter()
            .filter(|s| s.value.is_finite() && s.value > 0.0)
            .collect();
        let total_slices = filtered.len().max(2);
        let slices: Vec<ResolvedSlice> = filtered
            .iter()
            .enumerate()
            .map(|(i, s)| ResolvedSlice {
                label: s.label.clone(),
                value: s.value,
                color: s
                    .color
                    .unwrap_or_else(|| chart_series_color(&t, i, total_slices)),
            })
            .collect();
        let total: f32 = slices.iter().map(|s| s.value).sum();
        let values: Vec<f32> = slices.iter().map(|s| s.value).collect();

        let size = self.size.unwrap_or(240.0).max(120.0);
        let donut = pie_donut(self.donut);
        let gap = self.gap.unwrap_or(PIE_DEFAULT_GAP);
        let target_angles = slice_angles(&values, gap);
        let format_value = self.format_value.clone();
        let probe_label = if self.label.is_empty() {
            id.to_string()
        } else {
            self.label.to_string()
        };

        let focus = (enabled && self.focusable).then(|| focus::handle(window, cx, &id));

        if slices.is_empty() {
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
        let effective_selected = if self.on_select.is_some() {
            self.selected
        } else {
            self.selected.or(local_sel)
        };
        let active = effective_selected
            .or(cur_hover)
            .filter(|&ix| ix < slices.len());

        let animate_from = self.animate_from;
        let motion_entity = window.use_keyed_state(
            ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("motion")),
            cx,
            |_, _| {
                let entered = (!reduced).then(|| animate_from.unwrap_or(at));
                PieMotion::new(&values, &target_angles, entered, animate_from, active)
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
            let changed = s.values != values;
            if changed {
                let comparable = !reduced_motion
                    && s.values.len() == values.len()
                    && s.shown.len() == values.len()
                    && !s.values.is_empty();
                if comparable {
                    s.entered_at = None;
                    s.glide = Some(PieGlide {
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
                s.values = values.clone();
            }

            let mut center_progress = 1.0;
            let angles = if let Some(start) = s.entered_at {
                let elapsed = at.saturating_duration_since(start);
                if !reduced_motion && elapsed < PIE_ENTER_DURATION {
                    let k = ease_signature(share_seconds(elapsed, PIE_ENTER_DURATION));
                    center_progress = share_seconds(elapsed, PIE_CENTER_ROLL_DURATION);
                    target_angles
                        .iter()
                        .map(|&(a0, a1)| (a0 * k, a1 * k))
                        .collect()
                } else {
                    s.entered_at = None;
                    target_angles.clone()
                }
            } else if let Some(g) = &s.glide {
                if reduced_motion {
                    s.glide = None;
                    target_angles.clone()
                } else {
                    let p =
                        share_seconds(at.saturating_duration_since(g.started), PIE_GLIDE_DURATION);
                    if p < 1.0 {
                        let k = ease_swatch(p);
                        target_angles
                            .iter()
                            .enumerate()
                            .map(|(i, &(a0, a1))| {
                                let (f0, f1) = g.from.get(i).copied().unwrap_or((0.0, 0.0));
                                (f0 + (a0 - f0) * k, f1 + (a1 - f1) * k)
                            })
                            .collect()
                    } else {
                        s.glide = None;
                        target_angles.clone()
                    }
                }
            } else {
                target_angles.clone()
            };
            s.shown = angles.clone();

            if s.active != active {
                s.active = active;
                s.pull_at = (active.is_some() && !reduced_motion).then_some(at);
            }
            let pull = match active {
                Some(_) if reduced_motion => 1.0,
                Some(_) => match s.pull_at {
                    Some(start) => {
                        let p =
                            share_seconds(at.saturating_duration_since(start), PIE_PULL_DURATION);
                        ease_swatch(p).clamp(0.0, 1.5)
                    }
                    None => 1.0,
                },
                None => 0.0,
            };
            let pulling = active.is_some()
                && !reduced_motion
                && s.pull_at
                    .is_some_and(|st| at.saturating_duration_since(st) < PIE_PULL_DURATION);

            let running =
                (!reduced_motion && (s.entered_at.is_some() || s.glide.is_some())) || pulling;
            PieFrame {
                angles,
                center_progress,
                pull,
                running,
            }
        });

        let PieFrame {
            angles,
            center_progress,
            pull,
            running,
        } = frame;
        if running {
            kit_motion::request_frame(window);
        }
        let colors: Vec<Rgba> = slices.iter().map(|s| s.color).collect();
        let canvas_data = PieCanvasData {
            angles: angles.clone(),
            colors,
            donut,
            active,
            pull,
            surface: c.surface_1,
        };
        let bounds_writer = bounds_cell.clone();
        let plot_canvas = canvas(
            move |bounds, _, _| {
                bounds_writer.set(Some(bounds));
            },
            move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
                paint_pie_canvas(bounds, &canvas_data, window);
            },
        )
        .size_full();

        let center_visible = donut >= 0.35;
        let center_value = active
            .and_then(|ix| slices.get(ix).map(|s| s.value))
            .unwrap_or(total)
            * center_progress.clamp(0.0, 1.0);
        let center_caption = match active.and_then(|ix| slices.get(ix)) {
            Some(slice) => {
                let pct = if total > 0.0 {
                    slice.value / total * 100.0
                } else {
                    0.0
                };
                SharedString::from(format!("{} · {pct:.1}%", slice.label))
            }
            None => self.total_label.clone(),
        };
        let font_size = (size * 0.11).clamp(17.6, 32.0);
        let center_id = ElementId::NamedChild(
            Box::new(id.clone()),
            SharedString::new_static("center-plot"),
        );
        let center_selector = format!("{id}-center");
        let center_el = center_visible.then(|| {
            div()
                .id(center_id)
                .debug_selector(move || center_selector)
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(2.4))
                .child(
                    div()
                        .text_size(px(font_size))
                        .line_height(px(font_size * 1.1))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c.text)
                        .child(format_value_with(&format_value, center_value)),
                )
                .child(
                    div()
                        .max_w(px(size * 0.5))
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(CENTER_CAPTION_SIZE))
                        .text_color(c.muted)
                        .child(center_caption),
                )
        });

        // The tooltip speaks for a pie (a donut's middle already does, `engine.ts:163-168`).
        let tip = if enabled
            && !center_visible
            && let Some(ix) = active
        {
            let slice = &slices[ix];
            let pct = if total > 0.0 {
                slice.value / total * 100.0
            } else {
                0.0
            };
            let entry = ChartTooltipEntry::new(format!("{pct:.1}%"), slice.value, slice.color);
            let (x, y) = {
                let (a0, a1) = angles.get(ix).copied().unwrap_or((0.0, 0.0));
                let mid = (a0 + a1) * 0.5;
                let outer = (size / 2.0 - PULL - 2.0).max(1.0);
                polar(size / 2.0, size / 2.0, outer * 0.7, mid)
            };
            let est_w = 200.0_f32;
            let est_h = 78.0_f32;
            let left = if x > size * 0.5 {
                (x - 16.0 - est_w).clamp(4.0, (size - est_w - 4.0).max(4.0))
            } else {
                (x + 16.0).min((size - est_w - 4.0).max(4.0))
            };
            let top = (y - est_h - 12.0).clamp(0.0, (size - est_h - 4.0).max(0.0));
            let mut tip = ChartTooltip::new(
                ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("tip")),
                &t,
                slice.label.clone(),
                vec![entry],
            )
            .delta(false)
            .share(false)
            .total(false)
            .focusable(false);
            if let Some(fmt) = &format_value {
                let f = fmt.clone();
                tip = tip.format(move |v| f(v));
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
        let plot_selector = format!("{id}-plot");
        let mut plot = div()
            .id(plot_id)
            .debug_selector(move || plot_selector)
            .relative()
            .flex_none()
            .w(px(size))
            .h(px(size))
            .when(enabled, |d| d.cursor_pointer())
            .child(plot_canvas)
            .children(center_el)
            .children(tip);

        if enabled {
            let hit_angles = target_angles.clone();
            let hov_move = hovered_state.clone();
            let bounds_move = bounds_cell.clone();
            plot = plot.on_mouse_move(move |ev: &MouseMoveEvent, _, cx| {
                let Some(b) = bounds_move.get() else {
                    return;
                };
                let next = pie_hit(
                    f32::from(ev.position.x - b.origin.x),
                    f32::from(ev.position.y - b.origin.y),
                    f32::from(b.size.width),
                    f32::from(b.size.height),
                    donut,
                    &hit_angles,
                );
                if *hov_move.read(cx) != next {
                    hov_move.update(cx, |slot, cx| {
                        *slot = next;
                        cx.notify();
                    });
                }
            });

            let hov_leave = hovered_state.clone();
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

            let hit_click = target_angles.clone();
            let on_sel = self.on_select.clone();
            let sel_click = local_sel_state.clone();
            let bounds_click = bounds_cell;
            plot = plot.on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, window, cx| {
                window.prevent_default();
                let Some(b) = bounds_click.get() else {
                    return;
                };
                let next = pie_hit(
                    f32::from(ev.position.x - b.origin.x),
                    f32::from(ev.position.y - b.origin.y),
                    f32::from(b.size.width),
                    f32::from(b.size.height),
                    donut,
                    &hit_click,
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

        let show_legend = self.show_legend.unwrap_or(true);
        let legend = (show_legend && !slices.is_empty()).then(|| {
            let hovered = hovered_state.clone();
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap(px(6.4))
                .children(slices.iter().enumerate().map(|(i, slice)| {
                    let dimmed = active.is_some() && active != Some(i);
                    let hov = hovered.clone();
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
                        .when(dimmed, |d| d.opacity(0.45))
                        .when(enabled, |d| d.cursor_pointer())
                        .child(
                            div()
                                .flex_none()
                                .w(px(11.2))
                                .h(px(11.2))
                                .rounded(px(3.0))
                                .bg(slice.color),
                        )
                        .child(
                            div()
                                .text_size(px(ty.ui_size_sm))
                                .text_color(c.text)
                                .whitespace_nowrap()
                                .child(slice.label.clone()),
                        )
                        .on_hover(move |inside, _, cx| {
                            if !enabled {
                                return;
                            }
                            let next = if *inside { Some(i) } else { None };
                            hov.update(cx, |slot, cx| {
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
            let count = slices.len();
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

fn ease_signature(t: f32) -> f32 {
    mk_theme::motion::ease::SIGNATURE.solve(t.clamp(0.0, 1.0))
}

fn ease_swatch(t: f32) -> f32 {
    mk_theme::motion::ease::SWATCH.solve(t.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gpui::{Context, Render, TestAppContext};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{self, BoxKind};
    use crate::motion::testing::{advance, assert_idle, freeze_clock, reduced_motion_override};
    use crate::testing::{bounds_of, open_window, press};

    #[test]
    fn geometry_matches_the_web() {
        // engine.ts:48, :76, :81.
        assert_eq!(PULL, 7.0);
        assert_eq!(PIE_DEFAULT_DONUT, 0.62);
        assert_eq!(PIE_DEFAULT_GAP, 1.5);
        assert_eq!(pie_donut(None), 0.62);
        assert_eq!(pie_donut(Some(0.0)), 0.0);
        assert_eq!(pie_donut(Some(2.0)), 0.9);
        assert_eq!(pie_donut(Some(f32::NAN)), 0.62);

        // engine.ts:223 / :210 / :140 / pie-chart.css:26-28.
        assert_eq!(PIE_ENTER_DURATION.as_millis(), 900);
        assert_eq!(PIE_GLIDE_DURATION.as_millis(), 600);
        assert_eq!(PIE_CENTER_ROLL_DURATION.as_millis(), 350);
        assert_eq!(PIE_PULL_DURATION.as_millis(), 450);
        assert_eq!(PIE_DIM_OPACITY, 0.4);
    }

    #[test]
    fn slice_angles_split_the_full_turn_with_gaps() {
        let a = slice_angles(&[1.0, 1.0], 0.0);
        assert_eq!(a.len(), 2);
        assert!((a[0].0 - 0.0).abs() < 1e-5);
        assert!((a[0].1 - PI).abs() < 1e-5);
        assert!((a[1].0 - PI).abs() < 1e-5);
        assert!((a[1].1 - TAU).abs() < 1e-5);

        // A gap is taken from both sides of each boundary.
        let g = slice_angles(&[1.0, 1.0, 2.0], 4.0);
        let pad = 4.0_f32.to_radians();
        let sweep0 = PI / 2.0;
        assert!((g[0].0 - pad / 2.0).abs() < 1e-5);
        assert!((g[0].1 - (sweep0 - pad / 2.0)).abs() < 1e-5);
        // Four parts of the turn, counting the gaps at each boundary.
        let sum: f32 = g.iter().map(|(a0, a1)| a1 - a0).sum();
        assert!((sum - (TAU - 3.0 * pad)).abs() < 1e-4);
    }

    #[test]
    fn pull_offset_follows_the_middle_angle() {
        let (x, y) = pull_offset(200.0, 0.0);
        assert!(x.abs() < 1e-4 && y < 0.0);
        let (x, y) = pull_offset(200.0, PI);
        assert!(x.abs() < 1e-4 && y > 0.0);
        // Capped by 6 % of the outer radius.
        let (x, y) = pull_offset(10.0, PI / 2.0);
        assert!((x - 7.0_f32.min(0.6)).abs() < 1e-4 && y.abs() < 1e-4);
    }

    #[test]
    fn hit_test_finds_the_slice_around_the_ring() {
        let angles = slice_angles(&[1.0, 1.0, 1.0, 1.0], 0.0);
        // Right of the middle is slice 1 (angles clockwise from 12).
        assert_eq!(pie_hit(180.0, 120.0, 200.0, 200.0, 0.0, &angles), Some(1));
        // Bottom-right is slice 2.
        assert_eq!(pie_hit(80.0, 180.0, 200.0, 200.0, 0.0, &angles), Some(2));
        // The middle of a donut is not a slice.
        assert_eq!(pie_hit(100.0, 100.0, 200.0, 200.0, 0.6, &angles), None);
    }

    struct PieHarness {
        selected: Rc<Cell<Option<usize>>>,
        animate_from: Option<Instant>,
        donut: f32,
    }

    impl Render for PieHarness {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let sel = self.selected.clone();
            let view = cx.entity();
            let root = div().size_full().p(px(16.0)).bg(t.colors.bg).child(
                PieChart::new("pie-test", &t)
                    .data(vec![
                        PieSlice::new("Tienda", 480.0),
                        PieSlice::new("En línea", 320.0),
                        PieSlice::new("Mayoreo", 180.0),
                    ])
                    .donut(self.donut)
                    .size(260.0)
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
    fn pie_settles_idle_and_honors_reduced_motion(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let t0 = kit_motion::now();
        let (_, vcx) = open_window(cx, move |_, _| PieHarness {
            selected: Rc::new(Cell::new(None)),
            animate_from: Some(t0),
            donut: 0.62,
        });
        let probe = crate::motion::testing::FrameProbe::start();
        crate::motion::testing::render_frame(vcx);
        assert!(probe.requested() > 0, "the sweep must animate");
        advance(Duration::from_millis(950));
        assert_idle(vcx);

        let _r2 = reduced_motion_override(true);
        let t1 = kit_motion::now();
        let (_, vcx2) = open_window(cx, move |_, _| PieHarness {
            selected: Rc::new(Cell::new(None)),
            animate_from: Some(t1),
            donut: 0.62,
        });
        assert_idle(vcx2);
    }

    #[gpui::test]
    fn keyboard_walks_the_slices(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let selected = Rc::new(Cell::new(None));
        let sel_ref = selected.clone();
        let (_, vcx) = open_window(cx, move |_, _| PieHarness {
            selected: sel_ref,
            animate_from: None,
            donut: 0.62,
        });

        press(vcx, "tab right");
        assert_eq!(selected.get(), Some(0));
        press(vcx, "right");
        assert_eq!(selected.get(), Some(1));
        press(vcx, "end");
        assert_eq!(selected.get(), Some(2));
        press(vcx, "right");
        assert_eq!(selected.get(), Some(0), "Right wraps around");
        press(vcx, "left");
        assert_eq!(selected.get(), Some(2), "Left wraps around");
        press(vcx, "home");
        assert_eq!(selected.get(), Some(0));
        press(vcx, "escape");
        assert_eq!(selected.get(), None);

        // The sweep and the pull-out land; nothing asks for frames at rest.
        advance(Duration::from_millis(1200));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn pie_passes_layout_audit(cx: &mut TestAppContext) {
        let (_, vcx) = open_window(cx, |_, _| PieHarness {
            selected: Rc::new(Cell::new(None)),
            animate_from: None,
            donut: 0.62,
        });
        for width in [360.0_f32, 720.0] {
            let frame = measure(vcx, width, 420.0);
            let mut bad = Vec::new();
            let at = |msg: &str| format!("width {width}: {msg}");
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "root", &[], &mut bad);
            assert!(bad.is_empty(), "layout audit failed: {bad:#?}");
        }
    }

    #[gpui::test]
    fn donut_center_sits_in_the_hole(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (_, vcx) = open_window(cx, |_, _| PieHarness {
            selected: Rc::new(Cell::new(None)),
            animate_from: None,
            donut: 0.62,
        });
        let plot = bounds_of(vcx, "pie-test-plot").expect("plot bounds");
        let center = bounds_of(vcx, "pie-test-center").expect("center bounds");
        assert!((f32::from(center.center().x) - f32::from(plot.center().x)).abs() < 2.0);
        assert!((f32::from(center.center().y) - f32::from(plot.center().y)).abs() < 2.0);
    }
}
