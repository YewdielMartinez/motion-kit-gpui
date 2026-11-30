//! Staggered entrances inside one container animation.

use std::time::Duration;

use super::reduced_motion;

/// Linear progress `0..=1` of item `i` at `t_secs` seconds into a staggered animation: item `i`
/// starts at `delay + i * gap` and lasts `item` (GSAP's `stagger`). Map it with a curve. `1.0`
/// under reduced motion.
///
/// Drive the whole list from **one** start instant and one frame request (rule: one animation per
/// container, not one per item).
///
/// ```
/// use std::time::Duration;
/// use mk_ui::motion::stagger;
/// let ms = Duration::from_millis;
/// // Menu timing: 350 ms per item, 40 ms apart, after 100 ms. At 0.2 s item 0 is 0.1 s in,
/// // item 1 0.06 s, item 2 0.02 s and item 3 has not started.
/// let t: Vec<f32> = (0..4).map(|i| stagger(0.2, i, ms(350), ms(40), ms(100))).collect();
/// if !mk_ui::reduced_motion() {
///     assert!(t[0] > t[1] && t[1] > t[2] && t[3] == 0.0);
/// }
/// ```
pub fn stagger(t_secs: f32, i: usize, item: Duration, gap: Duration, delay: Duration) -> f32 {
    if reduced_motion() {
        return 1.0;
    }
    let start = delay.as_secs_f32() + i as f32 * gap.as_secs_f32();
    let dur = item.as_secs_f32();
    if dur <= 0.0 {
        return if t_secs >= start { 1.0 } else { 0.0 };
    }
    ((t_secs - start) / dur).clamp(0.0, 1.0)
}

/// A stagger timing: each item lasts `item`, consecutive items start `gap` apart, the first after
/// `delay`. The presets are the web kit's `TIMING`.
///
/// ```
/// use mk_ui::motion::Stagger;
/// let s = Stagger::MENU;
/// assert_eq!(s.total(3).as_millis(), 100 + 2 * 40 + 350);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stagger {
    pub item: Duration,
    pub gap: Duration,
    pub delay: Duration,
}

const fn ms(v: u64) -> Duration {
    Duration::from_millis(v)
}

impl Stagger {
    /// `TIMING.menu`: 350 ms, 40 ms apart, 100 ms delay.
    pub const MENU: Self = Self::new(ms(350), ms(40), ms(100));
    /// `TIMING.palette`: 100 ms, 10 ms apart.
    pub const PALETTE: Self = Self::new(ms(100), ms(10), ms(0));
    /// `TIMING.form`: 350 ms, 40 ms apart.
    pub const FORM: Self = Self::new(ms(350), ms(40), ms(0));
    /// `TIMING.landing`: 400 ms, 50 ms apart, 150 ms delay.
    pub const LANDING: Self = Self::new(ms(400), ms(50), ms(150));
    /// `TIMING.content`: 600 ms, 60 ms apart.
    pub const CONTENT: Self = Self::new(ms(600), ms(60), ms(0));
    /// `TIMING.flow` / `flowStagger`: 500 ms, 50 ms apart (`blurIn`, `flowIn`).
    pub const FLOW: Self = Self::new(ms(500), ms(50), ms(0));
    /// `TIMING.bubble` / `bubbleStagger`: chat bubbles, 700 ms, 60 ms apart.
    pub const BUBBLE: Self = Self::new(ms(700), ms(60), ms(0));
    /// `TIMING.word` / `wordStagger`: 250 ms, 50 ms apart.
    pub const WORD: Self = Self::new(ms(250), ms(50), ms(0));

    pub const fn new(item: Duration, gap: Duration, delay: Duration) -> Self {
        Self { item, gap, delay }
    }

    /// Progress of item `i` after `elapsed` (see [`stagger`]).
    pub fn progress(&self, elapsed: Duration, i: usize) -> f32 {
        stagger(elapsed.as_secs_f32(), i, self.item, self.gap, self.delay)
    }

    /// How long `n` items take in total (when the last one lands); zero for no items.
    pub fn total(&self, n: usize) -> Duration {
        if n == 0 {
            return Duration::ZERO;
        }
        self.delay
            + self
                .gap
                .saturating_mul(u32::try_from(n - 1).unwrap_or(u32::MAX))
            + self.item
    }

    /// Whether all `n` items have landed after `elapsed` (stop asking for frames then).
    pub fn is_done(&self, elapsed: Duration, n: usize) -> bool {
        reduced_motion() || elapsed >= self.total(n)
    }
}
