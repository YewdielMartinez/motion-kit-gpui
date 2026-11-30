//! Lote 1e: `Burst` (web `burst()`: an expanding ring plus 7 pairs of radial particles on a
//! canvas, one-shot, removed when done).
//!
//! The web version has no randomness (the angles are `i / count * 2 pi - pi / 2`), so a `Burst` is
//! deterministic by construction: the same start instant gives the same picture.
//!
//! - **One-shot.** The caller keeps an `Option<Instant>` (from [`now`]) and sets it when the event
//!   happens (a click, a like). The element paints for [`Burst::DURATION`], asks for frames only
//!   while it runs and paints nothing afterwards, so clearing the `Option` is optional.
//! - **Decorative.** Under reduced motion it paints nothing (the web `reduced()` path skips the
//!   particles) and asks for no frames.
//! - **Cheap.** No path tessellation and no allocation per frame: the particles and the ring are
//!   rounded quads (`paint_quad`), at most [`Burst::MAX_COUNT`] x 2 + 1 of them.
//!
//! ```no_run
//! use std::time::Instant;
//! use gpui::{IntoElement, ParentElement, Styled, div, px};
//! use mk_ui::motion::{Burst, now};
//! use mk_theme::Theme;
//!
//! // State: `burst_at: Option<Instant>`, set to `Some(now())` on click.
//! fn like_button(theme: &Theme, burst_at: Option<Instant>) -> impl IntoElement {
//!     div()
//!         .relative()
//!         .size(px(40.))
//!         // The canvas fills its parent and bursts from the centre.
//!         .child(Burst::themed(theme).started(burst_at))
//! }
//! ```

use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Hsla, IntoElement, Pixels, Point, RenderOnce, Styled, Window, canvas, point, px,
    size, transparent_black,
};
use mk_theme::Theme;

use super::{now, reduced_motion, request_frame};

/// Most colours a particle effect cycles through (extra ones are ignored; no allocation).
const MAX_COLORS: usize = 8;

/// A tiny fixed list of colours shared by [`Burst`] and the confetti.
#[derive(Clone, Copy, Debug)]
pub(super) struct ParticleColors {
    list: [Hsla; MAX_COLORS],
    len: usize,
}

impl ParticleColors {
    pub(super) fn from_iter<C: Into<Hsla>>(colors: impl IntoIterator<Item = C>) -> Option<Self> {
        let mut out = Self {
            list: [Hsla::default(); MAX_COLORS],
            len: 0,
        };
        for c in colors.into_iter().take(MAX_COLORS) {
            out.list[out.len] = c.into();
            out.len += 1;
        }
        (out.len > 0).then_some(out)
    }

    pub(super) fn one(color: impl Into<Hsla>) -> Self {
        let mut list = [Hsla::default(); MAX_COLORS];
        list[0] = color.into();
        Self { list, len: 1 }
    }

    pub(super) fn get(&self, i: usize) -> Hsla {
        self.list[i % self.len]
    }

    pub(super) fn len(&self) -> usize {
        self.len
    }
}

/// `power2.out`: GSAP's quadratic ease-out.
fn power2_out(t: f32) -> f32 {
    1.0 - (1.0 - t) * (1.0 - t)
}

/// `power3.out`: GSAP's cubic ease-out.
fn power3_out(t: f32) -> f32 {
    let u = 1.0 - t;
    1.0 - u * u * u
}

/// `power2.in`.
fn power2_in(t: f32) -> f32 {
    t * t
}

/// Seconds since `start` at `at` (zero when `at` is earlier).
pub(super) fn elapsed_secs(start: Instant, at: Instant) -> f32 {
    at.saturating_duration_since(start).as_secs_f32()
}

/// One particle of a [`Burst`] at an instant: where it is relative to the burst's centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BurstDot {
    /// Offset from the centre, in pixels.
    pub dx: f32,
    /// Offset from the centre, in pixels.
    pub dy: f32,
    /// Diameter in pixels (already scaled by the particle's grow and shrink).
    pub diameter: f32,
    /// `0..=1`.
    pub alpha: f32,
    /// Index into the colour list.
    pub color: usize,
}

/// The expanding ring of a [`Burst`] at an instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BurstRing {
    /// Multiple of the ring's base radius (`0.3` growing to `1.6`).
    pub scale: f32,
    /// `0..=1`.
    pub alpha: f32,
}

/// Particles flying out of a point: an expanding ring and `count` pairs of dots (a big one and a
/// smaller one that trails by a turn), the web `burst()`. See the [module docs](self).
///
/// The canvas is `absolute` and fills its parent (give the parent `.relative()` and a size); the
/// burst starts at the parent's centre unless [`Burst::origin`] moves it. The ring's base radius
/// is half the parent's smaller side, as in the web (`width: 100%`).
///
/// ```
/// use std::time::Instant;
/// use mk_ui::motion::Burst;
///
/// let burst = Burst::new(gpui::hsla(0.58, 1.0, 0.5, 1.0)).count(7).distance(gpui::px(28.));
/// assert_eq!(burst.dot_count(), 14);
/// // Nothing has started: nothing to paint, nothing asks for frames.
/// assert!(!burst.started(None::<Instant>).is_active());
/// ```
#[derive(Clone, Copy, Debug, IntoElement)]
pub struct Burst {
    started: Option<Instant>,
    colors: ParticleColors,
    count: usize,
    distance: f32,
    dot: f32,
    ring: bool,
    origin: Option<Point<Pixels>>,
}

impl Burst {
    /// How long a burst lives: the particles start at 0.05 s, fly for 0.45 s and fade out from
    /// 0.38 s for 0.3 s (web timeline).
    pub const DURATION: Duration = Duration::from_millis(680);
    /// Most particle pairs (the web's particle button clamps to 3-16).
    pub const MAX_COUNT: usize = 16;

    const RING_SECS: f32 = 0.5;
    const FLY_START: f32 = 0.05;
    const FLY_SECS: f32 = 0.45;
    const FADE_START: f32 = 0.38;
    const FADE_SECS: f32 = 0.3;

    /// A burst of 7 pairs flying 28 px, in one colour, with the ring. Not started.
    pub fn new(color: impl Into<Hsla>) -> Self {
        Self {
            started: None,
            colors: ParticleColors::one(color),
            count: 7,
            distance: 28.0,
            dot: 6.0,
            ring: true,
            origin: None,
        }
    }

    /// [`Burst::new`] in the theme's `accent` (`--mk-accent`).
    pub fn themed(theme: &Theme) -> Self {
        Self::new(theme.colors.accent)
    }

    /// The colours the particles cycle through (up to 8; the first also tints the ring). An empty
    /// list keeps the current ones.
    #[must_use]
    pub fn colors<C: Into<Hsla>>(mut self, colors: impl IntoIterator<Item = C>) -> Self {
        if let Some(c) = ParticleColors::from_iter(colors) {
            self.colors = c;
        }
        self
    }

    /// Pairs of particles, clamped to `1..=`[`Burst::MAX_COUNT`] (default 7).
    #[must_use]
    pub fn count(mut self, count: usize) -> Self {
        self.count = count.clamp(1, Self::MAX_COUNT);
        self
    }

    /// How far the big particles fly, in pixels (default 28).
    #[must_use]
    pub fn distance(mut self, distance: Pixels) -> Self {
        self.distance = f32::from(distance).max(0.0);
        self
    }

    /// Diameter of the big particles, in pixels (default 6; the trailing ones are 60 %).
    #[must_use]
    pub fn size(mut self, size: Pixels) -> Self {
        self.dot = f32::from(size).max(0.0);
        self
    }

    /// Whether the expanding ring is drawn (default `true`).
    #[must_use]
    pub fn ring(mut self, ring: bool) -> Self {
        self.ring = ring;
        self
    }

    /// Bursts from this point, relative to the canvas' top-left, instead of its centre.
    #[must_use]
    pub fn origin(mut self, origin: Point<Pixels>) -> Self {
        self.origin = Some(origin);
        self
    }

    /// When the burst started (`Some(`[`now`]`())` on the event). `None` is idle.
    #[must_use]
    pub fn started(mut self, started: impl Into<Option<Instant>>) -> Self {
        self.started = started.into();
        self
    }

    /// Number of particles (two per pair).
    pub fn dot_count(&self) -> usize {
        self.count * 2
    }

    /// Whether this burst still has something to paint (and so asks for frames): started, not yet
    /// [`DURATION`](Burst::DURATION) old and motion is not reduced.
    pub fn is_active(&self) -> bool {
        self.is_active_at(now())
    }

    fn is_active_at(&self, at: Instant) -> bool {
        match self.started {
            Some(start) if !reduced_motion() => {
                elapsed_secs(start, at) < Self::DURATION.as_secs_f32()
            }
            _ => false,
        }
    }

    /// The ring `t` seconds after the start; `None` when it is off or has faded.
    pub fn ring_at(&self, t: f32) -> Option<BurstRing> {
        if !self.ring || !(0.0..Self::RING_SECS).contains(&t) {
            return None;
        }
        let e = power2_out(t / Self::RING_SECS);
        Some(BurstRing {
            scale: 0.3 + 1.3 * e,
            alpha: 0.9 * (1.0 - e),
        })
    }

    /// Particle `k` (0 big, 1 small and trailing) of pair `i`, `t` seconds after the start; `None`
    /// before it launches, after it vanishes or out of range.
    pub fn dot_at(&self, i: usize, k: usize, t: f32) -> Option<BurstDot> {
        if i >= self.count || k > 1 || t < Self::FLY_START {
            return None;
        }
        let fly = power3_out(((t - Self::FLY_START) / Self::FLY_SECS).clamp(0.0, 1.0));
        let fade = power2_in(((t - Self::FADE_START) / Self::FADE_SECS).clamp(0.0, 1.0));
        let scale = fly * (1.0 - fade);
        if scale <= 0.0 {
            return None;
        }
        let angle =
            i as f32 / self.count as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let (turn, reach, base) = if k == 0 {
            (0.0, self.distance, self.dot)
        } else {
            (0.32, self.distance * 0.72, self.dot * 0.6)
        };
        let a = angle + turn;
        Some(BurstDot {
            dx: a.cos() * reach * fly,
            dy: a.sin() * reach * fly,
            diameter: base * scale,
            alpha: 1.0 - fade,
            color: i + k,
        })
    }

    fn paint(&self, t: f32, bounds: Bounds<Pixels>, window: &mut Window) {
        let centre = match self.origin {
            Some(o) => bounds.origin + o,
            None => bounds.center(),
        };
        if let Some(ring) = self.ring_at(t) {
            let base = f32::from(bounds.size.width.min(bounds.size.height)) * 0.5;
            let r = base * ring.scale;
            if r >= 1.0 {
                let color = self.colors.get(0).opacity(ring.alpha);
                window.paint_quad(gpui::PaintQuad {
                    bounds: Bounds::centered_at(centre, size(px(r * 2.0), px(r * 2.0))),
                    corner_radii: gpui::Corners::all(px(r)),
                    background: transparent_black().into(),
                    border_widths: gpui::Edges::all(px(2.0)),
                    border_color: color,
                    border_style: gpui::BorderStyle::default(),
                });
            }
        }
        for i in 0..self.count {
            for k in 0..2 {
                let Some(d) = self.dot_at(i, k, t) else {
                    continue;
                };
                if d.diameter <= 0.05 {
                    continue;
                }
                let at = point(centre.x + px(d.dx), centre.y + px(d.dy));
                window.paint_quad(gpui::quad(
                    Bounds::centered_at(at, size(px(d.diameter), px(d.diameter))),
                    px(d.diameter * 0.5),
                    self.colors.get(d.color).opacity(d.alpha),
                    px(0.),
                    transparent_black(),
                    gpui::BorderStyle::default(),
                ));
            }
        }
    }
}

impl RenderOnce for Burst {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let at = now();
        let t = self.started.map_or(0.0, |s| elapsed_secs(s, at));
        let active = self.is_active_at(at);
        if active {
            request_frame(window);
        }
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                if active {
                    self.paint(t, bounds, window);
                }
            },
        )
        .absolute()
        .size_full()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{Context, IntoElement, ParentElement, Render, Styled, TestAppContext, div, px};

    use super::*;
    use crate::motion::testing::{
        self, FrameProbe, advance, freeze_clock, reduced_motion_override,
    };

    fn burst() -> Burst {
        Burst::new(gpui::hsla(0.58, 1.0, 0.5, 1.0))
    }

    #[test]
    fn particles_are_deterministic_radial_and_end() {
        let _r = reduced_motion_override(false);
        let b = burst();
        // Same inputs, same outputs.
        assert_eq!(b.dot_at(0, 0, 0.2), b.dot_at(0, 0, 0.2));
        // Pair 0 flies straight up (angle -90 degrees): dx ~ 0, dy < 0.
        let d = b.dot_at(0, 0, 0.3).unwrap();
        assert!(d.dx.abs() < 1e-3 && d.dy < -10.0, "{d:?}");
        // Before launch and after the fade there is nothing.
        assert!(b.dot_at(0, 0, 0.0).is_none());
        assert!(b.dot_at(0, 0, 0.7).is_none());
        // The big particle never flies further than `distance`.
        for step in 0..70 {
            let t = step as f32 / 100.0;
            for i in 0..7 {
                if let Some(d) = b.dot_at(i, 0, t) {
                    assert!(d.dx.hypot(d.dy) <= 28.001, "{d:?}");
                    assert!(d.diameter <= 6.001);
                }
            }
        }
        // The ring grows from 0.3 to 1.6 and fades out.
        let r0 = b.ring_at(0.0).unwrap();
        assert!((r0.scale - 0.3).abs() < 1e-5 && (r0.alpha - 0.9).abs() < 1e-5);
        assert!(b.ring_at(0.49).unwrap().scale > 1.5);
        assert!(b.ring_at(0.5).is_none());
        assert!(!b.ring(false).ring_at(0.1).is_some());
    }

    #[test]
    fn count_and_colors_are_capped() {
        assert_eq!(burst().count(500).dot_count(), Burst::MAX_COUNT * 2);
        assert_eq!(burst().count(0).dot_count(), 2);
        let many = (0..20).map(|i| gpui::hsla(i as f32 / 20.0, 1.0, 0.5, 1.0));
        let b = burst().colors(many);
        assert_eq!(b.colors.len(), MAX_COLORS);
        // An empty list keeps the old colours.
        assert_eq!(burst().colors(Vec::<Hsla>::new()).colors.len(), 1);
    }

    #[test]
    fn it_finishes_and_reduced_motion_skips_it() {
        let _clock = freeze_clock();
        let start = now();
        {
            let _r = reduced_motion_override(false);
            let b = burst().started(start);
            assert!(b.is_active());
            advance(Duration::from_millis(679));
            assert!(b.is_active());
            advance(Duration::from_millis(2));
            assert!(!b.is_active());
            assert!(!burst().is_active(), "never started");
        }
        let _r = reduced_motion_override(true);
        assert!(!burst().started(now()).is_active());
    }

    struct Host {
        burst: Burst,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl IntoElement {
            div().relative().size(px(40.)).child(self.burst)
        }
    }

    #[gpui::test]
    fn it_requests_frames_only_while_it_runs(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Host { burst: burst() });
        // At rest: 0 frames.
        testing::assert_idle(vcx);

        view.update(vcx, |v, _| v.burst = burst().started(now()));
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert!(probe.requested() > 0, "a running burst asks for frames");

        testing::settle(vcx);
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_never_requests_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Host { burst: burst() });
        view.update(vcx, |v, _| v.burst = burst().started(now()));
        testing::assert_idle(vcx);
    }
}
