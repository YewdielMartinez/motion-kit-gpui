//! Continuous linear and circular progress indicators: [`Progress`] (desktop parity for web
//! `.mk-progress` / `MetricsRing`).
//!
//! Use [`Progress`] for deterministic ratios (`0.0..=1.0`) or continuous indeterminate activity
//! (linear bar or circular ring). For pixel-art segmented quotas without numeric readouts, see
//! [`DitherMeter`](crate::DitherMeter).
//!
//! Look (`progress.css`): a `10 px` fully rounded bar or a `72 px` ring (stroke `5/48` of its
//! size, starting at 12 o'clock, round caps) on a `surface_3` track (`--mk-surface-4`); the accent
//! only for the value; the value (`42 %`) beside the bar in `muted` (`text` once complete) or
//! inside the ring at `0.24 x` size.
//!
//! The value domain is `0.0..=1.0` by default. [`Progress::range`] maps another domain onto the
//! track (the web `min`/`max`, e.g. `range(0.0, 60.0)`), and [`Progress::format_value`] replaces
//! the default `42 %` text (the web `formatValue(value, ratio)`).
//!
//! # Motion & idle guarantees
//!
//! - **Determinate**: a value change glides over [`PROGRESS_VALUE_DURATION`] (`700 ms`,
//!   `ease::SWATCH`; [`Progress::duration`] overrides it, `0` jumps) and the figure rolls
//!   (`rollDigits`, up or down with the change). Going up, a light flashes at the head of the bar
//!   (`opacity 1 -> 0`, `scale .4 -> 1.6`, 600 ms `power2.out`); the ring breathes (`scale 1.06`
//!   up / `0.95` down `-> 1`, 500 ms `CLICK`).
//!   Reaching the maximum fires a small [`Burst`] (6 pairs, 22 px; `progress/engine.ts:145-152`).
//!   The first render does not animate. **0 frames** at rest.
//! - **Indeterminate**: the bar sweeps a 38 % segment from `-100 %` to `265 %` of its own width
//!   in 1.4 s (`cubic-bezier(.65,0,.35,1)`); the ring spins a quarter arc linearly every 1.1 s
//!   (`progress.css:106`). Both are activity loops ([`motion::loop_frame`]): frames only while
//!   painted. Under [`motion::reduced_motion()`] the bar is a still 38 % segment at 55 % opacity,
//!   the ring a still quarter arc, and **0 frames** are requested.
//!
//! ```
//! use gpui::px;
//! use mk_theme::Theme;
//! use mk_ui::progress::{Progress, ProgressKind, ProgressTone};
//!
//! let theme = Theme::dark();
//! let bar = Progress::bar(&theme, 65.0)
//!     .tone(ProgressTone::Success)
//!     .show_value(true);
//! let ring = Progress::ring(&theme, 42.0).size(px(48.0)).show_value(true);
//! let busy = Progress::indeterminate(&theme).kind(ProgressKind::Ring);
//! # let _ = (bar, ring, busy);
//! ```

use std::f32::consts::{FRAC_PI_2, TAU};
use std::time::{Duration, Instant};

use gpui::{
    App, BorderStyle, Bounds, ElementId, FontWeight, Hsla, IntoElement, Pixels, RenderOnce, Rgba,
    SharedString, Window, canvas, div, point, prelude::*, px, quad, size, transparent_black,
};
use mk_theme::{
    Theme,
    motion::{CubicBezier, ease, gsap},
};

use crate::motion::{self, Burst, RollDirection, RollingText, Tween};
use crate::paint::{circle_point, paint_arc, paint_disc, paint_ring, rgba_bits};

/// Cycle of the indeterminate bar sweep (`mk-progress-slide 1.4s`, `progress.css:60`).
pub const PROGRESS_SLIDE_PERIOD: Duration = Duration::from_millis(1400);

/// Turn of the indeterminate ring (`mk-progress-spin 1.1s linear`, `progress.css:106`).
pub const PROGRESS_SPIN_PERIOD: Duration = Duration::from_millis(1100);

/// Duration of determinate value transitions (`700 ms`, `ease::SWATCH`, `progress/engine.ts:63`).
pub const PROGRESS_VALUE_DURATION: Duration = motion::duration::SLOW;

/// The head light of the bar (`progress/engine.ts:149`: 600 ms `power2.out`).
const HEAD_DURATION: Duration = Duration::from_millis(600);
/// The ring breath (`progress/engine.ts:150`: 500 ms `CLICK`).
const BREATH_DURATION: Duration = Duration::from_millis(500);

/// `--mk-progress-height` (`progress.css:4`).
const DEFAULT_BAR_HEIGHT: f32 = 10.0;
/// `--mk-progress-size: 4.5rem` (`progress.css:5`).
const DEFAULT_RING_SIZE: f32 = 72.0;
/// Ring stroke as a share of the ring (`RING_STROKE / RING_SIZE = 5 / 48`, `engine.ts:41-42`).
const RING_STROKE_RATIO: f32 = 5.0 / 48.0;
/// Gap between bar and value (`0.875rem`, `progress.css:17`).
const VALUE_GAP: f32 = 14.0;
/// `min-width: 4.5ch` of the value at 14 px.
const VALUE_MIN_WIDTH: f32 = 38.0;
/// `.mk-progress [data-mk-part='value']` font size of the linear variant (`0.875rem`).
const BAR_VALUE_SIZE: f32 = 14.0;
/// Ring figure size as a share of the ring (`font-size: calc(size * 0.24)`).
const RING_VALUE_RATIO: f32 = 0.24;
/// Radius of the head light's gradient as a share of its box (`radial-gradient(circle, ...
/// transparent 70%)` with the default farthest-corner size: `0.7 / sqrt(2)` of the side).
const HEAD_GRADIENT_RADIUS: f32 = 0.7 * std::f32::consts::FRAC_1_SQRT_2;
const INDETERMINATE_BAR_WIDTH: f32 = 0.38;
/// The segment travels to `translate: 265%` of its own width (`progress.css:121`).
const INDETERMINATE_BAR_TRAVEL: f32 = 3.65;
const INDETERMINATE_EASE: CubicBezier = CubicBezier::new(0.65, 0.0, 0.35, 1.0);
/// Arc of the indeterminate ring (`CIRCUMFERENCE * 0.25`, `engine.ts:117`).
const INDETERMINATE_RING_SWEEP: f32 = 0.25 * TAU;
/// Opacity of the still indeterminate bar under reduced motion (`progress.css:140`).
const REDUCED_INDETERMINATE_ALPHA: f32 = 0.55;

fn clamp_ratio(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn wrap_phase(phase: f32) -> f32 {
    if phase.is_finite() {
        phase.rem_euclid(1.0)
    } else {
        0.0
    }
}

/// The value text: the rounded percentage, `42 %` (`progress/engine.ts:110`).
fn value_label(ratio: f32) -> String {
    format!("{} %", (ratio * 100.0).round() as i32)
}

/// Custom value text: receives the value in the domain of [`Progress::range`] and its ratio.
type ValueFormat = Box<dyn Fn(f32, f32) -> String>;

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

/// `(start, width)` in `0.0..=1.0` of the indeterminate [`ProgressKind::Bar`] segment at `phase`
/// (`0..1`) of its [`PROGRESS_SLIDE_PERIOD`]: a 38 % segment translated from `-100 %` to `265 %`
/// of its width with `cubic-bezier(.65,0,.35,1)`, clipped to the track.
///
/// ```
/// use mk_ui::progress::progress_indeterminate_bar_at;
///
/// let (s0, w0) = progress_indeterminate_bar_at(0.0);
/// assert_eq!((s0, w0), (0.0, 0.0)); // still left of the track
/// let (sm, wm) = progress_indeterminate_bar_at(0.5);
/// assert!(wm > 0.3 && sm + wm <= 1.0 + 1e-6);
/// ```
pub fn progress_indeterminate_bar_at(phase: f32) -> (f32, f32) {
    let eased = INDETERMINATE_EASE.solve(wrap_phase(phase)).clamp(0.0, 1.0);
    let raw_start = INDETERMINATE_BAR_WIDTH * (-1.0 + INDETERMINATE_BAR_TRAVEL * eased);
    let start = raw_start.clamp(0.0, 1.0);
    let end = (raw_start + INDETERMINATE_BAR_WIDTH).clamp(0.0, 1.0);
    (start, (end - start).max(0.0))
}

/// `(start_rad, sweep_rad)` of the indeterminate [`ProgressKind::Ring`] at `phase` (`0..1`) of
/// its [`PROGRESS_SPIN_PERIOD`]: a quarter arc turning linearly from 12 o'clock.
///
/// ```
/// use std::f32::consts::{FRAC_PI_2, TAU};
/// use mk_ui::progress::progress_indeterminate_ring_at;
///
/// let (start, sweep) = progress_indeterminate_ring_at(0.25);
/// assert!(start.abs() < 1e-5); // a quarter turn past 12 o'clock
/// assert!((sweep - TAU / 4.0).abs() < 1e-5);
/// assert!((progress_indeterminate_ring_at(0.0).0 + FRAC_PI_2).abs() < 1e-5);
/// ```
pub fn progress_indeterminate_ring_at(phase: f32) -> (f32, f32) {
    (
        -FRAC_PI_2 + wrap_phase(phase) * TAU,
        INDETERMINATE_RING_SWEEP,
    )
}

/// `(opacity, scale)` of the head light `t` (`0..=1`, linear) into its 600 ms flash.
fn head_light_at(t: f32) -> (f32, f32) {
    let e = gsap::POWER2_OUT.solve(t.clamp(0.0, 1.0));
    (1.0 - e, 0.4 + 1.2 * e)
}

/// Ring scale `t` (`0..=1`, linear) into a breath that started at `from`.
fn breath_scale_at(from: f32, t: f32) -> f32 {
    from + (1.0 - from) * ease::CLICK.solve(t.clamp(0.0, 1.0))
}

struct ProgressValueState {
    tween: Tween<f32>,
    prev_value: f32,
    prev_prev_value: f32,
    colliding: bool,
    was_indeterminate: bool,
    label: RollingText,
    label_key: (u32, u32),
    head_at: Option<Instant>,
    breath: Option<(Instant, f32)>,
    burst_at: Option<Instant>,
}

/// Continuous progress indicator (`Bar` or `Ring`), determinate (`0.0..=1.0`) or indeterminate.
#[derive(IntoElement)]
pub struct Progress {
    id: Option<ElementId>,
    theme: Theme,
    kind: ProgressKind,
    tone: ProgressTone,
    /// Value in the domain `min..=max` (finite; out-of-range values are clamped on read).
    value: f32,
    min: f32,
    max: f32,
    format: Option<ValueFormat>,
    duration: Duration,
    indeterminate: bool,
    height: Pixels,
    size: Pixels,
    stroke_width: Option<Pixels>,
    show_value: bool,
    track_color: Option<Rgba>,
}

impl Progress {
    /// Creates a determinate linear progress bar with `value` in `0.0..=100.0`, like the web
    /// default (`min = 0`, `max = 100`). Use [`bar_ratio`](Self::bar_ratio) for a `0.0..=1.0`
    /// value, or [`range`](Self::range) for any other domain.
    pub fn bar(theme: &Theme, value: f32) -> Self {
        Self::bar_ratio(theme, value).range(0.0, 100.0)
    }

    /// Creates a determinate linear progress bar with `value` as a ratio in `0.0..=1.0`.
    pub fn bar_ratio(theme: &Theme, value: f32) -> Self {
        Self {
            id: None,
            theme: *theme,
            kind: ProgressKind::Bar,
            tone: ProgressTone::default(),
            value: if value.is_finite() { value } else { 0.0 },
            min: 0.0,
            max: 1.0,
            format: None,
            duration: PROGRESS_VALUE_DURATION,
            indeterminate: false,
            height: px(DEFAULT_BAR_HEIGHT),
            size: px(DEFAULT_RING_SIZE),
            stroke_width: None,
            show_value: false,
            track_color: None,
        }
    }

    /// The fill ratio `0.0..=1.0` of the current value within the domain.
    pub fn ratio(&self) -> f32 {
        clamp_ratio((self.value - self.min) / (self.max - self.min))
    }

    /// Maps the value domain onto the track (web `min` / `max`). Ignored unless both are finite
    /// and `max > min`. The value is kept and re-clamped into the new domain.
    #[must_use]
    pub fn range(mut self, min: f32, max: f32) -> Self {
        if min.is_finite() && max.is_finite() && max > min {
            self.min = min;
            self.max = max;
        }
        self
    }

    /// Replaces the default `42 %` text. `format(value, ratio)` receives the value in the
    /// [`range`](Self::range) domain (clamped) and its `0.0..=1.0` ratio (web `formatValue`).
    #[must_use]
    pub fn format_value(mut self, format: impl Fn(f32, f32) -> String + 'static) -> Self {
        self.format = Some(Box::new(format));
        self
    }

    /// Sets the glide duration of determinate changes (web `duration`, default `700 ms`).
    /// [`Duration::ZERO`] jumps.
    #[must_use]
    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = duration;
        self
    }

    /// The text shown for the current value (custom format or the default percentage).
    fn label_text(&self) -> String {
        let ratio = self.ratio();
        let value = self.value.clamp(self.min, self.max);
        match &self.format {
            Some(format) => format(value, ratio),
            None => value_label(ratio),
        }
    }

    /// Assigns a stable [`ElementId`] so multiple [`Progress`] widgets keep independent
    /// value-transition state across updates.
    #[must_use]
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Creates a determinate circular progress ring with `value` in `0.0..=100.0` (web default).
    pub fn ring(theme: &Theme, value: f32) -> Self {
        Self::bar(theme, value).kind(ProgressKind::Ring)
    }

    /// Creates a determinate circular progress ring with `value` as a ratio in `0.0..=1.0`.
    pub fn ring_ratio(theme: &Theme, value: f32) -> Self {
        Self::bar_ratio(theme, value).kind(ProgressKind::Ring)
    }

    /// Creates an indeterminate progress indicator (`ProgressKind::Bar` by default; chain
    /// `.kind(ProgressKind::Ring)` for a spinning ring).
    pub fn indeterminate(theme: &Theme) -> Self {
        Self::bar_ratio(theme, 0.0).with_indeterminate(true)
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

    /// Sets the track height for [`ProgressKind::Bar`] (default `10 px`).
    #[must_use]
    pub fn height(mut self, height: Pixels) -> Self {
        self.height = height;
        self
    }

    /// Sets the outer diameter for [`ProgressKind::Ring`] (default `72 px`).
    #[must_use]
    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// Sets the stroke thickness for [`ProgressKind::Ring`] (default `5/48` of the size, the web
    /// viewBox stroke: `7.5 px` at `72 px`).
    #[must_use]
    pub fn stroke_width(mut self, stroke_width: Pixels) -> Self {
        self.stroke_width = Some(stroke_width);
        self
    }

    /// Displays the rounded percentage beside the bar or centered inside the ring (ignored when
    /// indeterminate).
    #[must_use]
    pub fn show_value(mut self, show: bool) -> Self {
        self.show_value = show;
        self
    }

    /// Overrides the track background color (default `theme.colors.surface_3`, the web
    /// `--mk-surface-4` step).
    #[must_use]
    pub fn track_color(mut self, color: Rgba) -> Self {
        self.track_color = Some(color);
        self
    }
}

/// The head light: `radial-gradient(circle, mix(fill 70 %, white) 0 %, transparent 70 %)`
/// approximated by stacked discs whose alpha falls linearly to 0 at 70 % of the radius.
fn paint_head_light(window: &mut Window, cx: f32, cy: f32, diameter: f32, color: Rgba, alpha: f32) {
    const RINGS: usize = 6;
    if alpha <= 0.001 || diameter <= 0.0 {
        return;
    }
    let outer = diameter * HEAD_GRADIENT_RADIUS;
    let step_alpha = alpha / RINGS as f32;
    for k in (0..RINGS).rev() {
        let r = outer * (k + 1) as f32 / RINGS as f32;
        let ring_color = Rgba {
            a: color.a * step_alpha,
            ..color
        };
        paint_disc(window, cx, cy, r, ring_color);
    }
}

/// `color-mix(in srgb, c (1 - white), white)`.
fn mix_white(c: Rgba, white: f32) -> Rgba {
    let k = white.clamp(0.0, 1.0);
    Rgba {
        r: c.r + (1.0 - c.r) * k,
        g: c.g + (1.0 - c.g) * k,
        b: c.b + (1.0 - c.b) * k,
        a: c.a,
    }
}

/// What one render of a determinate [`Progress`] paints besides the value.
struct ProgressFrame {
    value: f32,
    head: Option<f32>,
    breath: Option<f32>,
    burst_at: Option<Instant>,
    label: gpui::Div,
}

impl RenderOnce for Progress {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let fill_color = self.tone.color(&self.theme);
        // `--mk-progress-track: var(--mk-surface-4)`, i.e. the 4th surface step (`surface_3`).
        let track_color = self.track_color.unwrap_or(c.surface_3);
        let indeterminate = self.indeterminate;
        let target_value = self.ratio();
        let target_label = self.label_text();
        let duration = self.duration;
        let reduced = motion::reduced_motion();
        let complete = !indeterminate && target_value >= 1.0;

        let ring_size = self.size.max(px(8.0));
        // The web inherits `font-family: var(--mk-font)` (DM Sans) from the root. Its ring figure
        // also uses `letter-spacing: -0.02em`, which gpui 0.2.2 cannot set: the figure keeps the
        // font's default tracking. (`RollingText` already draws every digit at the widest advance,
        // so the web `font-variant-numeric: tabular-nums` holds.)
        let ui_family = self.theme.typography.ui_family;
        let (label_size, label_color) = match self.kind {
            ProgressKind::Bar => (BAR_VALUE_SIZE, if complete { c.text } else { c.muted }),
            ProgressKind::Ring => (f32::from(ring_size) * RING_VALUE_RATIO, c.text),
        };
        let label_key = (rgba_bits(label_color), label_size.to_bits());
        let make_label = move |text: &str| {
            RollingText::new(text)
                .font_family(ui_family)
                .text_size(px(label_size))
                .line_height(px((label_size * 1.25).ceil()))
                .font_weight(FontWeight::MEDIUM)
                .text_color(Hsla::from(label_color))
        };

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
            label: make_label(&target_label),
            label_key,
            head_at: None,
            breath: None,
            burst_at: None,
        });
        let at = motion::now();
        let frame = state.update(cx, |st, _| {
            if st.label_key != label_key {
                st.label = make_label(st.label.text());
                st.label_key = label_key;
            }
            if indeterminate {
                st.was_indeterminate = true;
                st.prev_value = target_value;
                st.prev_prev_value = target_value;
                st.tween.set(target_value);
                st.head_at = None;
                st.breath = None;
                st.burst_at = None;
            } else if st.was_indeterminate {
                st.was_indeterminate = false;
                st.prev_value = target_value;
                st.prev_prev_value = target_value;
                st.tween.set(target_value);
                st.label.jump_to(target_label.clone());
            } else if (st.prev_value - target_value).abs() > 1e-5 {
                if !has_explicit_id && (target_value - st.prev_prev_value).abs() <= 1e-5 {
                    st.colliding = true;
                }
                let previous = st.prev_value;
                st.prev_prev_value = std::mem::replace(&mut st.prev_value, target_value);
                let up = target_value >= previous;
                if reduced || st.colliding || duration.is_zero() {
                    // Reduced motion, a zero duration, or two id-less instances sharing one
                    // state key: the final state at once, no motion.
                    st.tween.set(target_value);
                    st.label.jump_to(target_label.clone());
                    st.head_at = None;
                    st.breath = None;
                    st.burst_at = None;
                } else {
                    st.tween.to(target_value, duration, ease::SWATCH);
                    let dir = if up {
                        RollDirection::Up
                    } else {
                        RollDirection::Down
                    };
                    st.label.set_with(target_label.clone(), dir);
                    if up {
                        st.head_at = Some(at);
                    }
                    st.breath = Some((at, if up { 1.06 } else { 0.95 }));
                    if target_value >= 1.0 && previous < 1.0 {
                        st.burst_at = Some(at);
                    }
                }
            } else {
                st.prev_prev_value = st.prev_value;
                if reduced && st.tween.is_running() {
                    st.tween.set(target_value);
                }
            }
            let value = st.tween.tick(window).clamp(0.0, 1.0);
            let head = st
                .head_at
                .map(|s| motion::progress(s, HEAD_DURATION, at))
                .filter(|t| *t < 1.0);
            if head.is_none() {
                st.head_at = None;
            }
            let breath = st.breath.and_then(|(s, from)| {
                let t = motion::progress(s, BREATH_DURATION, at);
                (t < 1.0).then(|| breath_scale_at(from, t))
            });
            if breath.is_none() {
                st.breath = None;
            }
            ProgressFrame {
                value,
                head,
                breath,
                burst_at: st.burst_at,
                label: st.label.element(window).flex_none().whitespace_nowrap(),
            }
        });
        let ProgressFrame {
            value,
            head,
            breath,
            burst_at,
            label,
        } = frame;
        if head.is_some() || breath.is_some() {
            motion::request_frame(window);
        }
        let burst = Burst::new(fill_color)
            .count(6)
            .distance(px(22.0))
            .ring(self.kind == ProgressKind::Ring)
            .started(burst_at);

        match self.kind {
            ProgressKind::Bar => {
                let height = self.height.max(px(1.0));
                let radius = height * 0.5;
                let head_color = mix_white(fill_color, 0.3);
                let bar_canvas = canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let bw = f32::from(bounds.size.width);
                        let bh = f32::from(bounds.size.height);
                        if bw <= 0.0 || bh <= 0.0 {
                            return;
                        }
                        let (start, width, paint_color) = if indeterminate {
                            if reduced {
                                let still = Rgba {
                                    a: fill_color.a * REDUCED_INDETERMINATE_ALPHA,
                                    ..fill_color
                                };
                                (0.0, INDETERMINATE_BAR_WIDTH, still)
                            } else {
                                let phase = motion::loop_frame(window, PROGRESS_SLIDE_PERIOD);
                                let (s, w) = progress_indeterminate_bar_at(phase);
                                (s, w, fill_color)
                            }
                        } else {
                            (0.0, value, fill_color)
                        };

                        let seg_w = bw * width;
                        if seg_w > 0.0 {
                            let seg_x = bounds.origin.x + px(bw * start);
                            window.paint_quad(quad(
                                Bounds::new(
                                    point(seg_x, bounds.origin.y),
                                    size(px(seg_w), bounds.size.height),
                                ),
                                radius.min(px(seg_w * 0.5)),
                                paint_color,
                                px(0.0),
                                transparent_black(),
                                BorderStyle::default(),
                            ));
                        }
                        if let Some(t) = head {
                            let (alpha, scale) = head_light_at(t);
                            let hx = f32::from(bounds.origin.x) + bw * value;
                            let hy = f32::from(bounds.origin.y) + bh * 0.5;
                            paint_head_light(window, hx, hy, bh * 2.4 * scale, head_color, alpha);
                        }
                    },
                )
                .absolute()
                .inset_0();
                let mut track = div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h(height)
                    .rounded(radius)
                    .bg(track_color)
                    .child(bar_canvas);
                // Only the sweeping segment is clipped: the head light may overflow
                // (`progress.css:52`).
                if indeterminate {
                    track = track.overflow_hidden();
                }

                if self.show_value && !indeterminate {
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(VALUE_GAP))
                        .child(track)
                        .child(
                            div()
                                .relative()
                                .flex_none()
                                .min_w(px(VALUE_MIN_WIDTH))
                                .flex()
                                .justify_end()
                                .child(label)
                                .child(burst),
                        )
                        .into_any_element()
                } else {
                    div()
                        .relative()
                        .w_full()
                        .flex()
                        .items_center()
                        .child(track)
                        .child(burst)
                        .into_any_element()
                }
            }
            ProgressKind::Ring => {
                let stroke_w = self
                    .stroke_width
                    .map_or(f32::from(ring_size) * RING_STROKE_RATIO, f32::from)
                    .max(1.0)
                    .min(f32::from(ring_size) * 0.45);
                let scale = breath.unwrap_or(1.0);

                let ring_canvas = canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let min_dim =
                            f32::from(bounds.size.width).min(f32::from(bounds.size.height));
                        let radius = ((min_dim - stroke_w) * 0.5).max(1.0) * scale;
                        let stroke = stroke_w * scale;
                        let centre = bounds.center();
                        paint_ring(window, centre, radius, stroke, track_color);

                        let (start_rad, sweep_rad) = if indeterminate {
                            if reduced {
                                progress_indeterminate_ring_at(0.0)
                            } else {
                                let phase = motion::loop_frame(window, PROGRESS_SPIN_PERIOD);
                                progress_indeterminate_ring_at(phase)
                            }
                        } else {
                            (-FRAC_PI_2, value * TAU)
                        };
                        if !indeterminate && value <= 1e-4 {
                            // `stroke-dasharray: 0 C` with round caps paints a dot at 12 o'clock.
                            let cap = circle_point(centre, radius, start_rad);
                            paint_disc(
                                window,
                                f32::from(cap.x),
                                f32::from(cap.y),
                                stroke * 0.5,
                                fill_color,
                            );
                        }
                        paint_arc(
                            window, centre, radius, stroke, start_rad, sweep_rad, fill_color,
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
                    container = container.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(label),
                    );
                }

                container.child(burst).into_any_element()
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
        assert_eq!(Progress::bar_ratio(&t, -0.5).ratio(), 0.0);
        assert_eq!(Progress::bar_ratio(&t, 0.42).ratio(), 0.42);
        assert_eq!(Progress::bar_ratio(&t, 2.5).ratio(), 1.0);
        assert_eq!(Progress::bar_ratio(&t, f32::NAN).ratio(), 0.0);
        assert_eq!(Progress::bar_ratio(&t, f32::INFINITY).ratio(), 0.0);
        assert_eq!(Progress::ring_ratio(&t, -1.0).ratio(), 0.0);
        assert_eq!(Progress::ring_ratio(&t, 1.8).ratio(), 1.0);
    }

    #[test]
    fn range_maps_the_domain_and_formats_like_the_web() {
        // progress/engine.ts: ratio = (v - min) / (max - min), formatValue(v, ratio).
        let t = Theme::dark();
        let goal = Progress::ring(&t, 48.0).range(0.0, 60.0);
        assert!((goal.ratio() - 0.8).abs() < 1e-6);
        assert_eq!(goal.label_text(), "80 %");
        let goal = goal.format_value(|v, _| format!("{v:.0} h"));
        assert_eq!(goal.label_text(), "48 h");
        // Out of the domain it clamps; an invalid range is ignored.
        assert_eq!(
            Progress::ring(&t, 90.0).range(0.0, 60.0).label_text(),
            "100 %"
        );
        assert_eq!(Progress::bar_ratio(&t, 0.5).range(3.0, 3.0).ratio(), 0.5);
        assert_eq!(
            Progress::bar_ratio(&t, 0.5).range(f32::NAN, 1.0).ratio(),
            0.5
        );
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
    fn indeterminate_loops_match_the_web_keyframes() {
        // progress.css:60 (slide 1.4 s), :106 (spin 1.1 s linear), engine.ts:117 (quarter arc).
        assert_eq!(PROGRESS_SLIDE_PERIOD.as_millis(), 1400);
        assert_eq!(PROGRESS_SPIN_PERIOD.as_millis(), 1100);
        for step in 0..=40 {
            let phase = step as f32 / 40.0;
            let (start, width) = progress_indeterminate_bar_at(phase);
            assert!((0.0..=1.0).contains(&start), "phase={phase} start={start}");
            assert!(width <= INDETERMINATE_BAR_WIDTH + 1e-5);
            assert!(start + width <= 1.0 + 1e-5);
            let (_, sweep) = progress_indeterminate_ring_at(phase);
            assert!((sweep - TAU / 4.0).abs() < 1e-5);
        }
        // Halfway the segment sits at 0.38 * (-1 + 3.65 / 2).
        let (sm, wm) = progress_indeterminate_bar_at(0.5);
        assert!((sm - 0.38 * 0.825).abs() < 1e-3, "sm={sm}");
        assert!((wm - INDETERMINATE_BAR_WIDTH).abs() < 1e-4);
        // At the end it has left the track.
        assert_eq!(progress_indeterminate_bar_at(0.9999).1, 0.0);
        // The ring turns linearly.
        let (a, _) = progress_indeterminate_ring_at(0.1);
        let (b, _) = progress_indeterminate_ring_at(0.2);
        assert!(((b - a) - TAU * 0.1).abs() < 1e-4);
    }

    #[test]
    fn value_effects_follow_the_engine() {
        // progress/engine.ts:149-150.
        assert_eq!(head_light_at(0.0), (1.0, 0.4));
        let (alpha, scale) = head_light_at(1.0);
        assert!(alpha.abs() < 1e-6 && (scale - 1.6).abs() < 1e-6);
        assert!((breath_scale_at(1.06, 0.0) - 1.06).abs() < 1e-6);
        assert!((breath_scale_at(0.95, 1.0) - 1.0).abs() < 1e-6);
        assert_eq!(value_label(0.424), "42 %");
        assert_eq!(value_label(1.0), "100 %");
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
                Progress::bar_ratio(&t, 0.6)
                    .kind(self.kind)
                    .show_value(true)
            };
            let root = div()
                .w(px(360.0))
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(el)
                .child(
                    Progress::ring_ratio(&t, 0.75)
                        .size(px(40.0))
                        .show_value(true),
                );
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
                Progress::bar_ratio(&t, self.value)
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
