//! Continuous linear and circular progress indicators: [`Progress`] (desktop parity for web
//! `.mk-progress` / `MetricsRing`).
//!
//! Use [`Progress`] for deterministic ratios (`0.0..=1.0`) or continuous indeterminate activity
//! (linear bar or circular ring). For pixel-art segmented quotas without numeric readouts, see
//! [`DitherMeter`](crate::DitherMeter).
//!
//! # Motion & idle guarantees
//!
//! - **Determinate (`!indeterminate`)**: smoothly eases value changes over
//!   [`PROGRESS_VALUE_DURATION`] (`700 ms`, `ease::SWATCH`), and requests **0 frames** at rest.
//! - **Indeterminate**: requests `motion::request_frame` only while mounted/painted and
//!   `!motion::reduced_motion()`. Under [`motion::reduced_motion()`], renders a static clean
//!   indicator and requests **0 frames**.
//!
//! ```
//! use gpui::px;
//! use mk_theme::Theme;
//! use mk_ui::progress::{Progress, ProgressKind, ProgressTone};
//!
//! let theme = Theme::dark();
//! let bar = Progress::bar(&theme, 0.65)
//!     .tone(ProgressTone::Success)
//!     .show_value(true);
//! let ring = Progress::ring(&theme, 0.42).size(px(40.0)).show_value(true);
//! let busy = Progress::indeterminate(&theme).kind(ProgressKind::Ring);
//! # let _ = (bar, ring, busy);
//! ```

use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui::{
    App, BorderStyle, Bounds, ElementId, FontWeight, IntoElement, PathBuilder, Pixels, Point,
    RenderOnce, Rgba, SharedString, Window, canvas, div, point, prelude::*, px, quad, size,
    transparent_black,
};
use mk_theme::{Theme, motion::CubicBezier, motion::ease};

use crate::motion::{self, Tween};

/// Period of the indeterminate bar and ring animation cycle in milliseconds (`1400 ms`).
pub const PROGRESS_INDETERMINATE_PERIOD_MS: f32 = 1400.0;

/// Duration of determinate value transitions (`700 ms`, `ease::SWATCH`, matching web `progress`).
pub const PROGRESS_VALUE_DURATION: Duration = motion::duration::SLOW;

const DEFAULT_BAR_HEIGHT: f32 = 6.0;
const DEFAULT_RING_SIZE: f32 = 32.0;
const DEFAULT_RING_STROKE: f32 = 3.0;
const INDETERMINATE_BAR_WIDTH: f32 = 0.38;
const INDETERMINATE_EASE: CubicBezier = CubicBezier::new(0.65, 0.0, 0.35, 1.0);
const RING_SEGMENTS: usize = 64;

static INDETERMINATE_EPOCH: OnceLock<Instant> = OnceLock::new();

fn indeterminate_elapsed_ms() -> f32 {
    let now = motion::now();
    let epoch = *INDETERMINATE_EPOCH.get_or_init(|| now);
    now.saturating_duration_since(epoch).as_secs_f32() * 1000.0
}

fn normalized_phase(elapsed_ms: f32, period_ms: f32) -> f32 {
    if !elapsed_ms.is_finite() || period_ms <= 0.0 {
        return 0.0;
    }
    elapsed_ms.rem_euclid(period_ms) / period_ms
}

fn clamp_ratio(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Semantic color tone for [`Progress`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProgressTone {
    /// Theme accent (`theme.colors.accent`).
    #[default]
    Accent,
    /// Completion / positive status (`theme.colors.success`).
    Success,
    /// Caution / degraded status (`theme.colors.warning`).
    Warning,
    /// Error / failure status (`theme.colors.error`).
    Error,
}

impl ProgressTone {
    /// Returns the fill color for this tone from `theme`.
    pub const fn color(self, theme: &Theme) -> Rgba {
        match self {
            Self::Accent => theme.colors.accent,
            Self::Success => theme.colors.success,
            Self::Warning => theme.colors.warning,
            Self::Error => theme.colors.error,
        }
    }
}

/// Visual presentation of [`Progress`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProgressKind {
    /// Horizontal linear track and fill bar.
    #[default]
    Bar,
    /// Circular track and swept arc.
    Ring,
}

/// Computes `(start, width)` in `0.0..=1.0` for an indeterminate [`ProgressKind::Bar`] at
/// `elapsed_ms` within the [`PROGRESS_INDETERMINATE_PERIOD_MS`] (`1400 ms`) cycle.
///
/// The returned `start` and `width` always satisfy `0.0 <= start <= 1.0`, `0.0 <= width <= 1.0`,
/// and `start + width <= 1.0`.
///
/// ```
/// use mk_ui::progress::{PROGRESS_INDETERMINATE_PERIOD_MS, progress_indeterminate_bar_at};
///
/// let (s0, w0) = progress_indeterminate_bar_at(0.0);
/// assert!((0.0..=1.0).contains(&s0) && (0.0..=1.0).contains(&w0));
/// let (sm, wm) = progress_indeterminate_bar_at(PROGRESS_INDETERMINATE_PERIOD_MS * 0.5);
/// assert!(wm > 0.3 && sm + wm <= 1.0 + 1e-6);
/// ```
pub fn progress_indeterminate_bar_at(elapsed_ms: f32) -> (f32, f32) {
    let phase = normalized_phase(elapsed_ms, PROGRESS_INDETERMINATE_PERIOD_MS);
    let eased = INDETERMINATE_EASE.solve(phase).clamp(0.0, 1.0);
    let raw_start = -INDETERMINATE_BAR_WIDTH + (1.0 + INDETERMINATE_BAR_WIDTH) * eased;
    let raw_end = raw_start + INDETERMINATE_BAR_WIDTH;
    let start = raw_start.clamp(0.0, 1.0);
    let end = raw_end.clamp(0.0, 1.0);
    let width = (end - start).clamp(0.0, 1.0 - start);
    (start, width)
}

/// Computes `(start_rad, sweep_rad)` for an indeterminate [`ProgressKind::Ring`] arc at
/// `elapsed_ms` within the [`PROGRESS_INDETERMINATE_PERIOD_MS`] (`1400 ms`) cycle.
///
/// ```
/// use std::f32::consts::TAU;
/// use mk_ui::progress::{PROGRESS_INDETERMINATE_PERIOD_MS, progress_indeterminate_ring_at};
///
/// let (start, sweep) = progress_indeterminate_ring_at(PROGRESS_INDETERMINATE_PERIOD_MS * 0.25);
/// assert!(start.is_finite());
/// assert!(sweep > 0.0 && sweep < TAU);
/// ```
pub fn progress_indeterminate_ring_at(elapsed_ms: f32) -> (f32, f32) {
    let phase = normalized_phase(elapsed_ms, PROGRESS_INDETERMINATE_PERIOD_MS);
    let base_spin = phase * 1.5 * TAU;
    let min_sweep = 0.20 * TAU;
    let extra_sweep = 0.50 * TAU;
    let (head, tail) = if phase < 0.5 {
        let u = INDETERMINATE_EASE.solve(phase * 2.0).clamp(0.0, 1.0);
        (u * extra_sweep, 0.0)
    } else {
        let u = INDETERMINATE_EASE
            .solve((phase - 0.5) * 2.0)
            .clamp(0.0, 1.0);
        (extra_sweep, u * extra_sweep)
    };
    let start_rad = -FRAC_PI_2 + base_spin + tail;
    let sweep_rad = min_sweep + (head - tail);
    (start_rad, sweep_rad)
}

struct ProgressValueState {
    tween: Tween<f32>,
    prev_value: f32,
    prev_prev_value: f32,
    colliding: bool,
    was_indeterminate: bool,
}

/// Continuous progress indicator (`Bar` or `Ring`), determinate (`0.0..=1.0`) or indeterminate.
#[derive(IntoElement)]
pub struct Progress {
    id: Option<ElementId>,
    theme: Theme,
    kind: ProgressKind,
    tone: ProgressTone,
    value: f32,
    indeterminate: bool,
    height: Pixels,
    size: Pixels,
    stroke_width: Pixels,
    show_value: bool,
    track_color: Option<Rgba>,
}

impl Progress {
    /// Creates a determinate linear progress bar with `value` clamped to `0.0..=1.0`.
    pub fn bar(theme: &Theme, value: f32) -> Self {
        Self {
            id: None,
            theme: *theme,
            kind: ProgressKind::Bar,
            tone: ProgressTone::default(),
            value: clamp_ratio(value),
            indeterminate: false,
            height: px(DEFAULT_BAR_HEIGHT),
            size: px(DEFAULT_RING_SIZE),
            stroke_width: px(DEFAULT_RING_STROKE),
            show_value: false,
            track_color: None,
        }
    }

    /// Assigns a stable [`ElementId`] so multiple [`Progress`] widgets keep independent
    /// value-transition state across updates.
    #[must_use]
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Creates a determinate circular progress ring with `value` clamped to `0.0..=1.0`.
    pub fn ring(theme: &Theme, value: f32) -> Self {
        Self::bar(theme, value).kind(ProgressKind::Ring)
    }

    /// Creates an indeterminate progress indicator (`ProgressKind::Bar` by default; chain
    /// `.kind(ProgressKind::Ring)` for a spinning ring).
    pub fn indeterminate(theme: &Theme) -> Self {
        Self::bar(theme, 0.0).with_indeterminate(true)
    }

    /// Sets whether this indicator renders as a linear bar or a circular ring.
    #[must_use]
    pub fn kind(mut self, kind: ProgressKind) -> Self {
        self.kind = kind;
        self
    }

    /// Sets the semantic fill tone (default [`ProgressTone::Accent`]).
    #[must_use]
    pub fn tone(mut self, tone: ProgressTone) -> Self {
        self.tone = tone;
        self
    }

    /// Toggles indeterminate mode (`true` ignores the numeric value and animates continuously).
    #[doc(alias = "indeterminate")]
    #[must_use]
    pub fn with_indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    /// Sets the track height for [`ProgressKind::Bar`] (default `6 px`).
    #[must_use]
    pub fn height(mut self, height: Pixels) -> Self {
        self.height = height;
        self
    }

    /// Sets the outer diameter for [`ProgressKind::Ring`] (default `32 px`).
    #[must_use]
    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// Sets the stroke thickness for [`ProgressKind::Ring`] (default `3 px`).
    #[must_use]
    pub fn stroke_width(mut self, stroke_width: Pixels) -> Self {
        self.stroke_width = stroke_width;
        self
    }

    /// Displays the rounded percentage beside the bar or centered inside the ring (ignored when
    /// indeterminate).
    #[must_use]
    pub fn show_value(mut self, show: bool) -> Self {
        self.show_value = show;
        self
    }

    /// Overrides the track background color (default `theme.colors.surface_3`).
    #[must_use]
    pub fn track_color(mut self, color: Rgba) -> Self {
        self.track_color = Some(color);
        self
    }
}

fn circle_point(centre: Point<Pixels>, radius: f32, angle_rad: f32) -> Point<Pixels> {
    let (sin, cos) = angle_rad.sin_cos();
    point(centre.x + px(radius * cos), centre.y + px(radius * sin))
}

fn paint_circle_stroke(
    window: &mut Window,
    centre: Point<Pixels>,
    radius: f32,
    stroke_w: f32,
    color: Rgba,
) {
    let mut builder = PathBuilder::stroke(px(stroke_w));
    for i in 0..RING_SEGMENTS {
        let angle = -FRAC_PI_2 + TAU * (i as f32 / RING_SEGMENTS as f32);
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
}

fn paint_arc_stroke(
    window: &mut Window,
    centre: Point<Pixels>,
    radius: f32,
    stroke_w: f32,
    start_rad: f32,
    sweep_rad: f32,
    color: Rgba,
) {
    if sweep_rad <= 1e-4 {
        return;
    }
    if sweep_rad >= TAU - 1e-4 {
        paint_circle_stroke(window, centre, radius, stroke_w, color);
        return;
    }

    let steps = ((sweep_rad / TAU) * RING_SEGMENTS as f32).ceil().max(4.0) as usize;
    let mut builder = PathBuilder::stroke(px(stroke_w));
    for i in 0..=steps {
        let angle = start_rad + sweep_rad * (i as f32 / steps as f32);
        let pt = circle_point(centre, radius, angle);
        if i == 0 {
            builder.move_to(pt);
        } else {
            builder.line_to(pt);
        }
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }

    // Smooth round end-caps matching the stroke diameter.
    let cap_r = px(stroke_w * 0.5);
    let cap_size = size(px(stroke_w), px(stroke_w));
    for angle in [start_rad, start_rad + sweep_rad] {
        let pt = circle_point(centre, radius, angle);
        window.paint_quad(quad(
            Bounds::centered_at(pt, cap_size),
            cap_r,
            color,
            px(0.0),
            transparent_black(),
            BorderStyle::default(),
        ));
    }
}

impl RenderOnce for Progress {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let fill_color = self.tone.color(&self.theme);
        let track_color = self.track_color.unwrap_or(c.surface_3);
        let indeterminate = self.indeterminate;
        let target_value = self.value;

        let has_explicit_id = self.id.is_some();
        let state_key = match self.id {
            Some(id) => ElementId::NamedChild(Box::new(id), SharedString::new_static("prog-val")),
            None => match self.kind {
                ProgressKind::Bar => ElementId::Name(SharedString::new_static("mk-progress-bar")),
                ProgressKind::Ring => ElementId::Name(SharedString::new_static("mk-progress-ring")),
            },
        };
        let state = window.use_keyed_state(state_key, cx, |_, _| ProgressValueState {
            tween: Tween::new(target_value),
            prev_value: target_value,
            prev_prev_value: target_value,
            colliding: false,
            was_indeterminate: indeterminate,
        });
        let value = state.update(cx, |st, _| {
            if indeterminate {
                st.was_indeterminate = true;
                st.prev_value = target_value;
                st.prev_prev_value = target_value;
                st.tween.set(target_value);
                return target_value;
            }
            if st.was_indeterminate {
                st.was_indeterminate = false;
                st.prev_value = target_value;
                st.prev_prev_value = target_value;
                st.tween.set(target_value);
            } else if (st.prev_value - target_value).abs() > 1e-5 {
                if !has_explicit_id && (target_value - st.prev_prev_value).abs() <= 1e-5 {
                    st.colliding = true;
                }
                st.prev_prev_value = std::mem::replace(&mut st.prev_value, target_value);
                if motion::reduced_motion() || st.colliding {
                    st.tween.set(target_value);
                } else {
                    st.tween
                        .to(target_value, PROGRESS_VALUE_DURATION, ease::SWATCH);
                }
            } else {
                st.prev_prev_value = st.prev_value;
                if motion::reduced_motion() && st.tween.is_running() {
                    st.tween.set(target_value);
                }
            }
            st.tween.tick(window).clamp(0.0, 1.0)
        });

        match self.kind {
            ProgressKind::Bar => {
                let height = self.height.max(px(1.0));
                let radius = height * 0.5;
                let track = div()
                    .flex_1()
                    .min_w_0()
                    .h(height)
                    .rounded(radius)
                    .bg(track_color)
                    .overflow_hidden()
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, (), window, _| {
                                let bw = f32::from(bounds.size.width);
                                let bh = f32::from(bounds.size.height);
                                if bw <= 0.0 || bh <= 0.0 {
                                    return;
                                }
                                let (start, width, paint_color) = if indeterminate {
                                    if motion::reduced_motion() {
                                        let static_fill = Rgba {
                                            a: fill_color.a * 0.65,
                                            ..fill_color
                                        };
                                        (0.0, INDETERMINATE_BAR_WIDTH, static_fill)
                                    } else {
                                        let (s, w) = progress_indeterminate_bar_at(
                                            indeterminate_elapsed_ms(),
                                        );
                                        motion::request_frame(window);
                                        (s, w, fill_color)
                                    }
                                } else {
                                    (0.0, value, fill_color)
                                };

                                let seg_w = bw * width;
                                if seg_w <= 0.0 {
                                    return;
                                }
                                let seg_x = bounds.origin.x + px(bw * start);
                                window.paint_quad(quad(
                                    Bounds::new(
                                        point(seg_x, bounds.origin.y),
                                        size(px(seg_w), bounds.size.height),
                                    ),
                                    radius,
                                    paint_color,
                                    px(0.0),
                                    transparent_black(),
                                    BorderStyle::default(),
                                ));
                            },
                        )
                        .size_full(),
                    );

                if self.show_value && !indeterminate {
                    let pct = format!("{:.0}%", value * 100.0);
                    let label_color = if value >= 1.0 { c.text } else { c.muted };
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .child(track)
                        .child(
                            div()
                                .flex_none()
                                .whitespace_nowrap()
                                .text_size(px(self.theme.typography.ui_size_sm))
                                .line_height(px(16.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(label_color)
                                .child(pct),
                        )
                        .into_any_element()
                } else {
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .child(track)
                        .into_any_element()
                }
            }
            ProgressKind::Ring => {
                let ring_size = self.size.max(px(8.0));
                let stroke_w = f32::from(self.stroke_width)
                    .max(1.0)
                    .min(f32::from(ring_size) * 0.45);

                let ring_canvas = canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let min_dim =
                            f32::from(bounds.size.width).min(f32::from(bounds.size.height));
                        let radius = ((min_dim - stroke_w) * 0.5).max(1.0);
                        let centre = bounds.center();
                        paint_circle_stroke(window, centre, radius, stroke_w, track_color);

                        let (start_rad, sweep_rad) = if indeterminate {
                            if motion::reduced_motion() {
                                (-FRAC_PI_2, TAU * 0.35)
                            } else {
                                motion::request_frame(window);
                                progress_indeterminate_ring_at(indeterminate_elapsed_ms())
                            }
                        } else {
                            (-FRAC_PI_2, value * TAU)
                        };

                        paint_arc_stroke(
                            window, centre, radius, stroke_w, start_rad, sweep_rad, fill_color,
                        );
                    },
                )
                .size_full();

                let mut container = div()
                    .relative()
                    .flex_none()
                    .size(ring_size)
                    .child(ring_canvas);

                if self.show_value && !indeterminate {
                    let font_sz = (f32::from(ring_size) * 0.25).clamp(8.5, 14.0);
                    let line_h = (font_sz * 1.25).ceil();
                    let pct = format!("{:.0}%", value * 100.0);
                    container = container.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .text_size(px(font_sz))
                                    .line_height(px(line_h))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(c.text)
                                    .child(pct),
                            ),
                    );
                }

                container.into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame,
    };
    use crate::testing::open_window;

    #[test]
    fn value_is_clamped_and_sanitized() {
        let t = Theme::dark();
        assert_eq!(Progress::bar(&t, -0.5).value, 0.0);
        assert_eq!(Progress::bar(&t, 0.42).value, 0.42);
        assert_eq!(Progress::bar(&t, 2.5).value, 1.0);
        assert_eq!(Progress::bar(&t, f32::NAN).value, 0.0);
        assert_eq!(Progress::bar(&t, f32::INFINITY).value, 0.0);
        assert_eq!(Progress::ring(&t, -1.0).value, 0.0);
        assert_eq!(Progress::ring(&t, 1.8).value, 1.0);
    }

    #[test]
    fn tone_maps_semantic_theme_colors() {
        for theme in [Theme::dark(), Theme::light(), Theme::oled()] {
            assert_eq!(ProgressTone::Accent.color(&theme), theme.colors.accent);
            assert_eq!(ProgressTone::Success.color(&theme), theme.colors.success);
            assert_eq!(ProgressTone::Warning.color(&theme), theme.colors.warning);
            assert_eq!(ProgressTone::Error.color(&theme), theme.colors.error);
        }
        assert_eq!(ProgressTone::default(), ProgressTone::Accent);
    }

    #[test]
    fn progress_indeterminate_bar_at_stays_in_unit_range() {
        for step in 0..=28 {
            let ms = step as f32 * 50.0;
            let (start, width) = progress_indeterminate_bar_at(ms);
            assert!((0.0..=1.0).contains(&start), "ms={ms} start={start}");
            assert!((0.0..=1.0).contains(&width), "ms={ms} width={width}");
            assert!(
                start + width <= 1.0 + 1e-5,
                "ms={ms} start={start} width={width}"
            );
        }

        let (sm, wm) = progress_indeterminate_bar_at(PROGRESS_INDETERMINATE_PERIOD_MS * 0.5);
        assert!((wm - INDETERMINATE_BAR_WIDTH).abs() < 1e-4, "wm={wm}");
        assert!((sm - 0.31).abs() < 1e-4, "sm={sm}");

        // Periodic across cycle boundary and negative inputs.
        let (sa, wa) = progress_indeterminate_bar_at(350.0);
        let (sb, wb) = progress_indeterminate_bar_at(350.0 + PROGRESS_INDETERMINATE_PERIOD_MS);
        let (sc, wc) = progress_indeterminate_bar_at(350.0 - PROGRESS_INDETERMINATE_PERIOD_MS);
        assert!((sa - sb).abs() < 1e-5 && (wa - wb).abs() < 1e-5);
        assert!((sa - sc).abs() < 1e-5 && (wa - wc).abs() < 1e-5);
    }

    #[test]
    fn progress_indeterminate_ring_at_is_continuous_and_bounded() {
        let mut prev_start = None;
        for step in 0..=28 {
            let ms = step as f32 * 50.0;
            let (start, sweep) = progress_indeterminate_ring_at(ms);
            assert!(start.is_finite());
            assert!(sweep > 0.0 && sweep < TAU, "ms={ms} sweep={sweep}");
            if step < 28
                && let Some(prev) = prev_start
            {
                assert!(start >= prev, "start must advance monotonically");
            }
            prev_start = Some(start);
        }

        // Start angle at t=0 and t=1400 wraps cleanly modulo TAU with matching sweep.
        let (s0, w0) = progress_indeterminate_ring_at(0.0);
        let (s_end, w_end) =
            progress_indeterminate_ring_at(PROGRESS_INDETERMINATE_PERIOD_MS - 0.01);
        assert!((s0.rem_euclid(TAU) - s_end.rem_euclid(TAU)).abs() < 1e-2);
        assert!((w0 - w_end).abs() < 1e-2);
    }

    struct ProgressHost {
        indeterminate: bool,
        kind: ProgressKind,
    }

    impl Render for ProgressHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let el = if self.indeterminate {
                Progress::indeterminate(&t).kind(self.kind)
            } else {
                Progress::bar(&t, 0.6).kind(self.kind).show_value(true)
            };
            let root = div()
                .w(px(360.0))
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(el)
                .child(Progress::ring(&t, 0.75).size(px(40.0)).show_value(true));
            mark(root, BoxKind::Region, "progress-root", false)
        }
    }

    #[gpui::test]
    fn determinate_and_reduced_motion_request_zero_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        for kind in [ProgressKind::Bar, ProgressKind::Ring] {
            let (_v, vcx) = open_window(cx, move |_, _| ProgressHost {
                indeterminate: false,
                kind,
            });
            assert_idle(vcx);
        }

        let _r = reduced_motion_override(true);
        for kind in [ProgressKind::Bar, ProgressKind::Ring] {
            let (_v, vcx) = open_window(cx, move |_, _| ProgressHost {
                indeterminate: true,
                kind,
            });
            assert_idle(vcx);
        }
    }

    #[gpui::test]
    fn determinate_value_transitions_smoothly_and_settles_idle(cx: &mut TestAppContext) {
        struct DynamicHost {
            value: f32,
            kind: ProgressKind,
        }

        impl Render for DynamicHost {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let t = Theme::dark();
                Progress::bar(&t, self.value)
                    .id("dyn-prog")
                    .kind(self.kind)
                    .show_value(true)
            }
        }

        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        for kind in [ProgressKind::Bar, ProgressKind::Ring] {
            let (view, vcx) = open_window(cx, move |_, _| DynamicHost { value: 0.2, kind });
            assert_idle(vcx);

            view.update(vcx, |h, cx| {
                h.value = 0.8;
                cx.notify();
            });
            let probe = FrameProbe::start();
            render_frame(vcx);
            assert!(
                probe.requested() > 0,
                "determinate {kind:?} value change must animate"
            );

            crate::motion::testing::advance(std::time::Duration::from_millis(350));
            let mid_probe = FrameProbe::start();
            render_frame(vcx);
            assert!(mid_probe.requested() > 0);

            crate::motion::testing::advance(std::time::Duration::from_millis(350));
            render_frame(vcx);
            assert_idle(vcx);
        }

        // Under reduced motion, value updates request zero frames.
        let _r = reduced_motion_override(true);
        let (view, vcx) = open_window(cx, |_, _| DynamicHost {
            value: 0.1,
            kind: ProgressKind::Bar,
        });
        assert_idle(vcx);
        let probe = FrameProbe::start();
        view.update(vcx, |h, cx| {
            h.value = 0.9;
            cx.notify();
        });
        render_frame(vcx);
        probe.assert_none("determinate Progress under reduced motion");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn indeterminate_requests_frames_when_painted(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        for kind in [ProgressKind::Bar, ProgressKind::Ring] {
            let (_v, vcx) = open_window(cx, move |_, _| ProgressHost {
                indeterminate: true,
                kind,
            });
            let probe = FrameProbe::start();
            render_frame(vcx);
            assert!(
                probe.requested() > 0,
                "indeterminate {kind:?} must request frames while painted"
            );
        }
    }

    #[gpui::test]
    fn layout_audit_passes_for_progress_variants(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (_v, vcx) = open_window(cx, |_, _| ProgressHost {
            indeterminate: false,
            kind: ProgressKind::Bar,
        });
        for width in [360.0, 620.0] {
            let frame = measure(vcx, width, 240.0);
            let mut bad = Vec::new();
            let at = |what: &str| format!("w={width}: {what}");
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "progress-root", &["progress-root"], &mut bad);
            assert!(bad.is_empty(), "{bad:?}");
        }
    }
}
