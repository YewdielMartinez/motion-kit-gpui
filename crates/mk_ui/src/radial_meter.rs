//! `RadialMeter` and `RadialRing`: single-ring gauge (`270°`) or concentric multi-ring radial
//! progress/metric chart (`360°` or custom sweep) painted on `canvas` with `PathBuilder`
//! rounded-cap arcs, `700 ms` `ease::SIGNATURE` sweeps (`Tween<f32>`), animated [`TweenNumber`]
//! center readout, interactive legend (`Bottom` or `Side`), and keyboard ring navigation
//! (`Tab`, `Left`/`Right`, `Enter`/`Space`, `Escape` via [`focus::wire`]).
//!
//! ```ignore
//! use mk_ui::radial_meter::{RadialMeter, RadialRing};
//!
//! RadialMeter::new("cpu-meter", &theme)
//!     .value(72.0, 100.0)
//!     .sweep_degrees(270.0)
//!     .center_label("CPU");
//!
//! RadialMeter::new("goals", &theme)
//!     .sweep_degrees(360.0)
//!     .rings(vec![
//!         RadialRing::new("create", "Crear", 72.0, 100.0),
//!         RadialRing::new("learn", "Aprender", 56.0, 100.0),
//!         RadialRing::new("ship", "Publicar", 84.0, 100.0),
//!     ])
//!     .on_select(|ix, _, cx| { /* handle ring selection */ });
//! ```

use std::cell::Cell;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ClickEvent, Div, ElementId, FontWeight, IntoElement, KeyDownEvent, MouseMoveEvent,
    ParentElement, PathBuilder, Pixels, Point, RenderOnce, SharedString, StyleRefinement, Styled,
    Window, canvas, div, point, prelude::*, px,
};
use mk_theme::{Rgba, Theme, rgb};

use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{self, Interaction, NumberFormat, Tween, TweenNumber, ease, state_layer};

/// Default sweep animation duration (`700 ms`, `duration::SLOW` / `ease::SIGNATURE`).
pub const RADIAL_SWEEP_DURATION: Duration = Duration::from_millis(700);

const DEFAULT_SIZE: f32 = 160.0;
const DEFAULT_STROKE: f32 = 12.0;
const DEFAULT_SWEEP_DEGREES: f32 = 270.0;
const DEFAULT_RING_GAP: f32 = 4.0;
const RING_SEGMENTS: usize = 72;
const CAP_STEPS: usize = 10;

type RingSelectFn = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

/// One concentric ring inside a [`RadialMeter`].
#[derive(Clone, Debug, PartialEq)]
pub struct RadialRing {
    pub id: SharedString,
    pub label: SharedString,
    pub value: f32,
    pub max: f32,
    pub color: Option<Rgba>,
}

impl RadialRing {
    /// Creates a ring with `id`, `label`, current `value`, and goal `max`.
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        value: f32,
        max: f32,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value,
            max,
            color: None,
        }
    }

    /// Overrides the ring fill color (defaults to the theme series palette).
    #[must_use]
    pub fn color(mut self, color: Rgba) -> Self {
        self.color = Some(color);
        self
    }

    /// Non-negative finite value (invalid/negative inputs clamp to `0.0`).
    pub fn sanitized_value(&self) -> f32 {
        if self.value.is_finite() {
            self.value.max(0.0)
        } else {
            0.0
        }
    }

    /// Positive finite goal (invalid/non-positive inputs fall back to `1.0`).
    pub fn sanitized_max(&self) -> f32 {
        if self.max.is_finite() && self.max > 0.0 {
            self.max
        } else {
            1.0
        }
    }

    /// Clamped completion ratio in `0.0..=1.0`.
    pub fn ratio(&self) -> f32 {
        (self.sanitized_value() / self.sanitized_max()).clamp(0.0, 1.0)
    }
}

/// Legend placement relative to the radial dial.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RadialLegendPlacement {
    /// Centered pill rows beneath the dial.
    #[default]
    Bottom,
    /// Vertical ring list beside the dial.
    Side,
}

/// Computes `(radii, effective_stroke, effective_gap)` from the outside in for `count` concentric
/// rings inside a `size x size` dial, preserving a legible inner center cutout.
///
/// ```
/// use mk_ui::radial_meter::radial_ring_radii;
///
/// let (radii, stroke, gap) = radial_ring_radii(160.0, 12.0, 4.0, 3);
/// assert_eq!(radii.len(), 3);
/// assert!(radii[0] > radii[1] && radii[1] > radii[2]);
/// assert!(stroke > 0.0 && gap > 0.0);
/// ```
pub fn radial_ring_radii(
    size: f32,
    stroke_width: f32,
    ring_gap: f32,
    count: usize,
) -> (Vec<f32>, f32, f32) {
    if count == 0 {
        return (Vec::new(), stroke_width.max(2.0), ring_gap.max(1.0));
    }
    let size = if size.is_finite() {
        size.max(48.0)
    } else {
        DEFAULT_SIZE
    };
    let pad = 2.0;
    let max_outer_r = (size * 0.5 - pad).max(12.0);
    let min_inner_r = max_outer_r * 0.34;
    let available_band = (max_outer_r - min_inner_r).max(4.0);
    let n = count as f32;
    let raw_stroke = if stroke_width.is_finite() {
        stroke_width.max(2.0)
    } else {
        DEFAULT_STROKE
    };
    let raw_gap = if ring_gap.is_finite() {
        ring_gap.max(1.0)
    } else {
        DEFAULT_RING_GAP
    };
    let needed = n * raw_stroke + (n - 1.0) * raw_gap;
    let scale = if needed > available_band {
        available_band / needed
    } else {
        1.0
    };
    let eff_stroke = (raw_stroke * scale).max(2.0);
    let eff_gap = (raw_gap * scale).max(1.0);
    let radii = (0..count)
        .map(|i| {
            (max_outer_r - eff_stroke * 0.5 - (i as f32) * (eff_stroke + eff_gap))
                .max(eff_stroke * 0.5 + 1.0)
        })
        .collect();
    (radii, eff_stroke, eff_gap)
}

/// Computes `(start_rad, sweep_rad)` in GPUI coordinates (where `-FRAC_PI_2` is 12 o'clock and
/// positive angles advance clockwise).
///
/// A full `360°` sweep starts at 12 o'clock; partial sweeps (such as `270°` or `180°`) are centered
/// symmetrically around 12 o'clock so the open gap sits at the bottom.
///
/// ```
/// use std::f32::consts::{FRAC_PI_2, TAU};
/// use mk_ui::radial_meter::radial_start_angle;
///
/// let (start_360, sweep_360) = radial_start_angle(360.0);
/// assert!((start_360 + FRAC_PI_2).abs() < 1e-5);
/// assert!((sweep_360 - TAU).abs() < 1e-5);
/// ```
pub fn radial_start_angle(sweep_degrees: f32) -> (f32, f32) {
    let deg = if sweep_degrees.is_finite() {
        sweep_degrees.clamp(15.0, 360.0)
    } else {
        DEFAULT_SWEEP_DEGREES
    };
    let sweep_rad = deg.to_radians();
    let start_rad = if deg >= 359.9 {
        -FRAC_PI_2
    } else {
        -FRAC_PI_2 - sweep_rad * 0.5
    };
    (start_rad, sweep_rad)
}

fn default_ring_color(theme: &Theme, index: usize) -> Rgba {
    let c = theme.colors;
    let palette = [
        c.accent,
        c.success,
        c.warning,
        rgb(theme.terminal.ansi[5]),
        rgb(theme.terminal.ansi[6]),
        c.error,
        c.info,
        rgb(theme.terminal.ansi[3]),
    ];
    palette[index % palette.len()]
}

fn circle_point(centre: Point<Pixels>, radius: f32, angle_rad: f32) -> Point<Pixels> {
    let (sin, cos) = angle_rad.sin_cos();
    point(centre.x + px(radius * cos), centre.y + px(radius * sin))
}

fn paint_rounded_arc(
    window: &mut Window,
    centre: Point<Pixels>,
    radius: f32,
    stroke_w: f32,
    start_rad: f32,
    sweep_rad: f32,
    color: Rgba,
) {
    if sweep_rad <= 1e-4 || radius <= 0.5 || stroke_w <= 0.5 || color.a <= 0.001 {
        return;
    }

    if sweep_rad >= TAU - 1e-4 {
        let mut builder = PathBuilder::stroke(px(stroke_w));
        for i in 0..RING_SEGMENTS {
            let angle = start_rad + TAU * (i as f32 / RING_SEGMENTS as f32);
            let pt = circle_point(centre, radius, angle);
            if i == 0 {
                builder.move_to(pt);
            } else {
                builder.line_to(pt);
            }
        }
        builder.close();
        if let Ok(path) = builder.build() {
            window.paint_path(path, color);
        }
        return;
    }

    let half_w = stroke_w * 0.5;
    let outer_r = radius + half_w;
    let inner_r = (radius - half_w).max(0.5);
    let arc_steps = ((sweep_rad / TAU) * RING_SEGMENTS as f32).ceil().max(6.0) as usize;
    let a0 = start_rad;
    let a1 = start_rad + sweep_rad;

    // Single closed polygon with semicircular end caps prevents alpha double-blending when dimmed.
    let mut builder = PathBuilder::fill();
    builder.move_to(circle_point(centre, outer_r, a0));
    for i in 1..=arc_steps {
        let angle = a0 + sweep_rad * (i as f32 / arc_steps as f32);
        builder.line_to(circle_point(centre, outer_r, angle));
    }

    let end_cap_center = circle_point(centre, radius, a1);
    for j in 1..=CAP_STEPS {
        let cap_angle = a1 + PI * (j as f32 / CAP_STEPS as f32);
        builder.line_to(circle_point(end_cap_center, half_w, cap_angle));
    }

    for i in 1..=arc_steps {
        let angle = a1 - sweep_rad * (i as f32 / arc_steps as f32);
        builder.line_to(circle_point(centre, inner_r, angle));
    }

    let start_cap_center = circle_point(centre, radius, a0);
    for j in 1..=CAP_STEPS {
        let cap_angle = a0 + PI + PI * (j as f32 / CAP_STEPS as f32);
        builder.line_to(circle_point(start_cap_center, half_w, cap_angle));
    }

    builder.close();
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn hit_test_ring(
    pos: Point<Pixels>,
    bounds: Bounds<Pixels>,
    radii: &[f32],
    stroke_w: f32,
) -> Option<usize> {
    let centre = bounds.center();
    let dx = f32::from(pos.x - centre.x);
    let dy = f32::from(pos.y - centre.y);
    let dist = dx.hypot(dy);
    let tol = (stroke_w * 0.65).max(6.0);
    radii
        .iter()
        .enumerate()
        .filter(|(_, r)| (dist - **r).abs() <= tol)
        .min_by(|(_, a), (_, b)| (dist - **a).abs().total_cmp(&(dist - **b).abs()))
        .map(|(i, _)| i)
}

const RING_STAGGER: Duration = Duration::from_millis(80);
const RING_EMPHASIS_DUR: Duration = Duration::from_millis(200);

#[derive(Clone)]
struct MeterUiState {
    tweens: Vec<Tween<f32>>,
    active_boost: Vec<Tween<f32>>,
    dim_alpha: Vec<Tween<f32>>,
    center_number: TweenNumber,
    hovered_ix: Option<usize>,
    focused_ix: usize,
    keyboard_active: bool,
    internal_selected: Option<usize>,
    last_entered_at: Option<Instant>,
    dial_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

/// Single-ring radial gauge or concentric multi-ring radial meter with animated `Tween<f32>`
/// sweeps (`700 ms`, `ease::SIGNATURE`), animated [`TweenNumber`] center readout, interactive
/// legend, and keyboard ring navigation (`Tab`, `Left`/`Right`, `Enter`/`Space`, `Escape`).
#[derive(IntoElement)]
pub struct RadialMeter {
    base: Div,
    id: ElementId,
    theme: Theme,
    rings: Vec<RadialRing>,
    sweep_degrees: f32,
    size: f32,
    stroke_width: f32,
    ring_gap: f32,
    single_color: Option<Rgba>,
    center_label: Option<SharedString>,
    center_value: Option<SharedString>,
    number_format: NumberFormat,
    show_legend: Option<bool>,
    legend_placement: RadialLegendPlacement,
    selected: Option<usize>,
    entered_at: Option<Instant>,
    duration: Duration,
    focusable: bool,
    on_select: Option<RingSelectFn>,
}

impl RadialMeter {
    /// Creates a radial meter with default `270°` sweep, `160 px` diameter, and `12 px` stroke.
    pub fn new(id: impl Into<ElementId>, theme: &Theme) -> Self {
        Self {
            base: div().flex().min_w_0(),
            id: id.into(),
            theme: *theme,
            rings: Vec::new(),
            sweep_degrees: DEFAULT_SWEEP_DEGREES,
            size: DEFAULT_SIZE,
            stroke_width: DEFAULT_STROKE,
            ring_gap: DEFAULT_RING_GAP,
            single_color: None,
            center_label: None,
            center_value: None,
            number_format: NumberFormat::ES,
            show_legend: None,
            legend_placement: RadialLegendPlacement::Bottom,
            selected: None,
            entered_at: None,
            duration: RADIAL_SWEEP_DURATION,
            focusable: true,
            on_select: None,
        }
    }

    /// Configures a single-ring meter with `value` out of `max`.
    #[must_use]
    pub fn value(mut self, value: f32, max: f32) -> Self {
        let mut ring = RadialRing::new("value", "", value, max);
        if let Some(color) = self.single_color {
            ring.color = Some(color);
        }
        self.rings = vec![ring];
        self
    }

    /// Configures multiple concentric rings (from outside in).
    #[must_use]
    pub fn rings(mut self, rings: impl IntoIterator<Item = RadialRing>) -> Self {
        self.rings = rings.into_iter().collect();
        self
    }

    /// Arc sweep in degrees (default `270.0` gauge; `360.0` for a full circle).
    #[must_use]
    pub fn sweep_degrees(mut self, degrees: f32) -> Self {
        self.sweep_degrees = if degrees.is_finite() {
            degrees.clamp(15.0, 360.0)
        } else {
            DEFAULT_SWEEP_DEGREES
        };
        self
    }

    /// Outer diameter of the dial in logical pixels (default `160.0`).
    #[must_use]
    pub fn size(mut self, size: f32) -> Self {
        self.size = if size.is_finite() {
            size.max(48.0)
        } else {
            DEFAULT_SIZE
        };
        self
    }

    /// Ring stroke thickness in logical pixels (default `12.0`).
    #[must_use]
    pub fn stroke_width(mut self, width: f32) -> Self {
        self.stroke_width = if width.is_finite() {
            width.max(2.0)
        } else {
            DEFAULT_STROKE
        };
        self
    }

    /// Radial gap between concentric rings in logical pixels (default `4.0`).
    #[must_use]
    pub fn ring_gap(mut self, gap: f32) -> Self {
        self.ring_gap = if gap.is_finite() {
            gap.max(1.0)
        } else {
            DEFAULT_RING_GAP
        };
        self
    }

    /// Fill color for a single-ring `.value(v, max)` meter.
    #[must_use]
    pub fn color(mut self, color: Rgba) -> Self {
        self.single_color = Some(color);
        if self.rings.len() == 1 && self.rings[0].color.is_none() {
            self.rings[0].color = Some(color);
        }
        self
    }

    /// Subtitle label shown beneath the center readout.
    #[must_use]
    pub fn center_label(mut self, label: impl Into<SharedString>) -> Self {
        self.center_label = Some(label.into());
        self
    }

    /// Explicit text shown in the center (overrides [`TweenNumber`] formatting when no ring is
    /// hovered/selected in multi-ring mode).
    #[must_use]
    pub fn center_value(mut self, value: impl Into<SharedString>) -> Self {
        self.center_value = Some(value.into());
        self
    }

    /// Locale-aware formatting for the animated [`TweenNumber`] center readout.
    #[must_use]
    pub fn number_format(mut self, format: NumberFormat) -> Self {
        self.number_format = format;
        self
    }

    /// Shows or hides the ring legend (defaults to `true` when there are multiple rings).
    #[must_use]
    pub fn show_legend(mut self, show: bool) -> Self {
        self.show_legend = Some(show);
        self
    }

    /// Positions the legend beneath ([`RadialLegendPlacement::Bottom`]) or beside
    /// ([`RadialLegendPlacement::Side`]) the dial.
    #[must_use]
    pub fn legend_placement(mut self, placement: RadialLegendPlacement) -> Self {
        self.legend_placement = placement;
        self
    }

    /// Controlled active/selected ring index.
    #[must_use]
    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    /// Mount/replay timestamp from [`motion::now()`] to sweep rings from `0` over `700 ms`.
    #[must_use]
    pub fn entered_at(mut self, at: Option<Instant>) -> Self {
        self.entered_at = at;
        self
    }

    /// Overrides the sweep duration (default `700 ms`).
    #[must_use]
    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = duration.max(Duration::from_millis(1));
        self
    }

    /// Enables or disables keyboard tab-stop focus and ring navigation (default `true`).
    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Callback invoked with the activated ring index when clicked or selected via keyboard.
    #[must_use]
    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl Styled for RadialMeter {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for RadialMeter {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let t = self.theme;
        let c = t.colors;
        let ty = t.typography;
        let id = self.id.clone();
        let rings = self.rings;
        let rings_len = rings.len();
        let duration = self.duration;
        let format = self.number_format;

        let controlled_selected = self.selected.filter(|&i| i < rings_len);
        let focusable = self.focusable && rings_len > 0;
        let focus_handle = focusable.then(|| focus::handle(window, cx, &id));
        let is_focused = focus_handle.as_ref().is_some_and(|h| h.is_focused(window));

        let state_key = ElementId::NamedChild(
            Box::new(id.clone()),
            SharedString::new_static("radial-meter-state"),
        );

        let total_value: f64 = rings.iter().map(|r| f64::from(r.sanitized_value())).sum();
        let initial_center_val = if let Some(ix) = controlled_selected {
            f64::from(rings[ix].sanitized_value())
        } else if rings_len == 1 {
            f64::from(rings[0].sanitized_value())
        } else {
            total_value
        };

        let ui_state = window.use_keyed_state(state_key, cx, |_, _| {
            let now_t = motion::now();
            let stagger_total = RING_STAGGER.saturating_mul(rings_len.saturating_sub(1) as u32);
            let replay = self.entered_at.is_some_and(|t0| {
                !motion::reduced_motion() && now_t < t0 + duration + stagger_total
            });
            let tweens = rings
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let target = r.ratio();
                    let mut tw = Tween::new(if replay { 0.0 } else { target });
                    if replay && let Some(t0) = self.entered_at {
                        tw.to_at(
                            target,
                            duration,
                            ease::SWATCH,
                            t0 + RING_STAGGER.saturating_mul(i as u32),
                        );
                    }
                    tw
                })
                .collect();
            let active_boost = (0..rings_len)
                .map(|i| {
                    Tween::new(if controlled_selected == Some(i) {
                        1.0
                    } else {
                        0.0
                    })
                })
                .collect();
            let dim_alpha = (0..rings_len)
                .map(|i| {
                    let dimmed = controlled_selected.is_some() && controlled_selected != Some(i);
                    Tween::new(if dimmed { 0.35 } else { 1.0 })
                })
                .collect();
            let mut center_number = TweenNumber::new(if replay { 0.0 } else { initial_center_val })
                .number_format(format)
                .duration(duration)
                .ease(ease::SIGNATURE);
            if replay {
                center_number.to(initial_center_val);
            }
            MeterUiState {
                tweens,
                active_boost,
                dim_alpha,
                center_number,
                hovered_ix: None,
                focused_ix: controlled_selected.unwrap_or(0),
                keyboard_active: false,
                internal_selected: None,
                last_entered_at: self.entered_at,
                dial_bounds: Rc::new(Cell::new(None)),
            }
        });

        let (
            ratios,
            boost_weights,
            dim_alphas,
            center_num_val,
            hovered_ix,
            keyboard_ix,
            internal_selected,
            dial_bounds,
        ) = {
            ui_state.update(cx, |st, _| {
                if !is_focused {
                    st.keyboard_active = false;
                }
                if st.focused_ix >= rings_len && rings_len > 0 {
                    st.focused_ix = rings_len - 1;
                }
                if st.hovered_ix.is_some_and(|i| i >= rings_len) {
                    st.hovered_ix = None;
                }
                if st.internal_selected.is_some_and(|i| i >= rings_len) {
                    st.internal_selected = None;
                }

                let entered_changed = st.last_entered_at != self.entered_at;
                if entered_changed {
                    st.last_entered_at = self.entered_at;
                }

                let now_t = motion::now();
                let stagger_total = RING_STAGGER.saturating_mul(rings_len.saturating_sub(1) as u32);
                let replay_start = if entered_changed {
                    self.entered_at.filter(|&t0| {
                        !motion::reduced_motion() && now_t < t0 + duration + stagger_total
                    })
                } else {
                    None
                };

                if let Some(t0) = replay_start {
                    st.tweens = rings
                        .iter()
                        .enumerate()
                        .map(|(i, r)| {
                            let mut tw = Tween::new(0.0);
                            tw.to_at(
                                r.ratio(),
                                duration,
                                ease::SWATCH,
                                t0 + RING_STAGGER.saturating_mul(i as u32),
                            );
                            tw
                        })
                        .collect();
                } else if st.tweens.len() != rings_len {
                    st.tweens.resize_with(rings_len, || Tween::new(0.0));
                    for (tw, r) in st.tweens.iter_mut().zip(&rings) {
                        tw.set(r.ratio());
                    }
                } else {
                    for (tw, r) in st.tweens.iter_mut().zip(&rings) {
                        tw.to(r.ratio(), duration, ease::SWATCH);
                    }
                }

                let selected_ix = controlled_selected.or(st.internal_selected);
                let kbd_ix =
                    (st.keyboard_active && is_focused && rings_len > 0).then_some(st.focused_ix);
                let active_ix = st
                    .hovered_ix
                    .or(kbd_ix)
                    .or(selected_ix)
                    .filter(|&i| i < rings_len);

                if st.active_boost.len() != rings_len {
                    st.active_boost = (0..rings_len)
                        .map(|i| Tween::new(if active_ix == Some(i) { 1.0 } else { 0.0 }))
                        .collect();
                } else {
                    for (i, tw) in st.active_boost.iter_mut().enumerate() {
                        tw.to(
                            if active_ix == Some(i) { 1.0 } else { 0.0 },
                            RING_EMPHASIS_DUR,
                            ease::SWATCH,
                        );
                    }
                }
                if st.dim_alpha.len() != rings_len {
                    st.dim_alpha = (0..rings_len)
                        .map(|i| {
                            let dimmed = active_ix.is_some() && active_ix != Some(i);
                            Tween::new(if dimmed { 0.35 } else { 1.0 })
                        })
                        .collect();
                } else {
                    for (i, tw) in st.dim_alpha.iter_mut().enumerate() {
                        let dimmed = active_ix.is_some() && active_ix != Some(i);
                        tw.to(
                            if dimmed { 0.35 } else { 1.0 },
                            RING_EMPHASIS_DUR,
                            ease::FLOW,
                        );
                    }
                }

                let target_center_val = if let Some(ix) = active_ix {
                    f64::from(rings[ix].sanitized_value())
                } else if rings_len == 1 {
                    f64::from(rings[0].sanitized_value())
                } else {
                    total_value
                };

                if replay_start.is_some() {
                    st.center_number.set(0.0);
                    st.center_number.to(target_center_val);
                } else if motion::reduced_motion() {
                    st.center_number.set(target_center_val);
                } else if (st.center_number.target() - target_center_val).abs() > 1e-6 {
                    st.center_number.to(target_center_val);
                }

                let ratios: Vec<f32> = st
                    .tweens
                    .iter()
                    .map(|tw| tw.tick(window).clamp(0.0, 1.0))
                    .collect();
                let boost_weights: Vec<f32> = st
                    .active_boost
                    .iter()
                    .map(|tw| tw.tick(window).clamp(0.0, 1.25))
                    .collect();
                let dim_alphas: Vec<f32> = st
                    .dim_alpha
                    .iter()
                    .map(|tw| tw.tick(window).clamp(0.35, 1.0))
                    .collect();
                let center_num_val = st.center_number.tick(window);

                (
                    ratios,
                    boost_weights,
                    dim_alphas,
                    center_num_val,
                    st.hovered_ix,
                    kbd_ix,
                    st.internal_selected,
                    st.dial_bounds.clone(),
                )
            })
        };

        let selected_ix = controlled_selected.or(internal_selected);
        let active_ix = hovered_ix
            .or(keyboard_ix)
            .or(selected_ix)
            .filter(|&i| i < rings_len);

        let (radii, eff_stroke, eff_gap) =
            radial_ring_radii(self.size, self.stroke_width, self.ring_gap, rings_len);
        let (start_rad, sweep_rad) = radial_start_angle(self.sweep_degrees);
        let resolved_colors: Vec<Rgba> = rings
            .iter()
            .enumerate()
            .map(|(i, r)| {
                r.color
                    .or_else(|| (rings_len == 1).then_some(self.single_color).flatten())
                    .unwrap_or_else(|| default_ring_color(&t, i))
            })
            .collect();

        let track_color = c.surface_2;
        let min_boost = if rings_len == 1 { 1.5 } else { 1.0 };
        let boost = (eff_gap * 0.55).clamp(min_boost, 2.5);
        let paint_radii = radii.clone();
        let paint_colors = resolved_colors.clone();
        let paint_ratios = ratios;
        let paint_boosts = boost_weights;
        let paint_dims = dim_alphas;
        let paint_bounds_cell = dial_bounds.clone();

        let dial_canvas = canvas(
            |_, _, _| (),
            move |bounds: Bounds<Pixels>, (), window, _| {
                paint_bounds_cell.set(Some(bounds));
                let centre = bounds.center();
                let scale = {
                    let min_dim = f32::from(bounds.size.width).min(f32::from(bounds.size.height));
                    if self.size > 0.0 {
                        (min_dim / self.size).clamp(0.25, 4.0)
                    } else {
                        1.0
                    }
                };
                for i in 0..paint_radii.len() {
                    let radius = paint_radii[i] * scale;
                    let boost_k = paint_boosts.get(i).copied().unwrap_or(0.0);
                    let dim_k = paint_dims.get(i).copied().unwrap_or(1.0);
                    let sw = (eff_stroke + boost * boost_k) * scale;
                    let trk_alpha_k = 0.45 + (1.0 - 0.45) * ((dim_k - 0.35) / 0.65).clamp(0.0, 1.0);
                    let trk_c = Rgba {
                        a: track_color.a * trk_alpha_k,
                        ..track_color
                    };
                    paint_rounded_arc(window, centre, radius, sw, start_rad, sweep_rad, trk_c);

                    let ratio = paint_ratios.get(i).copied().unwrap_or(0.0);
                    let fill_sweep = sweep_rad * ratio;
                    let base_c = paint_colors[i];
                    let fill_c = Rgba {
                        a: base_c.a * dim_k,
                        ..base_c
                    };
                    paint_rounded_arc(window, centre, radius, sw, start_rad, fill_sweep, fill_c);
                }
            },
        )
        .size_full();

        let use_explicit_center =
            self.center_value.is_some() && (rings_len <= 1 || active_ix.is_none());
        let center_value_text: SharedString = if use_explicit_center {
            self.center_value.clone().unwrap_or_default()
        } else {
            SharedString::from(format.format(center_num_val))
        };

        let center_subtitle: Option<SharedString> = if let Some(ix) = active_ix {
            let ring = &rings[ix];
            if rings_len == 1 {
                self.center_label
                    .clone()
                    .or_else(|| (!ring.label.is_empty()).then(|| ring.label.clone()))
            } else {
                let pct = format!("{:.0}%", ring.ratio() * 100.0);
                if ring.label.is_empty() {
                    Some(SharedString::from(pct))
                } else {
                    Some(SharedString::from(format!("{} · {}", ring.label, pct)))
                }
            }
        } else if let Some(lbl) = self.center_label.clone() {
            (!lbl.is_empty()).then_some(lbl)
        } else if rings_len == 1 {
            (!rings[0].label.is_empty()).then(|| rings[0].label.clone())
        } else if rings_len > 1 {
            Some(SharedString::new_static("Total"))
        } else {
            None
        };

        let val_font_sz = (self.size * 0.145).clamp(14.0, 28.0);
        let val_line_h = (val_font_sz * 1.15).ceil();
        let sub_font_sz = (self.size * 0.075).clamp(10.5, 12.5);
        let sub_line_h = (sub_font_sz * 1.3).ceil();

        let center_overlay = (rings_len > 0).then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(2.0))
                .child(
                    div()
                        .whitespace_nowrap()
                        .text_size(px(val_font_sz))
                        .line_height(px(val_line_h))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c.text)
                        .child(center_value_text),
                )
                .when_some(center_subtitle, |d, sub| {
                    d.child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px(sub_font_sz))
                            .line_height(px(sub_line_h))
                            .text_color(c.muted)
                            .child(sub),
                    )
                })
        });

        let interactive = (focusable || self.on_select.is_some()) && rings_len > 0;
        let mut dial = div()
            .id(id.clone())
            .relative()
            .flex_none()
            .size(px(self.size))
            .rounded_full()
            .when(interactive, |d| d.cursor_pointer())
            .child(dial_canvas)
            .children(center_overlay);

        if interactive {
            let move_state = ui_state.clone();
            let move_bounds = dial_bounds.clone();
            let move_radii = radii.clone();
            dial = dial.on_mouse_move(move |ev: &MouseMoveEvent, window, cx| {
                let hit = move_bounds
                    .get()
                    .and_then(|b| hit_test_ring(ev.position, b, &move_radii, eff_stroke));
                let changed = move_state.update(cx, |st, _| {
                    if st.hovered_ix != hit {
                        st.hovered_ix = hit;
                        true
                    } else {
                        false
                    }
                });
                if changed {
                    window.refresh();
                }
            });

            let hov_state = ui_state.clone();
            dial = dial.on_hover(move |inside, window, cx| {
                if !*inside {
                    let changed = hov_state.update(cx, |st, _| {
                        if st.hovered_ix.is_some() {
                            st.hovered_ix = None;
                            true
                        } else {
                            false
                        }
                    });
                    if changed {
                        window.refresh();
                    }
                }
            });

            let click_state = ui_state.clone();
            let click_bounds = dial_bounds;
            let click_radii = radii;
            let click_cb = self.on_select.clone();
            dial = dial.on_click(move |ev: &ClickEvent, window, cx| {
                let picked = match ev {
                    ClickEvent::Keyboard(_) => {
                        Some(click_state.read(cx).focused_ix.min(rings_len - 1))
                    }
                    ClickEvent::Mouse(mouse) => click_bounds
                        .get()
                        .and_then(|b| hit_test_ring(mouse.up.position, b, &click_radii, eff_stroke))
                        .or_else(|| (rings_len == 1).then_some(0)),
                };
                if let Some(ix) = picked {
                    click_state.update(cx, |st, _| {
                        st.focused_ix = ix;
                        if matches!(ev, ClickEvent::Keyboard(_)) {
                            st.keyboard_active = true;
                        }
                        if click_cb.is_none() {
                            st.internal_selected = if st.internal_selected == Some(ix) {
                                None
                            } else {
                                Some(ix)
                            };
                        }
                    });
                    if let Some(f) = &click_cb {
                        f(ix, window, cx);
                    }
                    window.refresh();
                }
            });

            if focusable {
                let key_state = ui_state.clone();
                dial = dial.on_key_down(move |ev: &KeyDownEvent, window, cx| {
                    let m = ev.keystroke.modifiers;
                    if m.control || m.alt || m.platform || m.function {
                        return;
                    }
                    let handled = match ev.keystroke.key.as_str() {
                        "left" | "up" => {
                            key_state.update(cx, |st, _| {
                                let base = if st.keyboard_active {
                                    st.focused_ix
                                } else {
                                    controlled_selected.or(st.internal_selected).unwrap_or(0)
                                };
                                st.focused_ix = (base + rings_len - 1) % rings_len;
                                st.keyboard_active = true;
                            });
                            true
                        }
                        "right" | "down" => {
                            key_state.update(cx, |st, _| {
                                let base = if st.keyboard_active {
                                    st.focused_ix
                                } else {
                                    controlled_selected.or(st.internal_selected).unwrap_or(0)
                                };
                                st.focused_ix = (base + 1) % rings_len;
                                st.keyboard_active = true;
                            });
                            true
                        }
                        "home" => {
                            key_state.update(cx, |st, _| {
                                st.focused_ix = 0;
                                st.keyboard_active = true;
                            });
                            true
                        }
                        "end" => {
                            key_state.update(cx, |st, _| {
                                st.focused_ix = rings_len - 1;
                                st.keyboard_active = true;
                            });
                            true
                        }
                        "escape" => {
                            key_state.update(cx, |st, _| {
                                st.keyboard_active = false;
                                st.internal_selected = None;
                            });
                            true
                        }
                        _ => false,
                    };
                    if handled {
                        cx.stop_propagation();
                        window.refresh();
                    }
                });
            }
        }

        let dial_el = focus::wire(dial, focus_handle, &id, self.size * 0.5, t.focus_ring());

        let show_legend = self.show_legend.unwrap_or(rings_len > 1) && rings_len > 0;
        let legend_el = show_legend.then(|| {
            let selected_bg = t.selected_fill();
            let selected_fg = t.on_selected();
            let rest_bg = c.surface_2;
            let hover_bg = state_layer(c.text, rest_bg, Interaction::Hover);
            let press_bg = state_layer(c.text, rest_bg, Interaction::Press);
            let ring_accent = t.focus_ring();

            let pills: Vec<_> = rings
                .iter()
                .enumerate()
                .map(|(ix, ring)| {
                    let is_active = active_ix == Some(ix);
                    let is_dimmed = active_ix.is_some() && !is_active;
                    let pill_id = ElementId::from(SharedString::from(format!("{id}-legend-{ix}")));
                    let dot_color = resolved_colors[ix];
                    let pct = format!("{:.0}%", ring.ratio() * 100.0);
                    let lbl_text = if ring.label.is_empty() {
                        pct
                    } else {
                        format!("{} · {}", ring.label, pct)
                    };

                    let hov_state = ui_state.clone();
                    let click_state = ui_state.clone();
                    let on_sel = self.on_select.clone();

                    let dbg_pill = format!("{id}-legend-{ix}");
                    div()
                        .id(pill_id)
                        .debug_selector(move || dbg_pill)
                        .flex_none()
                        .h(px(26.0))
                        .px(px(10.0))
                        .rounded_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .cursor_pointer()
                        .bg(if is_active { selected_bg } else { rest_bg })
                        .text_color(if is_active { selected_fg } else { c.text })
                        .when(keyboard_ix == Some(ix), |d| {
                            d.border_1().border_color(ring_accent)
                        })
                        .when(!is_active, |d| {
                            d.hover(move |s| s.bg(hover_bg))
                                .active(move |s| s.bg(press_bg))
                        })
                        .when(is_dimmed, |d| d.opacity(0.55))
                        .child(div().flex_none().size(px(8.0)).rounded_full().bg(dot_color))
                        .child(
                            div()
                                .whitespace_nowrap()
                                .text_size(px(ty.ui_size_xs))
                                .line_height(px(16.0))
                                .font_weight(FontWeight::MEDIUM)
                                .child(lbl_text),
                        )
                        .on_hover(move |inside, window, cx| {
                            let changed = hov_state.update(cx, |st, _| {
                                let next = if *inside {
                                    Some(ix)
                                } else if st.hovered_ix == Some(ix) {
                                    None
                                } else {
                                    st.hovered_ix
                                };
                                if st.hovered_ix != next {
                                    st.hovered_ix = next;
                                    true
                                } else {
                                    false
                                }
                            });
                            if changed {
                                window.refresh();
                            }
                        })
                        .on_click(move |_, window, cx| {
                            click_state.update(cx, |st, _| {
                                st.focused_ix = ix;
                                if on_sel.is_none() {
                                    st.internal_selected = if st.internal_selected == Some(ix) {
                                        None
                                    } else {
                                        Some(ix)
                                    };
                                }
                            });
                            if let Some(f) = &on_sel {
                                f(ix, window, cx);
                            }
                            window.refresh();
                        })
                        .into_any_element()
                })
                .collect();

            match self.legend_placement {
                RadialLegendPlacement::Bottom => {
                    let mut col = div().flex().flex_col().items_center().gap(px(6.0));
                    let mut iter = pills.into_iter();
                    loop {
                        let chunk: Vec<_> = iter.by_ref().take(3).collect();
                        if chunk.is_empty() {
                            break;
                        }
                        col = col.child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_center()
                                .gap(px(6.0))
                                .children(chunk),
                        );
                    }
                    col.into_any_element()
                }
                RadialLegendPlacement::Side => div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .justify_center()
                    .gap(px(6.0))
                    .children(pills)
                    .into_any_element(),
            }
        });

        let content = match self.legend_placement {
            RadialLegendPlacement::Bottom => self
                .base
                .flex_col()
                .items_center()
                .gap(px(12.0))
                .font_family(ty.ui_family)
                .child(dial_el)
                .children(legend_el),
            RadialLegendPlacement::Side => self
                .base
                .flex_row()
                .items_center()
                .gap(px(16.0))
                .font_family(ty.ui_family)
                .child(dial_el)
                .children(legend_el),
        };

        mark(content, BoxKind::Widget, id.to_string(), false)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{bounds_of, click_id, open_window, press};

    #[test]
    fn ring_sanitizes_values_and_radii_shrink_monotonically() {
        let bad = RadialRing::new("bad", "Bad", f32::NAN, 0.0);
        assert_eq!(bad.sanitized_value(), 0.0);
        assert_eq!(bad.sanitized_max(), 1.0);
        assert_eq!(bad.ratio(), 0.0);

        let over = RadialRing::new("over", "Over", 150.0, 100.0);
        assert_eq!(over.ratio(), 1.0);

        let (radii, stroke, gap) = radial_ring_radii(160.0, 12.0, 4.0, 4);
        assert_eq!(radii.len(), 4);
        assert!(radii.windows(2).all(|w| w[0] > w[1]));
        assert!((2.0..=12.0).contains(&stroke) && gap >= 1.0);

        let (s270, sw270) = radial_start_angle(270.0);
        assert!((sw270 - 1.5 * PI).abs() < 1e-5);
        assert!((s270 + FRAC_PI_2 + 0.75 * PI).abs() < 1e-5);

        let (s360, sw360) = radial_start_angle(360.0);
        assert!((s360 + FRAC_PI_2).abs() < 1e-5);
        assert!((sw360 - TAU).abs() < 1e-5);
    }

    struct RadialHost {
        rings: Vec<RadialRing>,
        selected: Option<usize>,
        entered_at: Option<Instant>,
        placement: RadialLegendPlacement,
        last_selected: Rc<Cell<Option<usize>>>,
    }

    impl Render for RadialHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let this = cx.entity();
            let hit = self.last_selected.clone();
            let meter = RadialMeter::new("rm-test", &t)
                .rings(self.rings.clone())
                .sweep_degrees(360.0)
                .size(160.0)
                .stroke_width(12.0)
                .legend_placement(self.placement)
                .selected(self.selected)
                .entered_at(self.entered_at)
                .on_select(move |ix, _, cx| {
                    hit.set(Some(ix));
                    this.update(cx, |s, cx| {
                        s.selected = Some(ix);
                        cx.notify();
                    });
                });

            mark(
                div().w(px(460.0)).p(px(16.0)).child(meter),
                BoxKind::Region,
                "stage",
                false,
            )
        }
    }

    fn sample_rings(vals: [f32; 3]) -> Vec<RadialRing> {
        vec![
            RadialRing::new("create", "Crear", vals[0], 100.0),
            RadialRing::new("learn", "Aprender", vals[1], 100.0),
            RadialRing::new("ship", "Publicar", vals[2], 100.0),
        ]
    }

    #[gpui::test]
    fn radial_meter_is_idle_at_rest_and_animates_sweep_for_700ms(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let last = Rc::new(Cell::new(None));
        let (view, vcx) = open_window(cx, |_, _| RadialHost {
            rings: sample_rings([72.0, 56.0, 84.0]),
            selected: None,
            entered_at: None,
            placement: RadialLegendPlacement::Bottom,
            last_selected: last,
        });

        assert_idle(vcx);

        // Changing values triggers 700 ms SIGNATURE sweep + TweenNumber count.
        view.update(vcx, |h, cx| {
            h.rings = sample_rings([92.0, 40.0, 68.0]);
            cx.notify();
        });

        let probe = FrameProbe::start();
        advance(Duration::from_millis(200));
        render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "mid-sweep must request animation frames"
        );

        advance(Duration::from_millis(550));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn entered_at_animates_on_mount_and_reduced_motion_snaps(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let t0 = motion::now();
        let last = Rc::new(Cell::new(None));
        let (_view, vcx) = open_window(cx, move |_, _| RadialHost {
            rings: sample_rings([60.0, 75.0, 90.0]),
            selected: None,
            entered_at: Some(t0),
            placement: RadialLegendPlacement::Bottom,
            last_selected: last,
        });

        let probe = FrameProbe::start();
        advance(Duration::from_millis(180));
        render_frame(vcx);
        assert!(probe.requested() > 0);
        settle(vcx);
        assert_idle(vcx);

        let _r2 = reduced_motion_override(true);
        let t1 = motion::now();
        let last2 = Rc::new(Cell::new(None));
        let (_view2, vcx2) = open_window(cx, move |_, _| RadialHost {
            rings: sample_rings([60.0, 75.0, 90.0]),
            selected: None,
            entered_at: Some(t1),
            placement: RadialLegendPlacement::Bottom,
            last_selected: last2,
        });
        assert_idle(vcx2);
    }

    #[gpui::test]
    fn keyboard_and_legend_select_rings(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let last = Rc::new(Cell::new(None));
        let (view, vcx) = open_window(cx, |_, _| RadialHost {
            rings: sample_rings([72.0, 56.0, 84.0]),
            selected: None,
            entered_at: None,
            placement: RadialLegendPlacement::Side,
            last_selected: last.clone(),
        });

        assert!(bounds_of(vcx, "rm-test").is_some());

        // Tab onto the dial, Right moves focus to ring 1, Enter selects ring 1.
        press(vcx, "tab right enter");
        assert_eq!(last.get(), Some(1));
        view.read_with(vcx, |v, _| assert_eq!(v.selected, Some(1)));

        // Left wraps back to 0 and Space selects ring 0.
        press(vcx, "left space");
        assert_eq!(last.get(), Some(0));
        view.read_with(vcx, |v, _| assert_eq!(v.selected, Some(0)));

        // Clicking legend pill 2 selects ring 2.
        click_id(vcx, "rm-test-legend-2");
        assert_eq!(last.get(), Some(2));
        view.read_with(vcx, |v, _| assert_eq!(v.selected, Some(2)));
    }

    #[gpui::test]
    fn layout_audit_passes_for_bottom_and_side_legends(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        for placement in [RadialLegendPlacement::Bottom, RadialLegendPlacement::Side] {
            let last = Rc::new(Cell::new(None));
            let (_view, vcx) = open_window(cx, move |_, _| RadialHost {
                rings: sample_rings([72.0, 56.0, 84.0]),
                selected: Some(0),
                entered_at: None,
                placement,
                last_selected: last,
            });
            let frame = measure(vcx, 480.0, 280.0);
            let mut bad = Vec::new();
            let at = |msg: &str| format!("{placement:?}: {msg}");
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "stage", &["stage"], &mut bad);
            assert!(bad.is_empty(), "layout issues: {bad:?}");
        }
    }

    #[gpui::test]
    fn selection_emphasis_and_ring_stagger_animate_then_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let t0 = motion::now();
        let last = Rc::new(Cell::new(None));
        let (view, vcx) = open_window(cx, move |_, _| RadialHost {
            rings: sample_rings([70.0, 55.0, 88.0]),
            selected: None,
            entered_at: Some(t0),
            placement: RadialLegendPlacement::Bottom,
            last_selected: last,
        });

        // At 750 ms (> 700 ms single-ring duration), outer->inner stagger (700 + 2*80 = 860 ms) still runs.
        let probe_stagger = FrameProbe::start();
        advance(Duration::from_millis(740));
        render_frame(vcx);
        assert!(
            probe_stagger.requested() > 0,
            "inner staggered ring should still animate past 700 ms"
        );
        settle(vcx);
        assert_idle(vcx);

        // Selecting a ring smoothly animates boost + dim emphasis, then settles to idle.
        let probe_emph = FrameProbe::start();
        view.update(vcx, |h, cx| {
            h.selected = Some(1);
            cx.notify();
        });
        advance(Duration::from_millis(80));
        render_frame(vcx);
        assert!(
            probe_emph.requested() > 0,
            "ring emphasis transition should request frames"
        );
        settle(vcx);
        assert_idle(vcx);
    }
}
