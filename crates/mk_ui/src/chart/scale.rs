//! The chart scale: the zero-based "nice" Y domain, value and index to pixel mapping, pointer to
//! index, and the contiguous runs a series breaks into at its gaps. Pure functions.

use std::ops::Range;

use super::{ChartKind, ChartSeries};

/// Computed Y-axis domain with nice tick steps anchored at zero.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartDomain {
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub ticks: Vec<f32>,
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

pub(super) fn finite_val(v: Option<f32>) -> Option<f32> {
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

/// The contiguous index ranges of a series (no allocation), the iterator form of
/// [`contiguous_runs`] the painter uses every frame.
pub(super) fn runs_iter<'a>(
    values: &'a [Option<f32>],
    lower: Option<&'a [Option<f32>]>,
    count: usize,
) -> impl Iterator<Item = Range<usize>> + 'a {
    let ok = move |i: usize| {
        finite_val(values.get(i).copied().flatten()).is_some()
            && lower.is_none_or(|low| finite_val(low.get(i).copied().flatten()).is_some())
    };
    let mut i = 0;
    std::iter::from_fn(move || {
        while i < count && !ok(i) {
            i += 1;
        }
        if i >= count {
            return None;
        }
        let start = i;
        while i < count && ok(i) {
            i += 1;
        }
        Some(start..i)
    })
}
