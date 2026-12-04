//! Motion tokens: cubic-bezier easings and durations.
//!
//! Two sets live here:
//! - the desktop constants (`CLICK`, `POP`, `SHEET`, `WIPE`, `SHAKE` and [`duration`]), what `mk_ui`
//!   uses today (shorter durations for a dense desktop UI);
//! - the full motion vocabulary of the web kit, generated from `tokens.css` / `TIMING` into
//!   [`ease`] (every `--mk-ease-*` curve plus the GSAP-only ones), [`spring`] (`TIMING.springs`) and
//!   [`duration::web`]. See `docs/teoria-de-diseno.md` for which one to use where.

/// CSS-style cubic bezier with implicit endpoints (0,0) and (1,1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CubicBezier {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl CubicBezier {
    pub const fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Self { x1, y1, x2, y2 }
    }

    #[inline]
    fn coord(a: f32, b: f32, s: f32) -> f32 {
        // B(s) = 3(1-s)^2 s a + 3(1-s) s^2 b + s^3
        let inv = 1.0 - s;
        3.0 * inv * inv * s * a + 3.0 * inv * s * s * b + s * s * s
    }

    #[inline]
    fn coord_derivative(a: f32, b: f32, s: f32) -> f32 {
        let inv = 1.0 - s;
        3.0 * inv * inv * a + 6.0 * inv * s * (b - a) + 3.0 * s * s * (1.0 - b)
    }

    /// Maps progress `t` (the x axis, clamped to 0..=1) to the eased value (y).
    /// y may leave 0..=1 for overshooting curves.
    pub fn solve(&self, t: f32) -> f32 {
        if t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        let (x1, y1, x2, y2) = (self.x1, self.y1, self.x2, self.y2);
        const EPS: f32 = 1e-6;

        // Newton-Raphson on x(s) = t, starting from s = t.
        let mut s = t;
        let mut converged = false;
        for _ in 0..8 {
            let err = Self::coord(x1, x2, s) - t;
            if err.abs() < EPS {
                converged = true;
                break;
            }
            let d = Self::coord_derivative(x1, x2, s);
            if d.abs() < 1e-6 {
                break;
            }
            s -= err / d;
            if !(0.0..=1.0).contains(&s) {
                break;
            }
        }

        if !converged {
            // Bisection fallback; x(s) is monotonic for x1, x2 in 0..=1.
            let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
            s = t;
            for _ in 0..40 {
                let x = Self::coord(x1, x2, s);
                if (x - t).abs() < EPS {
                    break;
                }
                if x < t {
                    lo = s;
                } else {
                    hi = s;
                }
                s = 0.5 * (lo + hi);
            }
        }

        Self::coord(y1, y2, s)
    }

    /// Returns a closure usable as a GPUI animation easing.
    pub fn easing(self) -> impl Fn(f32) -> f32 + Clone + 'static {
        move |t| self.solve(t)
    }
}

/// A CSS `linear()` easing: straight segments through `(progress, value)` points, `progress`
/// ascending from 0 to 1 (the generator resolves the CSS positions).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinearEase {
    pub points: &'static [(f32, f32)],
}

impl LinearEase {
    pub const fn new(points: &'static [(f32, f32)]) -> Self {
        Self { points }
    }

    /// Value at progress `t` (clamped to 0..=1); may leave 0..=1 for overshooting curves.
    pub fn solve(&self, t: f32) -> f32 {
        let p = self.points;
        let (Some(first), Some(last)) = (p.first(), p.last()) else {
            return t.clamp(0.0, 1.0);
        };
        if t <= first.0 {
            return first.1;
        }
        if t >= last.0 {
            return last.1;
        }
        let i = p.partition_point(|&(x, _)| x <= t).clamp(1, p.len() - 1);
        let ((x0, y0), (x1, y1)) = (p[i - 1], p[i]);
        if x1 - x0 < 1e-9 {
            y1
        } else {
            y0 + (y1 - y0) * (t - x0) / (x1 - x0)
        }
    }
}

/// A Motion/Framer physical spring (mass 1 unless set): released from rest at 0 toward 1.
/// Same model as the web kit's `motionSpring(stiffness, damping)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub stiffness: f32,
    pub damping: f32,
    pub mass: f32,
}

impl Spring {
    pub const fn new(stiffness: f32, damping: f32) -> Self {
        Self {
            stiffness,
            damping,
            mass: 1.0,
        }
    }

    /// Position after `secs` seconds (overshoots 1 when under-damped).
    pub fn position(&self, secs: f32) -> f32 {
        let (k, c, m) = (
            f64::from(self.stiffness.max(1e-6)),
            f64::from(self.damping.max(0.0)),
            f64::from(self.mass.max(1e-6)),
        );
        let t = f64::from(secs.max(0.0));
        let w0 = (k / m).sqrt();
        let zeta = c / (2.0 * (k * m).sqrt());
        let x = if zeta < 1.0 {
            let wd = w0 * (1.0 - zeta * zeta).sqrt();
            1.0 - (-zeta * w0 * t).exp() * ((wd * t).cos() + (zeta * w0 / wd) * (wd * t).sin())
        } else if (zeta - 1.0).abs() < 1e-12 {
            1.0 - (-w0 * t).exp() * (1.0 + w0 * t)
        } else {
            let root = (zeta * zeta - 1.0).sqrt();
            let (r1, r2) = (-w0 * (zeta - root), -w0 * (zeta + root));
            1.0 - (r2 * (r1 * t).exp() - r1 * (r2 * t).exp()) / (r2 - r1)
        };
        x as f32
    }

    /// Seconds until it stays within 0.1 % of the target (the web kit's `springDuration`,
    /// sampled at 240 Hz, capped at 10 s).
    pub fn settle_secs(&self) -> f32 {
        const STEPS: u32 = 2400;
        let mut settled = 0.0_f64;
        for i in 0..=STEPS {
            let t = f64::from(i) / 240.0;
            if (self.position(t as f32) - 1.0).abs() > 0.001 {
                settled = f64::from(i + 1) / 240.0;
            }
        }
        ((settled.min(10.0) * 1000.0).round() / 1000.0) as f32
    }

    /// [`Spring::settle_secs`] as a [`std::time::Duration`] (pair it with [`Spring::solve`]).
    pub fn duration(&self) -> std::time::Duration {
        std::time::Duration::from_secs_f32(self.settle_secs())
    }

    /// Progress 0..=1 over [`Spring::duration`] to position (the web kit's spring ease).
    pub fn solve(&self, t: f32) -> f32 {
        if t <= 0.0 {
            0.0
        } else if t >= 1.0 {
            1.0
        } else {
            self.position(t * self.settle_secs())
        }
    }
}

/// The web kit's `springPath(ratio)`: a damped spring normalised to progress 0..=1 (ratio < 1
/// overshoots and settles). Used by `EASE.layoutReflow` (0.52) and `EASE.sortableLand` (0.62).
pub fn ratio_spring(ratio: f32, t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let damping = f64::from(ratio).clamp(0.05, 0.999);
    let stiffness = 5.6;
    let frequency = (stiffness / damping) * (1.0 - damping * damping).sqrt();
    let phase = -stiffness / frequency;
    let t = f64::from(t);
    (1.0 + (-stiffness * t).exp() * (-(frequency * t).cos() + phase * (frequency * t).sin())) as f32
}

/// Direction of a GSAP power easing ([`Power`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerDir {
    /// Accelerates from rest (`.in`).
    In,
    /// Decelerates into the target (`.out`, GSAP's default).
    Out,
    /// Accelerates, then decelerates (`.inOut`).
    InOut,
}

/// GSAP's `powerN` easings, which the web kit uses by name (`ease: 'power2.out'`).
///
/// GSAP numbers them one below the polynomial degree: `power1` is quadratic, `power2` cubic,
/// `power3` quartic and `power4` quintic (`power0` is linear). [`Power::solve`] follows GSAP, so
/// `power2.out` is `1 - (1 - t)^3`. Ready-made values live in [`gsap`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Power {
    /// The GSAP number (`2` for `power2`); the curve's degree is `n + 1`.
    pub n: u8,
    pub dir: PowerDir,
}

impl Power {
    pub const fn new(n: u8, dir: PowerDir) -> Self {
        Self { n, dir }
    }

    /// Eased value at progress `t` (clamped to 0..=1; power curves never overshoot).
    pub fn solve(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        let degree = i32::from(self.n) + 1;
        match self.dir {
            PowerDir::In => t.powi(degree),
            PowerDir::Out => 1.0 - (1.0 - t).powi(degree),
            PowerDir::InOut => {
                if t < 0.5 {
                    (2.0 * t).powi(degree) / 2.0
                } else {
                    1.0 - (2.0 * (1.0 - t)).powi(degree) / 2.0
                }
            }
        }
    }
}

/// The GSAP power easings the web kit names in its engines (`'power2.out'`, `'power3.in'`...), as
/// [`Ease`] values. See [`Power`] for the GSAP numbering.
pub mod gsap {
    use super::{Ease, Power, PowerDir};

    pub const POWER1_IN: Ease = Ease::Power(Power::new(1, PowerDir::In));
    pub const POWER1_OUT: Ease = Ease::Power(Power::new(1, PowerDir::Out));
    pub const POWER1_IN_OUT: Ease = Ease::Power(Power::new(1, PowerDir::InOut));
    pub const POWER2_IN: Ease = Ease::Power(Power::new(2, PowerDir::In));
    pub const POWER2_OUT: Ease = Ease::Power(Power::new(2, PowerDir::Out));
    pub const POWER2_IN_OUT: Ease = Ease::Power(Power::new(2, PowerDir::InOut));
    pub const POWER3_IN: Ease = Ease::Power(Power::new(3, PowerDir::In));
    pub const POWER3_OUT: Ease = Ease::Power(Power::new(3, PowerDir::Out));
    pub const POWER3_IN_OUT: Ease = Ease::Power(Power::new(3, PowerDir::InOut));
    pub const POWER4_IN: Ease = Ease::Power(Power::new(4, PowerDir::In));
    pub const POWER4_OUT: Ease = Ease::Power(Power::new(4, PowerDir::Out));
    pub const POWER4_IN_OUT: Ease = Ease::Power(Power::new(4, PowerDir::InOut));
}

/// Any of the kit's easings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease {
    Cubic(CubicBezier),
    Linear(LinearEase),
    /// `springPath(ratio)`, see [`ratio_spring`].
    Ratio(f32),
    /// A GSAP `powerN` curve (see [`gsap`]).
    Power(Power),
}

impl Ease {
    /// Eased value at progress `t` (0..=1); may overshoot.
    pub fn solve(&self, t: f32) -> f32 {
        match self {
            Ease::Cubic(c) => c.solve(t),
            Ease::Linear(l) => l.solve(t),
            Ease::Ratio(r) => ratio_spring(*r, t),
            Ease::Power(p) => p.solve(t),
        }
    }

    /// Closure for gpui animations. gpui wants 0..=1, so overshooting curves are clamped here;
    /// apply the overshoot yourself (for example to a scale) with [`Ease::solve`] when you need it.
    pub fn easing_clamped(self) -> impl Fn(f32) -> f32 + Clone + 'static {
        move |t| self.solve(t).clamp(0.0, 1.0)
    }
}

pub use crate::tokens::{ease, spring};

pub const CLICK: CubicBezier = CubicBezier::new(0.37, 1.42, 0.37, 1.0);
pub const POP: CubicBezier = CubicBezier::new(0.1, 0.8, 0.0, 1.1);
pub const SHEET: CubicBezier = CubicBezier::new(0.16, 1.0, 0.3, 1.0);
pub const WIPE: CubicBezier = CubicBezier::new(0.38, 0.49, 0.0, 1.0);
pub const SHAKE: CubicBezier = CubicBezier::new(0.6, 0.6, 0.12, 1.26);

/// Desktop durations (shorter than the web kit's; see [`duration::web`]): hover delays, tooltips and
/// plain fades. Control state transitions use the web scale (`mk_ui::motion::duration`, 250 / 450 /
/// 700 ms, user decision 2026-11-30).
pub mod duration {
    use std::time::Duration;

    /// The web kit's `--mk-dur-*` (fast 250 ms, base 450 ms, slow 700 ms, press / success springs).
    pub use crate::tokens::duration as web;

    pub const FAST: Duration = Duration::from_millis(120);
    pub const BASE: Duration = Duration::from_millis(200);
    pub const SLOW: Duration = Duration::from_millis(320);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [CubicBezier; 5] = [CLICK, POP, SHEET, WIPE, SHAKE];

    #[test]
    fn endpoints() {
        for c in ALL {
            assert_eq!(c.solve(0.0), 0.0);
            assert_eq!(c.solve(1.0), 1.0);
            assert_eq!(c.solve(-0.5), 0.0);
            assert_eq!(c.solve(1.5), 1.0);
        }
    }

    #[test]
    fn linear_is_identity() {
        let l = CubicBezier::new(1.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0);
        for i in 0..=20 {
            let t = i as f32 / 20.0;
            assert!((l.solve(t) - t).abs() < 1e-4, "t={t}");
        }
    }

    #[test]
    fn ease_known_sample() {
        // CSS `ease` = (0.25, 0.1, 0.25, 1.0).
        let ease = CubicBezier::new(0.25, 0.1, 0.25, 1.0);
        assert!((ease.solve(0.5) - 0.8024).abs() < 1e-3);
        assert!((ease.solve(0.25) - 0.4085).abs() < 1e-3);
    }

    /// solve() must agree with a brute-force dense parametric sweep.
    #[test]
    fn matches_dense_sweep() {
        for c in ALL {
            for i in 1..40 {
                let t = i as f32 / 40.0;
                let mut best = (f32::MAX, 0.0_f32);
                for k in 0..=20000 {
                    let s = k as f32 / 20000.0;
                    let e = (CubicBezier::coord(c.x1, c.x2, s) - t).abs();
                    if e < best.0 {
                        best = (e, s);
                    }
                }
                let y = CubicBezier::coord(c.y1, c.y2, best.1);
                assert!((c.solve(t) - y).abs() < 2e-3, "{c:?} t={t}");
            }
        }
    }

    #[test]
    fn overshoot_curves_overshoot_and_settle() {
        for c in [CLICK, POP, SHAKE] {
            let max = (0..=100)
                .map(|i| c.solve(i as f32 / 100.0))
                .fold(f32::MIN, f32::max);
            assert!(max > 1.0, "{c:?} should overshoot");
            assert!((c.solve(0.999) - 1.0).abs() < 0.05);
        }
    }

    #[test]
    fn non_overshoot_curves_are_monotonic() {
        for c in [SHEET, WIPE] {
            let mut prev = 0.0;
            for i in 0..=200 {
                let y = c.solve(i as f32 / 200.0);
                assert!(y >= prev - 1e-5, "{c:?}");
                assert!(y <= 1.0 + 1e-4);
                prev = y;
            }
        }
    }

    #[test]
    fn easing_closure_works() {
        let f = SHEET.easing();
        let g = f.clone();
        assert_eq!(f(0.0), 0.0);
        assert_eq!(g(1.0), 1.0);
    }

    #[test]
    fn desktop_curves_match_the_web_tokens() {
        assert_eq!(Ease::Cubic(CLICK), ease::CLICK);
        assert_eq!(Ease::Cubic(POP), ease::POP);
        assert_eq!(Ease::Cubic(SHEET), ease::SHEET);
        assert_eq!(Ease::Cubic(WIPE), ease::WIPE);
        assert_eq!(Ease::Cubic(SHAKE), ease::SHAKE);
    }

    #[test]
    fn every_web_ease_starts_at_0_and_ends_at_1() {
        for (name, e) in ease::ALL {
            assert!(e.solve(0.0).abs() < 1e-3, "{name} at 0");
            assert!((e.solve(1.0) - 1.0).abs() < 1e-3, "{name} at 1");
            let f = e.easing_clamped();
            for i in 0..=50 {
                let t = i as f32 / 50.0;
                let v = e.solve(t);
                assert!(v.is_finite() && (-0.5..=2.5).contains(&v), "{name} {v}");
                assert!((0.0..=1.0).contains(&f(t)), "{name} clamped");
            }
        }
    }

    #[test]
    fn linear_ease_interpolates_between_points() {
        static P: [(f32, f32); 3] = [(0.0, 0.0), (0.2, 0.5), (1.0, 1.0)];
        let l = LinearEase::new(&P);
        assert!((l.solve(0.1) - 0.25).abs() < 1e-6);
        assert!((l.solve(0.6) - 0.75).abs() < 1e-6);
        assert_eq!(l.solve(-1.0), 0.0);
        assert_eq!(l.solve(2.0), 1.0);
    }

    /// `--mk-ease-press` / `--mk-dur-press` (and success) are `springLinear(k, c)` sampled by the
    /// web kit: the Rust spring must give the same curve and the same settle time.
    #[test]
    fn springs_match_the_css_samples_and_durations() {
        for (s, e, dur) in [
            (spring::PRESS, ease::PRESS, duration::web::PRESS),
            (spring::SUCCESS, ease::SUCCESS, duration::web::SUCCESS),
        ] {
            let Ease::Linear(css) = e else {
                panic!("press / success must be linear() curves");
            };
            let secs = s.settle_secs();
            assert!(
                (secs - dur.as_secs_f32()).abs() < 0.005,
                "{s:?}: {secs} vs {dur:?}"
            );
            for &(x, y) in css.points {
                assert!((s.solve(x) - y).abs() < 2e-3, "{s:?} at {x}: {y}");
            }
        }
    }

    #[test]
    fn ratio_springs_overshoot_and_settle() {
        for r in [0.52_f32, 0.62] {
            let max = (0..=100)
                .map(|i| ratio_spring(r, i as f32 / 100.0))
                .fold(f32::MIN, f32::max);
            assert!(max > 1.0, "ratio {r}");
            assert!((ratio_spring(r, 0.99) - 1.0).abs() < 0.05);
        }
    }

    #[test]
    fn web_durations() {
        assert_eq!(duration::web::FAST.as_millis(), 250);
        assert_eq!(duration::web::BASE.as_millis(), 450);
        assert_eq!(duration::web::SLOW.as_millis(), 700);
    }

    #[test]
    fn durations() {
        assert_eq!(duration::FAST.as_millis(), 120);
        assert_eq!(duration::BASE.as_millis(), 200);
        assert_eq!(duration::SLOW.as_millis(), 320);
    }

    #[test]
    fn gsap_power_numbering_is_one_below_the_degree() {
        // GSAP: power2.out = 1 - (1 - t)^3, power3.in = t^4.
        let t = 0.3_f32;
        assert!((gsap::POWER2_OUT.solve(t) - (1.0 - 0.7_f32.powi(3))).abs() < 1e-6);
        assert!((gsap::POWER3_IN.solve(t) - t.powi(4)).abs() < 1e-6);
        assert!((gsap::POWER1_OUT.solve(t) - (1.0 - 0.7_f32.powi(2))).abs() < 1e-6);
    }

    #[test]
    fn gsap_power_curves_hit_their_endpoints_and_are_symmetric_in_out() {
        for e in [
            gsap::POWER1_IN_OUT,
            gsap::POWER2_IN_OUT,
            gsap::POWER3_IN_OUT,
            gsap::POWER4_OUT,
        ] {
            assert_eq!(e.solve(0.0), 0.0);
            assert!((e.solve(1.0) - 1.0).abs() < 1e-6);
        }
        assert!((gsap::POWER2_IN_OUT.solve(0.5) - 0.5).abs() < 1e-6);
        assert!(
            (gsap::POWER2_IN_OUT.solve(0.25) + gsap::POWER2_IN_OUT.solve(0.75) - 1.0).abs() < 1e-6
        );
    }
}
