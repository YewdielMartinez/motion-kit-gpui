//! Exact GSAP 3 `elastic.out` and `back.out` for the motion layer.
//!
//! The web kit names its GSAP curves as strings (`core/gsap.ts`: `ELASTIC = 'elastic.out(1, 0.45)'`),
//! so the desktop side needs the same functions, not a CSS sampling. The formulas are GSAP 3's own
//! (`_configElastic` / `_configBack` in `gsap`'s core, checked against it in the tests).
//!
//! These are kept here and not in `mk_theme::tokens` on purpose: `tokens.rs` is generated from the
//! web CSS, and `ease::ELASTIC` there is the CSS `--mk-ease-elastic` sampling, which is **not** the
//! GSAP `elastic.out(1, .45)` (their peaks differ by up to 0.21 at t = 0.13; see the test
//! `css_elastic_token_is_not_the_gsap_curve`). Use [`ELASTIC_WEB`] where the web uses the GSAP
//! string, and the CSS token only where the web uses the CSS variable.

use std::f32::consts::TAU;

/// GSAP's default `back.out` overshoot.
pub const BACK_DEFAULT_OVERSHOOT: f32 = 1.70158;

/// GSAP's default `period` for `elastic.out` (the `.45` default is for `elastic` without a type).
const ELASTIC_OUT_DEFAULT_PERIOD: f32 = 0.3;

/// `elastic.out(amplitude, period)`: overshoots and settles at 1. Equal to GSAP 3, including its
/// conventions: an amplitude below 1 is treated as 1 and divides the period, and a zero period
/// means the default (0.3). The end point is exactly 1 (GSAP returns 1 at `p === 1`).
///
/// ```
/// use mk_ui::motion::elastic_out;
/// let e = elastic_out(1.0, 0.45);
/// assert_eq!(e.solve(0.0), 0.0);
/// assert_eq!(e.solve(1.0), 1.0);
/// assert!(e.solve(0.25) > 1.1, "the first overshoot peaks above 1");
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElasticOut {
    pub amplitude: f32,
    pub period: f32,
}

/// Shorthand for [`ElasticOut`].
pub const fn elastic_out(amplitude: f32, period: f32) -> ElasticOut {
    ElasticOut::new(amplitude, period)
}

impl ElasticOut {
    pub const fn new(amplitude: f32, period: f32) -> Self {
        Self { amplitude, period }
    }

    /// Eased value at progress `t` (`0..=1`). It can exceed 1 (the overshoot).
    pub fn solve(&self, t: f32) -> f32 {
        if t == 1.0 {
            return 1.0;
        }
        let period = if self.period == 0.0 {
            ELASTIC_OUT_DEFAULT_PERIOD
        } else {
            self.period
        };
        // GSAP: p1 = max(amplitude, 1); p2 = period / (amplitude < 1 ? amplitude : 1).
        let amp = if self.amplitude >= 1.0 {
            self.amplitude
        } else {
            1.0
        };
        let period = if self.amplitude < 1.0 {
            period / self.amplitude
        } else {
            period
        };
        // GSAP: p3 = p2 / 2π · asin(1 / p1); a NaN from asin is 0.
        let shift = period / TAU * (1.0 / amp).asin();
        let shift = if shift.is_finite() { shift } else { 0.0 };
        amp * 2f32.powf(-10.0 * t) * ((t - shift) * (TAU / period)).sin() + 1.0
    }

    /// Closure for gpui animations: clamped to `0..=1` (see `motion::clamped`).
    pub fn easing(self) -> impl Fn(f32) -> f32 + Clone + 'static {
        move |t| self.solve(t).clamp(0.0, 1.0)
    }
}

/// `back.out(overshoot)`: GSAP 3's `--p·p·((s+1)·p+s)+1`. Starts at 0 and ends at 1.
///
/// ```
/// use mk_ui::motion::back_out;
/// assert_eq!(back_out(3.0).solve(0.5), 1.25);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BackOut {
    pub overshoot: f32,
}

/// Shorthand for [`BackOut`].
pub const fn back_out(overshoot: f32) -> BackOut {
    BackOut { overshoot }
}

impl BackOut {
    pub const fn new(overshoot: f32) -> Self {
        Self { overshoot }
    }

    /// Eased value at progress `t` (`0..=1`). It exceeds 1 between the middle and the end.
    pub fn solve(&self, t: f32) -> f32 {
        if t == 0.0 {
            return 0.0;
        }
        let s = self.overshoot;
        let p = t - 1.0;
        p * p * ((s + 1.0) * p + s) + 1.0
    }

    /// Closure for gpui animations: clamped to `0..=1`.
    pub fn easing(self) -> impl Fn(f32) -> f32 + Clone + 'static {
        move |t| self.solve(t).clamp(0.0, 1.0)
    }
}

/// The web's `ELASTIC` (`elastic.out(1, 0.45)`, `core/gsap.ts:9`).
pub const ELASTIC_WEB: ElasticOut = ElasticOut::new(1.0, 0.45);

#[cfg(test)]
mod tests {
    use super::*;

    /// Reference values computed with GSAP 3.x (`gsap.parseEase`) from the web kit's installed
    /// package, at t = 0.1, 0.25, 0.5, 0.75 and 0.9. Tolerance 1e-5 (f32 against f64).
    fn check(name: &str, got: impl Fn(f32) -> f32, expected: &[(f32, f32)]) {
        for &(t, want) in expected {
            let g = got(t);
            assert!(
                (g - want).abs() < 1e-5,
                "{name} at t={t}: got {g}, GSAP gives {want}"
            );
        }
    }

    #[test]
    fn elastic_web_matches_gsap_elastic_out_1_045() {
        check(
            "elastic.out(1,0.45)",
            |t| ELASTIC_WEB.solve(t),
            &[
                (0.1, 0.913_175_9),
                (0.25, 1.166_115_8),
                (0.5, 0.976_061_1),
                (0.75, 1.002_762_1),
                (0.9, 0.998_046_9),
            ],
        );
    }

    #[test]
    fn elastic_other_periods_match_gsap() {
        check(
            "elastic.out(1,0.3)",
            |t| elastic_out(1.0, 0.3).solve(t),
            &[(0.1, 1.25), (0.25, 0.911_611_7), (0.5, 1.015_625)],
        );
        check(
            "elastic.out(2,0.3)",
            |t| elastic_out(2.0, 0.3).solve(t),
            &[(0.1, 2.0), (0.25, 0.646_446_6), (0.5, 0.968_75)],
        );
        // Amplitude below 1: treated as 1, and the period is divided by it (0.3 / 0.5 = 0.6).
        check(
            "elastic.out(0.5,0.3)",
            |t| elastic_out(0.5, 0.3).solve(t),
            &[(0.1, 0.75), (0.25, 1.153_093_1), (0.5, 0.984_375)],
        );
    }

    #[test]
    fn elastic_endpoints_and_default_period() {
        let e = ELASTIC_WEB;
        assert_eq!(e.solve(1.0), 1.0);
        assert!(e.solve(0.0).abs() < 1e-6);
        // A zero period is GSAP's default (0.3): elastic.out with no arguments.
        let default = elastic_out(1.0, 0.0);
        assert_eq!(default.solve(0.3), elastic_out(1.0, 0.3).solve(0.3));
        assert!((default.solve(0.3) - 0.875).abs() < 1e-6);
    }

    #[test]
    fn elastic_easing_closure_is_clamped() {
        let f = ELASTIC_WEB.easing();
        for k in 0..=100 {
            let v = f(k as f32 / 100.0);
            assert!((0.0..=1.0).contains(&v), "closure leaves 0..=1: {v}");
        }
    }

    #[test]
    fn back_out_matches_gsap() {
        check(
            "back.out(3)",
            |t| back_out(3.0).solve(t),
            &[
                (0.1, 0.514),
                (0.25, 1.0),
                (0.5, 1.25),
                (0.75, 1.125),
                (0.9, 1.026),
            ],
        );
        check(
            "back.out(1.70158)",
            |t| back_out(BACK_DEFAULT_OVERSHOOT).solve(t),
            &[
                (0.1, 0.408_828),
                (0.25, 0.817_409_7),
                (0.5, 1.087_697_5),
                (0.75, 1.064_136_6),
            ],
        );
        assert_eq!(back_out(3.0).solve(0.0), 0.0);
        assert_eq!(back_out(3.0).solve(1.0), 1.0);
    }

    #[test]
    fn css_elastic_token_is_not_the_gsap_curve() {
        // Documented finding: `mk_theme::ease::ELASTIC` (CSS sampling) peaks about 0.2 away from
        // GSAP's elastic.out(1, .45) at t ≈ 0.13. Pin it so nobody swaps one for the other silently.
        let css = mk_theme::motion::ease::ELASTIC;
        let gap = (0..=1000)
            .map(|k| k as f32 / 1000.0)
            .map(|t| (css.solve(t) - ELASTIC_WEB.solve(t)).abs())
            .fold(0.0_f32, f32::max);
        assert!(gap > 0.15, "expected the known gap, got {gap}");
    }
}
