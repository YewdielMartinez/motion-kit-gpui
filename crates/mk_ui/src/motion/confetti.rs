//! Lote 1e: `Confetti` (web `confetti()`: 45 paper pieces thrown from a point, with gravity, drag,
//! spin and fade; one-shot).
//!
//! The web steps the physics once per 60 fps frame. Here the same recurrence is solved in closed
//! form, so a piece's position is a **pure function of the time since the start and a seed**: no
//! state, no buffer, no allocation per frame, the same picture at any frame rate, and the same
//! picture in a test. Per frame `n`: `x += vx; y += vy; vy += gravity; vx *= drag; vy *= drag;
//! alpha -= decay`, with `gravity = 0.15`, `drag = 0.98`, speed 2-8 px, a lift of 2 px, size 3-7
//! and decay 0.015-0.03 (the web `TIMING.confetti`).
//!
//! - **One-shot.** The caller keeps an `Option<Instant>` set to `Some(`[`now`]`())` on the event.
//!   The element paints until the last piece has faded ([`Confetti::DURATION`]) and asks for
//!   frames only until then.
//! - **Decorative.** Reduced motion paints nothing and asks for nothing.
//! - **Capped.** At most [`Confetti::MAX_COUNT`] pieces; each is one small filled polygon.
//!
//! ```no_run
//! use std::time::Instant;
//! use gpui::{IntoElement, ParentElement, Styled, div, px};
//! use mk_ui::motion::Confetti;
//! use mk_theme::Theme;
//!
//! // `done_at: Option<Instant>` is set to `Some(now())` when the task succeeds. Change the seed
//! // per celebration (a counter next to `done_at`) so two bursts do not look identical.
//! fn success(theme: &Theme, done_at: Option<Instant>, celebrations: u64) -> impl IntoElement {
//!     div().relative().size(px(200.)).child(
//!         Confetti::themed(theme).seed(celebrations).started(done_at),
//!     )
//! }
//! ```

use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Hsla, IntoElement, PathBuilder, Pixels, Point, RenderOnce, Styled, Window, canvas,
    point, px,
};
use mk_theme::Theme;

use super::burst::{ParticleColors, elapsed_secs};
use super::{now, reduced_motion, request_frame};

/// The web's frame, the unit its constants are in.
const FRAME_HZ: f32 = 60.0;
const GRAVITY: f32 = 0.15;
const DRAG: f32 = 0.98;
const SPEED: (f32, f32) = (2.0, 8.0);
const LIFT: f32 = 2.0;
const RADIUS: (f32, f32) = (3.0, 7.0);
const DECAY: (f32, f32) = (0.015, 0.03);
const SPIN: f32 = 2.5;

/// SplitMix64: the whole random source (a seed and an index give the same piece every time).
fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// A value in `0..1` for `(seed, piece, channel)`.
fn unit(seed: u64, piece: usize, channel: u64) -> f32 {
    let h = mix(seed ^ mix(piece as u64 ^ channel.wrapping_mul(0xA24B_AED4_963E_E407)));
    // 24 bits fit an f32 mantissa exactly.
    (h >> 40) as f32 / (1u64 << 24) as f32
}

fn between(range: (f32, f32), u: f32) -> f32 {
    range.0 + (range.1 - range.0) * u
}

/// One piece of confetti at an instant, relative to the throw point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConfettiPiece {
    /// Offset from the origin in pixels (`y` grows downward).
    pub x: f32,
    /// Offset from the origin in pixels.
    pub y: f32,
    /// `0..=1`; the piece is gone at 0.
    pub alpha: f32,
    /// Rotation in degrees.
    pub rotation: f32,
    /// Half the piece's width; its height equals this radius.
    pub radius: f32,
    /// Index into the colour list.
    pub color: usize,
}

/// Paper pieces thrown from a point that fall, slow down, spin and fade, the web `confetti()`.
/// See the [module docs](self).
///
/// The canvas is `absolute` and fills its parent; pieces start at the parent's centre unless
/// [`Confetti::origin`] moves the throw point. Pieces are not clipped to the parent (give an
/// ancestor `overflow_hidden()` to clip them).
///
/// ```
/// use std::time::Instant;
/// use mk_ui::motion::Confetti;
///
/// let confetti = Confetti::new([gpui::hsla(0.4, 0.7, 0.5, 1.0)]).seed(7).count(45);
/// // The same seed and time always give the same piece.
/// assert_eq!(confetti.piece(3, 0.4), confetti.piece(3, 0.4));
/// // A different seed gives a different throw.
/// assert_ne!(confetti.piece(3, 0.4), confetti.seed(8).piece(3, 0.4));
/// assert!(!confetti.started(None::<Instant>).is_active());
/// ```
#[derive(Clone, Copy, Debug, IntoElement)]
pub struct Confetti {
    started: Option<Instant>,
    colors: ParticleColors,
    count: usize,
    seed: u64,
    origin: Option<Point<Pixels>>,
}

impl Confetti {
    /// How long until the slowest-fading piece is gone (1 / 0.015 frames at 60 Hz).
    pub const DURATION: Duration = Duration::from_millis(1112);
    /// Most pieces (the web default is 45).
    pub const MAX_COUNT: usize = 120;
    /// The default number of pieces.
    pub const DEFAULT_COUNT: usize = 45;

    /// 45 pieces in these colours (up to 8; empty falls back to a single grey). Not started.
    pub fn new<C: Into<Hsla>>(colors: impl IntoIterator<Item = C>) -> Self {
        Self {
            started: None,
            colors: ParticleColors::from_iter(colors)
                .unwrap_or_else(|| ParticleColors::one(gpui::hsla(0.0, 0.0, 0.6, 1.0))),
            count: Self::DEFAULT_COUNT,
            seed: 0x00C0_FFEE,
            origin: None,
        }
    }

    /// [`Confetti::new`] in the theme's accent family (the web uses the primary, tertiary and
    /// secondary roles and their containers): accent, strong accent, soft accent and soft
    /// secondary, plus success, warning and info.
    pub fn themed(theme: &Theme) -> Self {
        let roles = theme.mk_roles();
        let c = &theme.colors;
        Self::new([
            Hsla::from(c.accent),
            c.accent_strong.into(),
            mk_theme::rgb(roles.accent_soft).into(),
            mk_theme::rgb(roles.secondary_soft).into(),
            c.success.into(),
            c.warning.into(),
            c.info.into(),
        ])
    }

    /// Number of pieces, clamped to `1..=`[`Confetti::MAX_COUNT`].
    #[must_use]
    pub fn count(mut self, count: usize) -> Self {
        self.count = count.clamp(1, Self::MAX_COUNT);
        self
    }

    /// The random seed. The default is fixed: pass a different one per celebration for variety,
    /// and the same one in tests for identical positions.
    #[must_use]
    pub fn seed(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }

    /// Throws from this point, relative to the canvas' top-left, instead of its centre.
    #[must_use]
    pub fn origin(mut self, origin: Point<Pixels>) -> Self {
        self.origin = Some(origin);
        self
    }

    /// When the throw happened (`Some(`[`now`]`())` on the event). `None` is idle.
    #[must_use]
    pub fn started(mut self, started: impl Into<Option<Instant>>) -> Self {
        self.started = started.into();
        self
    }

    /// Number of pieces.
    pub fn piece_count(&self) -> usize {
        self.count
    }

    /// Whether some piece is still visible (and so frames are asked for): started, younger than
    /// [`DURATION`](Confetti::DURATION) and motion is not reduced.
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

    /// Piece `i` at `t` seconds after the throw. Always returns the piece, even once it has faded
    /// (check [`ConfettiPiece::alpha`]).
    pub fn piece(&self, i: usize, t: f32) -> ConfettiPiece {
        let s = self.seed;
        let angle = unit(s, i, 1) * std::f32::consts::TAU;
        let speed = between(SPEED, unit(s, i, 2));
        let vx0 = angle.cos() * speed;
        let vy0 = angle.sin() * speed - LIFT;
        let radius = between(RADIUS, unit(s, i, 3));
        let decay = between(DECAY, unit(s, i, 4));
        let rot0 = unit(s, i, 5) * 360.0;
        let spin = (unit(s, i, 6) * 2.0 - 1.0) * SPIN;
        let color = (unit(s, i, 7) * self.colors.len() as f32) as usize;

        // Closed form of the per-frame recurrence, with `n` frames (fractional is fine).
        let n = (t * FRAME_HZ).max(0.0);
        let dn = DRAG.powf(n);
        let geo = (1.0 - dn) / (1.0 - DRAG); // sum of DRAG^k for k in 0..n
        ConfettiPiece {
            x: vx0 * geo,
            y: vy0 * geo + GRAVITY * DRAG / (1.0 - DRAG) * (n - geo),
            alpha: (1.0 - decay * n).clamp(0.0, 1.0),
            rotation: rot0 + spin * n,
            radius,
            color: color.min(self.colors.len() - 1),
        }
    }

    fn paint(&self, t: f32, bounds: Bounds<Pixels>, window: &mut Window) {
        let origin = match self.origin {
            Some(o) => bounds.origin + o,
            None => bounds.center(),
        };
        let (ox, oy) = (f32::from(origin.x), f32::from(origin.y));
        for i in 0..self.count {
            let p = self.piece(i, t);
            if p.alpha <= 0.0 {
                continue;
            }
            // The web draws `fillRect(-r, -r/2, 2r, r)` rotated about the piece's centre.
            let (sin, cos) = p.rotation.to_radians().sin_cos();
            let corner = |lx: f32, ly: f32| {
                point(
                    px(ox + p.x + lx * cos - ly * sin),
                    px(oy + p.y + lx * sin + ly * cos),
                )
            };
            let (hw, hh) = (p.radius, p.radius * 0.5);
            let quad = [
                corner(-hw, -hh),
                corner(hw, -hh),
                corner(hw, hh),
                corner(-hw, hh),
            ];
            let mut builder = PathBuilder::fill();
            builder.add_polygon(&quad, true);
            if let Ok(path) = builder.build() {
                window.paint_path(path, self.colors.get(p.color).opacity(p.alpha));
            }
        }
    }
}

impl RenderOnce for Confetti {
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
    use gpui::{Context, IntoElement, ParentElement, Render, Styled, TestAppContext, div, px};

    use super::*;
    use crate::motion::testing::{
        self, FrameProbe, advance, freeze_clock, reduced_motion_override,
    };

    fn confetti() -> Confetti {
        Confetti::new([
            gpui::hsla(0.4, 0.7, 0.5, 1.0),
            gpui::hsla(0.1, 0.7, 0.5, 1.0),
        ])
    }

    /// The web recurrence, one 60 Hz frame at a time, for the closed form to be checked against.
    fn simulate(c: &Confetti, i: usize, frames: u32) -> (f32, f32, f32) {
        let p0 = c.piece(i, 0.0);
        assert_eq!((p0.x, p0.y), (0.0, 0.0));
        let s = c.seed;
        let angle = unit(s, i, 1) * std::f32::consts::TAU;
        let speed = between(SPEED, unit(s, i, 2));
        let (mut vx, mut vy) = (angle.cos() * speed, angle.sin() * speed - LIFT);
        let decay = between(DECAY, unit(s, i, 4));
        let (mut x, mut y, mut a) = (0.0, 0.0, 1.0_f32);
        for _ in 0..frames {
            x += vx;
            y += vy;
            vy += GRAVITY;
            vx *= DRAG;
            vy *= DRAG;
            a -= decay;
        }
        (x, y, a.clamp(0.0, 1.0))
    }

    #[test]
    fn positions_are_deterministic_per_seed() {
        let c = confetti().seed(42);
        for i in 0..c.piece_count() {
            assert_eq!(c.piece(i, 0.3), c.piece(i, 0.3));
        }
        let other = c.seed(43);
        assert_ne!(c.piece(0, 0.3), other.piece(0, 0.3));
        // Different pieces differ from each other.
        assert_ne!(c.piece(0, 0.3), c.piece(1, 0.3));
    }

    #[test]
    fn the_closed_form_matches_the_web_recurrence() {
        let c = confetti().seed(9);
        for i in 0..10 {
            for frames in [0_u32, 1, 2, 10, 30, 60, 66] {
                let (x, y, a) = simulate(&c, i, frames);
                let p = c.piece(i, frames as f32 / FRAME_HZ);
                assert!((p.x - x).abs() < 1e-2, "x {i} {frames}: {} vs {x}", p.x);
                assert!((p.y - y).abs() < 1e-2, "y {i} {frames}: {} vs {y}", p.y);
                assert!((p.alpha - a).abs() < 1e-3, "alpha {i} {frames}");
            }
        }
    }

    #[test]
    fn pieces_start_in_range_fall_and_fade_out() {
        let c = confetti().seed(1).count(Confetti::MAX_COUNT);
        for i in 0..c.piece_count() {
            let p = c.piece(i, 0.0);
            assert_eq!((p.x, p.y, p.alpha), (0.0, 0.0, 1.0));
            assert!((RADIUS.0..=RADIUS.1).contains(&p.radius), "{p:?}");
            assert!(p.color < 2);
            // Gravity wins in the end: every piece is below the throw point, and gone, by the
            // time the slowest one fades (1112 ms).
            let end = c.piece(i, Confetti::DURATION.as_secs_f32());
            assert_eq!(end.alpha, 0.0, "{end:?}");
            let late = c.piece(i, 2.0);
            assert!(late.y > 0.0, "{late:?}");
        }
        // Early on, some piece went up (lift 2 and a random direction).
        assert!((0..c.piece_count()).any(|i| c.piece(i, 0.1).y < -5.0));
    }

    #[test]
    fn count_is_capped_and_colors_fall_back() {
        assert_eq!(confetti().count(10_000).piece_count(), Confetti::MAX_COUNT);
        assert_eq!(confetti().count(0).piece_count(), 1);
        assert_eq!(confetti().piece_count(), Confetti::DEFAULT_COUNT);
        let none = Confetti::new(Vec::<Hsla>::new());
        assert_eq!(none.piece(0, 0.1).color, 0);
    }

    #[test]
    fn it_finishes_and_reduced_motion_skips_it() {
        let _clock = freeze_clock();
        let start = now();
        {
            let _r = reduced_motion_override(false);
            let c = confetti().started(start);
            assert!(c.is_active());
            advance(Duration::from_millis(1111));
            assert!(c.is_active());
            advance(Duration::from_millis(2));
            assert!(!c.is_active());
            assert!(!confetti().is_active(), "never started");
        }
        let _r = reduced_motion_override(true);
        assert!(!confetti().started(now()).is_active());
    }

    struct Host {
        confetti: Confetti,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl IntoElement {
            div().relative().size(px(200.)).child(self.confetti)
        }
    }

    #[gpui::test]
    fn it_requests_frames_only_while_it_runs(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Host {
            confetti: confetti(),
        });
        testing::assert_idle(vcx);

        view.update(vcx, |v, _| v.confetti = confetti().started(now()));
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert!(probe.requested() > 0, "running confetti asks for frames");

        testing::settle(vcx);
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_never_requests_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Host {
            confetti: confetti(),
        });
        view.update(vcx, |v, _| v.confetti = confetti().started(now()));
        testing::assert_idle(vcx);
    }
}
