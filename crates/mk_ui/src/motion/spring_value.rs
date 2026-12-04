//! [`SpringValue`]: a physical spring that keeps its velocity when retargeted.

use std::time::Instant;

use gpui::Window;
use mk_theme::motion::Spring;

use super::{now, reduced_motion, request_frame};

/// Integration step (s). Semi-implicit Euler at 1 kHz is stable and within 1 % of the analytic
/// solution for every spring of the kit (stiffest: `CURSOR_FOLLOW` 800/35).
const STEP: f32 = 1.0 / 1000.0;
/// Longest gap integrated in one go (a window that was hidden does not replay seconds of physics).
const MAX_GAP: f32 = 0.25;

/// A value driven by a damped spring (Motion/Framer model, the web kit's `motionSpring`): the
/// indicator that follows the dock, a dragged thumb released, a cursor follower.
///
/// Unlike a [`Tween`](super::Tween) it has velocity: [`SpringValue::set_target`] in mid-flight
/// keeps the momentum (no kink). It integrates real elapsed time on every [`SpringValue::tick`] and
/// **stops** (snaps to the target, velocity 0, no more frames) once within the rest thresholds.
/// Under reduced motion it jumps to the target.
///
/// ```
/// use mk_ui::motion::{SpringValue, spring};
/// let mut x = SpringValue::new(0.0, spring::DOCK_PILL);
/// x.set_target(120.0);
/// x.step(5.0); // 5 s of simulated time (tests); in render use `x.tick(window)`
/// assert!(x.is_settled() && x.value() == 120.0);
/// ```
#[derive(Clone, Copy, Debug)]
pub struct SpringValue {
    x: f32,
    v: f32,
    target: f32,
    spring: Spring,
    rest_delta: f32,
    rest_speed: f32,
    /// Instant up to which the state is integrated; `None` at rest.
    clock: Option<Instant>,
}

impl SpringValue {
    /// At rest on `x`.
    pub fn new(x: f32, spring: Spring) -> Self {
        Self {
            x,
            v: 0.0,
            target: x,
            spring,
            rest_delta: 0.001,
            rest_speed: 0.01,
            clock: None,
        }
    }

    /// Rest thresholds: it stops when `|x - target| < delta` and `|v| < speed` (units and units/s).
    /// Defaults: 0.001 and 0.01, fine for pixels and for `0..=1` values.
    pub fn with_rest(mut self, delta: f32, speed: f32) -> Self {
        self.rest_delta = delta.max(f32::EPSILON);
        self.rest_speed = speed.max(f32::EPSILON);
        self
    }

    /// Changes the spring (stiffness / damping / mass) keeping position and velocity.
    pub fn set_spring(&mut self, spring: Spring) {
        self.spring = spring;
    }

    /// Moves toward `target`, keeping the current position and velocity.
    pub fn set_target(&mut self, target: f32) {
        self.set_target_at(target, now());
    }

    /// [`SpringValue::set_target`] at an explicit instant.
    pub fn set_target_at(&mut self, target: f32, at: Instant) {
        if target == self.target {
            return;
        }
        if reduced_motion() {
            self.snap(target);
            return;
        }
        // Bring the state up to `at` first so the retarget starts from the painted value.
        self.advance_to(at);
        self.target = target;
        self.clock = Some(at);
    }

    /// Jumps to `x` at rest (no animation).
    pub fn snap(&mut self, x: f32) {
        self.x = x;
        self.target = x;
        self.v = 0.0;
        self.clock = None;
    }

    /// Gives it a push (units/s), e.g. the release speed of a drag. It then springs back to the target.
    pub fn kick(&mut self, velocity: f32) {
        if reduced_motion() {
            return;
        }
        if self.clock.is_none() {
            self.clock = Some(now());
        }
        self.v += velocity;
    }

    /// Current position.
    pub fn value(&self) -> f32 {
        self.x
    }

    /// Current velocity (units/s).
    pub fn velocity(&self) -> f32 {
        self.v
    }

    /// Where it is going.
    pub fn target(&self) -> f32 {
        self.target
    }

    /// At rest on the target (no frames needed).
    pub fn is_settled(&self) -> bool {
        self.clock.is_none()
    }

    /// Integrates `dt` seconds of physics (tests and fixed-step callers) and moves its internal
    /// clock forward by the same amount. Returns the position. A negative or non-finite `dt`
    /// counts as zero (a non-finite one would panic in `Duration::from_secs_f32`).
    pub fn step(&mut self, dt: f32) -> f32 {
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        self.integrate(dt);
        if let Some(c) = self.clock {
            self.clock = Some(c + std::time::Duration::from_secs_f32(dt));
        }
        self.x
    }

    /// Integrates up to `at` (real elapsed time since the last call, capped at 0.25 s).
    pub fn advance_to(&mut self, at: Instant) -> f32 {
        let Some(last) = self.clock else {
            return self.x;
        };
        let dt = at
            .saturating_duration_since(last)
            .as_secs_f32()
            .min(MAX_GAP);
        if at > last {
            self.clock = Some(at);
        }
        self.integrate(dt);
        self.x
    }

    /// The physics: semi-implicit Euler in steps of at most [`STEP`]; snaps and stops at rest.
    fn integrate(&mut self, dt: f32) {
        if self.clock.is_none() {
            return;
        }
        if reduced_motion() {
            self.snap(self.target);
            return;
        }
        let k = self.spring.stiffness.max(1e-6);
        let c = self.spring.damping.max(0.0);
        let m = self.spring.mass.max(1e-6);
        let mut left = dt;
        while left > 0.0 {
            let h = left.min(STEP);
            let force = -k * (self.x - self.target) - c * self.v;
            self.v += force / m * h;
            self.x += self.v * h;
            left -= h;
            if (self.x - self.target).abs() < self.rest_delta && self.v.abs() < self.rest_speed {
                self.snap(self.target);
                return;
            }
        }
    }

    /// For `render`: integrates up to [`now`](super::now) and asks for the next frame while it moves.
    /// Settled, it returns the target and asks for nothing.
    pub fn tick(&mut self, window: &Window) -> f32 {
        let x = self.advance_to(now());
        if !self.is_settled() {
            request_frame(window);
        }
        x
    }
}
