//! The chart's motion (`chart/engine.ts`), as pure functions of the elapsed time so they are
//! testable without a window:
//!
//! | Web | Here |
//! |---|---|
//! | first appearance, lines: a clip rect wipes in from the left, 700 ms `WIPE` (`engine.ts:809-820`) | [`line_wipe_at`] |
//! | first appearance, bars: each grows 700 ms `SWATCH`, `min(45 ms, 220 ms / (n - 1))` apart (`:793-800`) | [`bar_grow_at`] |
//! | then the end pill: `opacity 0 -> 1`, `x -6 -> 0`, 300 ms `POP` (`:822`) | [`end_pill_at`] |
//! | new data: values and scale glide 600 ms, `SWATCH` for bars, `power3.out` for lines (`:769`) | [`DATA_GLIDE_DURATION`] |
//! | a newly selected point: marker `r 0 -> 5`, 300 ms `POP` (`:657`) | [`marker_radius_at`] |

use std::time::{Duration, Instant};

use mk_theme::motion::{Ease, ease, gsap};

use super::{ChartDomain, ChartKind, ChartSeries};

/// The line wipe and each bar's growth (`duration: 0.7`, `engine.ts:796,817`).
pub const CHART_ENTER_DURATION: Duration = Duration::from_millis(700);
/// The end pill pop after the wipe (`engine.ts:822`).
pub(super) const PILL_DURATION: Duration = Duration::from_millis(300);
/// The data glide (`engine.ts:769`).
pub(super) const DATA_GLIDE_DURATION: Duration = Duration::from_millis(600);
/// The marker pop (`engine.ts:657`).
pub(super) const MARKER_POP_DURATION: Duration = Duration::from_millis(300);
/// Marker radius at rest (`r: 5`).
pub(super) const MARKER_RADIUS: f32 = 5.0;
/// Most stagger between bars (`0.045 s`) and the span it is spread over (`0.22 s`).
const BAR_STAGGER_MAX: f32 = 0.045;
const BAR_STAGGER_SPAN: f32 = 0.22;

/// Stagger between consecutive bars: `min(45 ms, 220 ms / (n - 1))`.
pub(super) fn bar_stagger(points: usize) -> Duration {
    let gaps = points.saturating_sub(1).max(1) as f32;
    Duration::from_secs_f32(BAR_STAGGER_MAX.min(BAR_STAGGER_SPAN / gaps))
}

/// How long the first-appearance animation of a chart takes, the end pill included.
pub(super) fn entrance_total(bars: bool, points: usize, grow: Duration) -> Duration {
    if bars {
        grow + bar_stagger(points) * points.saturating_sub(1) as u32
    } else {
        grow + PILL_DURATION
    }
}

/// Share `0..=1` of the plot width uncovered by the line wipe `elapsed` into it.
pub(super) fn line_wipe_at(elapsed: Duration, grow: Duration) -> f32 {
    ease::WIPE.solve(share(elapsed, grow)).clamp(0.0, 1.0)
}

/// Height factor of bar `index` of `points` `elapsed` into the entrance (may overshoot: `SWATCH`).
pub(super) fn bar_grow_at(index: usize, points: usize, elapsed: Duration, grow: Duration) -> f32 {
    let delay = bar_stagger(points) * index as u32;
    ease::SWATCH
        .solve(share(elapsed.saturating_sub(delay), grow))
        .max(0.0)
}

/// `(opacity, x offset px)` of the end pill `elapsed` into the entrance (after the wipe).
pub(super) fn end_pill_at(elapsed: Duration, grow: Duration) -> (f32, f32) {
    let e = ease::POP.solve(share(elapsed.saturating_sub(grow), PILL_DURATION));
    (e.clamp(0.0, 1.0), -6.0 * (1.0 - e))
}

/// Marker radius `elapsed` into its pop.
pub(super) fn marker_radius_at(elapsed: Duration) -> f32 {
    MARKER_RADIUS
        * ease::POP
            .solve(share(elapsed, MARKER_POP_DURATION))
            .max(0.0)
}

/// The data glide curve: `SWATCH` for bars, `power3.out` for lines.
pub(super) fn glide_ease(bars: bool) -> Ease {
    if bars { ease::SWATCH } else { gsap::POWER3_OUT }
}

fn share(elapsed: Duration, total: Duration) -> f32 {
    if total.is_zero() {
        return 1.0;
    }
    (elapsed.as_secs_f32() / total.as_secs_f32()).clamp(0.0, 1.0)
}

/// What is drawn of one series: its values (and lower band), kept to glide from.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SeriesSnapshot {
    pub(super) values: Vec<Option<f32>>,
    pub(super) lower_values: Option<Vec<Option<f32>>>,
}

impl SeriesSnapshot {
    pub(super) fn of(s: &ChartSeries) -> Self {
        Self {
            values: s.values.clone(),
            lower_values: s.lower_values.clone(),
        }
    }

    pub(super) fn same_as(&self, s: &ChartSeries) -> bool {
        self.values == s.values && self.lower_values == s.lower_values
    }

    fn same_shape(&self, s: &ChartSeries) -> bool {
        self.values.len() == s.values.len()
            && self.lower_values.as_ref().map(Vec::len) == s.lower_values.as_ref().map(Vec::len)
    }
}

/// The glide in progress: from what was drawn to the new target.
#[derive(Clone, Debug)]
pub(super) struct Glide {
    pub(super) from: Vec<SeriesSnapshot>,
    pub(super) from_domain: ChartDomain,
    pub(super) started: Instant,
    pub(super) ease: Ease,
}

/// Per-chart motion state (kept with `use_keyed_state`).
#[derive(Debug)]
pub(super) struct ChartMotionState {
    /// When the first-appearance animation started (`None`: nothing to play).
    pub(super) entered_at: Option<Instant>,
    /// The `animate_from` instant last seen (a new one replays the entrance).
    pub(super) last_animate_from: Option<Instant>,
    pub(super) kind: ChartKind,
    /// The target last drawn, to tell a data change (one clone per change, not per frame).
    pub(super) target: Vec<SeriesSnapshot>,
    pub(super) domain: ChartDomain,
    pub(super) glide: Option<Glide>,
    pub(super) active_ix: Option<usize>,
    pub(super) marker_at: Option<Instant>,
}

impl ChartMotionState {
    pub(super) fn new(
        kind: ChartKind,
        series: &[ChartSeries],
        domain: &ChartDomain,
        entered_at: Option<Instant>,
        animate_from: Option<Instant>,
        active_ix: Option<usize>,
    ) -> Self {
        Self {
            entered_at,
            last_animate_from: animate_from,
            kind,
            target: series.iter().map(SeriesSnapshot::of).collect(),
            domain: domain.clone(),
            glide: None,
            active_ix,
            marker_at: None,
        }
    }

    /// Whether `series` differs from the drawn target (compares in place, no allocation).
    pub(super) fn changed(&self, kind: ChartKind, series: &[ChartSeries]) -> bool {
        self.kind != kind
            || self.target.len() != series.len()
            || self.target.iter().zip(series).any(|(a, b)| !a.same_as(b))
    }

    /// Whether `series` can glide from the drawn target (same kind and shapes).
    pub(super) fn comparable(&self, kind: ChartKind, series: &[ChartSeries]) -> bool {
        self.kind == kind
            && self.target.len() == series.len()
            && self.target.iter().zip(series).all(|(a, b)| a.same_shape(b))
    }
}

/// `from + (to - from) * t` where both ends are finite, else the target.
pub(super) fn blend_opt_values(
    from: &[Option<f32>],
    to: &[Option<f32>],
    t: f32,
) -> Vec<Option<f32>> {
    to.iter()
        .enumerate()
        .map(
            |(i, target)| match (from.get(i).copied().flatten(), *target) {
                (Some(a), Some(b)) if a.is_finite() && b.is_finite() => Some(a + (b - a) * t),
                (_, b) => b,
            },
        )
        .collect()
}

/// The scale gliding from `from` to `to` (ticks are the target's, as on the web).
pub(super) fn blend_domain(from: &ChartDomain, to: &ChartDomain, t: f32) -> ChartDomain {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn timings_follow_the_engine() {
        // engine.ts:796 / :817 / :822 / :769 / :657.
        assert_eq!(CHART_ENTER_DURATION.as_millis(), 700);
        assert_eq!(PILL_DURATION.as_millis(), 300);
        assert_eq!(DATA_GLIDE_DURATION.as_millis(), 600);
        assert_eq!(MARKER_POP_DURATION.as_millis(), 300);
        // min(45 ms, 220 ms / (n - 1)).
        assert_eq!(bar_stagger(4).as_millis(), 45);
        assert_eq!(bar_stagger(12).as_millis(), 20);
        assert_eq!(
            entrance_total(true, 4, CHART_ENTER_DURATION).as_millis(),
            700 + 3 * 45
        );
        assert_eq!(
            entrance_total(false, 4, CHART_ENTER_DURATION).as_millis(),
            1000
        );
    }

    #[test]
    fn wipe_bars_pill_and_marker_run_and_land() {
        let g = CHART_ENTER_DURATION;
        assert_eq!(line_wipe_at(ms(0), g), 0.0);
        assert_eq!(line_wipe_at(ms(700), g), 1.0);
        // Later bars start later.
        assert!(bar_grow_at(0, 4, ms(100), g) > bar_grow_at(3, 4, ms(100), g));
        assert_eq!(bar_grow_at(3, 4, ms(100), g), 0.0);
        assert!((bar_grow_at(3, 4, ms(835), g) - 1.0).abs() < 1e-4);
        // The pill waits for the wipe, then slides in from -6 px.
        assert_eq!(end_pill_at(ms(600), g), (0.0, -6.0));
        let (o, x) = end_pill_at(ms(1000), g);
        assert!((o - 1.0).abs() < 1e-4 && x.abs() < 1e-3);
        assert_eq!(marker_radius_at(ms(0)), 0.0);
        assert!((marker_radius_at(ms(300)) - MARKER_RADIUS).abs() < 1e-3);
    }

    #[test]
    fn blending_keeps_gaps_and_targets() {
        let from = [Some(0.0), None, Some(10.0)];
        let to = [Some(10.0), Some(5.0), None];
        assert_eq!(
            blend_opt_values(&from, &to, 0.5),
            vec![Some(5.0), Some(5.0), None]
        );
    }
}
