//! `Chart`: canvas chart supporting `Line`, `Area` (including `lower_values` range bands), `Bar`,
//! `StackedBar`, and `Composed` multi-series with `None` gaps, zero-based nice domains, hover /
//! click / keyboard selection, and an optional integrated
//! [`ChartTooltip`](crate::chart_tooltip::ChartTooltip) (web `mk-chart`, `chart/engine.ts`).
//!
//! Look: lines `2.5 px` (first series) / `2 px`, columns at 62 % of their slot (at most 24 px,
//! radius 3 at the data end), points ringed in the surface (`2.5 px`), the last value of the first
//! line as a ringed point and a pill just right of the plot; the selection is a dotted guide with
//! a marker per series on lines, a soft band with the other columns dimmed to 35 % on bars.
//!
//! Motion ([`motion`](self) submodule, `engine.ts:769-822`): the first appearance plays by
//! itself (lines wipe in from the left in 700 ms `WIPE`, then the end pill slides in; columns grow
//! 700 ms `SWATCH` each, `min(45 ms, 220 ms / (n - 1))` apart). New data glides 600 ms
//! (`SWATCH` on bars, `power3.out` on lines) from what is drawn; another kind or shape replays the
//! entrance. A newly selected point's markers pop `r 0 -> 5` in 300 ms `POP`. Reduced motion
//! shows every final state at once; nothing asks for frames at rest.
//!
//! ```ignore
//! Chart::new("sales-chart", &theme)
//!     .kind(ChartKind::Line)
//!     .labels(["Ene", "Feb", "Mar", "Abr"])
//!     .series(vec![ChartSeries::from_values("Ingresos", [120.0, 150.0, 140.0, 185.0])])
//!     .selected(selected)
//!     .on_select(|ix, _, cx| { /* update selected */ })
//! ```

mod motion;
mod paint;
mod pie;
mod radar;
mod scale;

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Div, ElementId, FontWeight, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, RenderOnce, SharedString,
    StyleRefinement, Styled, Window, canvas, div, prelude::*, px, relative,
};
use mk_theme::{Mode, Radius, Rgba, Theme, rgb};

use self::motion::{
    ChartMotionState, DATA_GLIDE_DURATION, Glide, MARKER_POP_DURATION, MARKER_RADIUS,
    SeriesSnapshot, blend_domain, blend_opt_values, end_pill_at, entrance_total, glide_ease,
    line_wipe_at, marker_radius_at,
};
use self::paint::{
    ChartCanvasData, Entrance, PLOT_PAD_BOTTOM, PLOT_PAD_TOP, PLOT_PAD_X, ResolvedSeries,
    paint_chart_canvas,
};
use self::scale::finite_val;
use crate::chart_tooltip::{ChartTooltip, ChartTooltipEntry, default_format_value};
use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::motion as kit_motion;

pub use self::motion::CHART_ENTER_DURATION;
pub use self::pie::{PieChart, PieSlice};
pub use self::radar::{RadarChart, RadarGrid, RadarSeries};
pub use self::scale::{
    ChartDomain, compute_chart_domain, contiguous_runs, nearest_point_index, value_to_y, x_of_index,
};

/// `--mk-chart-1..8` light (`chart.css:7-14`). Kept here until `scripts/gen-themes.mjs` emits them.
const LIGHT_SLOTS: [u32; 8] = [
    0x2a78d6, 0xeb6834, 0x1baf7a, 0xeda100, 0xe87ba4, 0x008300, 0x6250d6, 0xe34948,
];

/// `--mk-chart-1..8` dark (`chart.css:29-36`).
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
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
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

        let kind = self.kind;
        let bars = matches!(kind, ChartKind::Bar | ChartKind::StackedBar);
        let slot_centered = bars
            || (kind == ChartKind::Composed
                && self
                    .series
                    .iter()
                    .any(|s| effective_series_kind(kind, s) == ChartKind::Bar));
        let domain = compute_chart_domain(kind, &self.series, point_count);

        // Interactive hover / uncontrolled selection / tooltip pin state.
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

        // Motion: first appearance, data glide, marker pop (`chart/motion.rs`).
        let at = kit_motion::now();
        let reduced = kit_motion::reduced_motion();
        let animate_from = self.animate_from;
        let grow = self.duration;
        let entrance_len = entrance_total(bars, point_count, grow);
        let motion_entity = window.use_keyed_state(
            ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("motion")),
            cx,
            |_, _| {
                // The web plays the entrance on the first appearance (`engine.ts:791`).
                let entered = (!reduced).then(|| animate_from.unwrap_or(at));
                ChartMotionState::new(
                    kind,
                    &self.series,
                    &domain,
                    entered,
                    animate_from,
                    active_ix,
                )
            },
        );
        let series_in = &self.series;
        let (entrance, glide, marker_radius) = motion_entity.update(cx, |s, _| {
            if s.last_animate_from != animate_from {
                s.last_animate_from = animate_from;
                if let Some(start) = animate_from {
                    s.entered_at = (!reduced).then_some(start);
                    s.glide = None;
                }
            }
            if s.changed(kind, series_in) {
                if !reduced && s.comparable(kind, series_in) {
                    // A running entrance is cut short (the web kills it and finishes).
                    s.entered_at = None;
                    // New data: values and scale glide from what is drawn now.
                    let (from, from_domain) = match &s.glide {
                        Some(g) => {
                            let k = g.ease.solve(kit_motion::progress(
                                g.started,
                                DATA_GLIDE_DURATION,
                                at,
                            ));
                            let from = g
                                .from
                                .iter()
                                .zip(&s.target)
                                .map(|(f, to)| SeriesSnapshot {
                                    values: blend_opt_values(&f.values, &to.values, k),
                                    lower_values: match (&f.lower_values, &to.lower_values) {
                                        (Some(fl), Some(tl)) => Some(blend_opt_values(fl, tl, k)),
                                        (_, tl) => tl.clone(),
                                    },
                                })
                                .collect();
                            (from, blend_domain(&g.from_domain, &s.domain, k))
                        }
                        None => (std::mem::take(&mut s.target), s.domain.clone()),
                    };
                    s.glide = Some(Glide {
                        from,
                        from_domain,
                        started: at,
                        ease: glide_ease(bars),
                    });
                } else {
                    // Not comparable (another kind or shape): the entrance plays again.
                    s.glide = None;
                    s.entered_at = (!reduced && !s.comparable(kind, series_in)).then_some(at);
                }
                s.kind = kind;
                s.target = series_in.iter().map(SeriesSnapshot::of).collect();
                s.domain = domain.clone();
            }

            let entrance = match s.entered_at {
                Some(start) if !reduced && at.saturating_duration_since(start) < entrance_len => {
                    Entrance::Running {
                        elapsed: at.saturating_duration_since(start),
                    }
                }
                _ => {
                    s.entered_at = None;
                    Entrance::Done
                }
            };
            let glide = match &s.glide {
                Some(g) if !reduced => {
                    let p = kit_motion::progress(g.started, DATA_GLIDE_DURATION, at);
                    (p < 1.0).then(|| (g.ease.solve(p), g.from.clone(), g.from_domain.clone()))
                }
                _ => None,
            };
            if glide.is_none() {
                s.glide = None;
            }

            if s.active_ix != active_ix {
                s.active_ix = active_ix;
                s.marker_at = (active_ix.is_some() && !reduced).then_some(at);
            }
            let marker = match s.marker_at {
                Some(start) if at.saturating_duration_since(start) < MARKER_POP_DURATION => {
                    Some(marker_radius_at(at.saturating_duration_since(start)))
                }
                _ => {
                    s.marker_at = None;
                    None
                }
            };
            (entrance, glide, marker)
        });
        let running = matches!(entrance, Entrance::Running { .. })
            || glide.is_some()
            || marker_radius.is_some();
        if running {
            kit_motion::request_frame(window);
        }

        // The target series, owned once (no clone of the values per render).
        let total_series = self.series.len();
        let series = std::mem::take(&mut self.series);
        let resolved: Rc<[ResolvedSeries]> = series
            .into_iter()
            .enumerate()
            .map(|(i, s)| ResolvedSeries {
                kind: effective_series_kind(kind, &s),
                color: s
                    .color
                    .unwrap_or_else(|| chart_series_color(&t, i, total_series)),
                name: s.name,
                values: s.values,
                lower_values: s.lower_values,
            })
            .collect();
        let (display_series, display_domain) = match glide {
            Some((k, from, from_domain)) => {
                let blended: Rc<[ResolvedSeries]> = resolved
                    .iter()
                    .zip(&from)
                    .map(|(rs, f)| ResolvedSeries {
                        name: rs.name.clone(),
                        kind: rs.kind,
                        color: rs.color,
                        values: blend_opt_values(&f.values, &rs.values, k),
                        lower_values: match (&f.lower_values, &rs.lower_values) {
                            (Some(fl), Some(tl)) => Some(blend_opt_values(fl, tl, k)),
                            (_, tl) => tl.clone(),
                        },
                    })
                    .collect();
                (blended, blend_domain(&from_domain, &domain, k))
            }
            None => (resolved.clone(), domain.clone()),
        };
        let (wipe, pill_pose) = match entrance {
            Entrance::Running { elapsed } if !bars => {
                (line_wipe_at(elapsed, grow), end_pill_at(elapsed, grow))
            }
            _ => (1.0, (1.0, 0.0)),
        };

        let tip_appeared_at = {
            let (prev_ix, prev_at, mounted) = *tip_anim_state.read(cx);
            if !mounted {
                tip_anim_state.update(cx, |slot, _| *slot = (active_ix, None, true));
                None
            } else {
                match (prev_ix, active_ix) {
                    (None, Some(ix)) => {
                        let now = Some(at);
                        tip_anim_state.update(cx, |slot, _| *slot = (Some(ix), now, true));
                        now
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

        // The last value of the first line in a pill at the end of the line (`engine.ts:586-593`).
        let end_value = resolved
            .first()
            .filter(|s| self.show_end_label && s.kind != ChartKind::Bar && !bars)
            .and_then(|s| s.values.iter().rev().find_map(|v| finite_val(*v)));
        let end_text = end_value.map(|v| format_value_with(&format_value, v));
        let pill_space = end_text
            .as_ref()
            .map_or(0.0, |s| s.chars().count() as f32 * 7.0 + 28.0);

        let show_legend = self.show_legend.unwrap_or(total_series > 1);
        let legend_el = show_legend.then(|| {
            div()
                .w_full()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(12.0))
                .children(resolved.iter().map(|r| {
                    let swatch = if r.kind == ChartKind::Bar {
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
                                .child(r.name.clone()),
                        )
                }))
        });

        // Y-axis column (top-to-bottom ticks).
        let y_axis_col = self.show_axis.then(|| {
            div()
                .flex()
                .flex_col()
                .justify_between()
                .items_end()
                .flex_none()
                // As tall as the plot, so each tick label sits on its grid line (14 px labels
                // centred on `PLOT_PAD_TOP` and `height - PLOT_PAD_BOTTOM`).
                .h(self.height)
                .pt(px(PLOT_PAD_TOP - 7.0))
                .pb(px((PLOT_PAD_BOTTOM - 7.0).max(0.0)))
                .children(domain.ticks.iter().rev().map(|&tick| {
                    div()
                        .line_height(px(14.0))
                        .text_size(px(11.0))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(format_value_with(&format_value, tick))
                }))
        });

        // Plot canvas.
        let canvas_data = ChartCanvasData {
            kind,
            domain: display_domain,
            point_count,
            slot_centered,
            series: display_series,
            wipe,
            entrance,
            bar_grow: grow,
            marker_radius: marker_radius.unwrap_or(MARKER_RADIUS),
            active_ix,
            show_grid: self.show_axis,
            grid_color: Rgba {
                a: c.text.a * 0.14,
                ..c.text
            },
            zero_color: Rgba {
                a: c.text.a * 0.22,
                ..c.text
            },
            guide_color: Rgba {
                a: c.text.a * 0.45,
                ..c.text
            },
            band_color: Rgba {
                a: c.text.a * 0.06,
                ..c.text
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

        let end_pill = end_value.zip(end_text).map(|(v, text)| {
            let h = f32::from(self.height);
            let y = value_to_y(
                v,
                &domain,
                PLOT_PAD_TOP,
                (h - PLOT_PAD_BOTTOM).max(PLOT_PAD_TOP + 4.0),
            );
            let (opacity, dx) = pill_pose;
            div()
                .absolute()
                .left(relative(1.0))
                .top(px(y - 11.0))
                .child(
                    div()
                        .relative()
                        .left(px(dx))
                        .opacity(opacity)
                        .px(px(8.8))
                        .py(px(2.4))
                        .rounded_full()
                        .bg(c.surface_3)
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.text)
                        .whitespace_nowrap()
                        .child(text),
                )
        });

        // Integrated ChartTooltip overlay.
        let integrated_tooltip = if self.show_tooltip
            && let Some(ix) = active_ix
        {
            let entries: Vec<ChartTooltipEntry> = resolved
                .iter()
                .filter_map(|s| {
                    let val = finite_val(s.values.get(ix).copied().flatten())?;
                    let prev = if ix > 0 {
                        finite_val(s.values.get(ix - 1).copied().flatten())
                    } else {
                        None
                    };
                    Some(ChartTooltipEntry::new(s.name.clone(), val, s.color).previous(prev))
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
            .child(
                // The plot leaves room on its right for the end pill (`engine.ts:591`).
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .right(px(pill_space))
                    .child(plot_canvas)
                    .children(end_pill),
            )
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

        // X-axis labels row (thinned if dense so labels never wrap or overlap).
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
                .children(
                    full_labels
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| i % label_step == 0 || *i == point_count - 1)
                        .map(|(_, lbl)| {
                            div()
                                .text_size(px(11.0))
                                .text_color(c.muted)
                                .whitespace_nowrap()
                                .child(lbl.clone())
                        }),
                )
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
            .children(legend_el)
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
                            .child(div().w_full().pr(px(pill_space)).child(x_axis)),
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
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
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
            // The first appearance plays by itself (engine.ts:791), then rests.
            crate::motion::testing::settle(vcx);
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
        let t0 = kit_motion::now();
        let (_, vcx) = open_window(cx, move |_, _| ChartHarness {
            kind: ChartKind::Line,
            selected: Rc::new(Cell::new(None)),
            animate_from: Some(t0),
            show_tooltip: false,
        });

        // Line entrance: 700 ms wipe + 300 ms pill.
        let probe = crate::motion::testing::FrameProbe::start();
        crate::motion::testing::render_frame(vcx);
        assert!(probe.requested() > 0, "the entrance must animate");
        advance(Duration::from_millis(1050));
        assert_idle(vcx);

        let _r2 = reduced_motion_override(true);
        let t1 = kit_motion::now();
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
        crate::motion::testing::settle(vcx);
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
