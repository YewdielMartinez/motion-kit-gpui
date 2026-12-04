//! Lote 4b: the staggered row entrance that the web tree-view and json-viewer share (rows that
//! slide in from the left out of a blur). gpui cannot blur, so the opacity enters on `e²`, as
//! [`enter_pose`](super::enter_pose) does (`docs/teoria-de-diseno.md` §8.3).
//!
//! | Web | Here |
//! |---|---|
//! | a branch opens: `x -6`, blur 4, 300 ms `power2.out`, 25 ms apart, first 14 rows (`tree-view/engine.ts:326`) | [`RowEnter::BRANCH_OPEN`] |
//! | nodes that just arrived: `x -8`, blur 6, 350 ms `power2.out`, 30 ms apart (`tree-view/engine.ts:303`) | [`RowEnter::WELCOME`] |
//! | "expand all": `x -6`, 300 ms `power2.out`, 12 ms apart, first 40 rows (`json-viewer/engine.ts:389`) | [`RowEnter::EXPAND_ALL`] |
//!
//! Rows past `max_rows` do not animate (the web slices them off): they show in place at once.

use std::time::{Duration, Instant};

use mk_theme::motion::gsap;

use super::reduced_motion;

/// One staggered row entrance: where the rows start, how long each takes and how far apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RowEnter {
    /// Horizontal start offset in px (negative: from the left).
    pub offset_x: f32,
    /// Length of one row's entrance.
    pub duration: Duration,
    /// Delay between consecutive rows.
    pub stagger: Duration,
    /// Rows from this index on do not animate.
    pub max_rows: usize,
}

impl RowEnter {
    /// The children of a branch that opens (`tree-view/engine.ts:326`).
    pub const BRANCH_OPEN: Self = Self {
        offset_x: -6.0,
        duration: Duration::from_millis(300),
        stagger: Duration::from_millis(25),
        max_rows: 14,
    };
    /// Nodes that were not there before (`tree-view/engine.ts:303`, `welcome`).
    pub const WELCOME: Self = Self {
        offset_x: -8.0,
        duration: Duration::from_millis(350),
        stagger: Duration::from_millis(30),
        max_rows: usize::MAX,
    };
    /// Every row after "expand all" (`json-viewer/engine.ts:389`).
    pub const EXPAND_ALL: Self = Self {
        offset_x: -6.0,
        duration: Duration::from_millis(300),
        stagger: Duration::from_millis(12),
        max_rows: 40,
    };

    /// `(offset_x_px, opacity)` of row `index` of the entrance that started at `started`, at `at`.
    /// `(0.0, 1.0)` once done, for rows past `max_rows` and under reduced motion.
    pub fn pose_at(self, index: usize, started: Instant, at: Instant) -> (f32, f32) {
        if reduced_motion() || index >= self.max_rows {
            return (0.0, 1.0);
        }
        let delay = self.stagger * index as u32;
        let elapsed = at.saturating_duration_since(started);
        if elapsed <= delay {
            return (self.offset_x, 0.0);
        }
        let p = ((elapsed - delay).as_secs_f32() / self.duration.as_secs_f32()).min(1.0);
        if p >= 1.0 {
            return (0.0, 1.0);
        }
        let e = gsap::POWER2_OUT.solve(p).clamp(0.0, 1.0);
        (self.offset_x * (1.0 - e), e * e)
    }

    /// How long an entrance of `rows` rows lasts (zero for none).
    pub fn total(self, rows: usize) -> Duration {
        let animated = rows.min(self.max_rows);
        if animated == 0 {
            return Duration::ZERO;
        }
        self.stagger * (animated as u32 - 1) + self.duration
    }

    /// Whether an entrance of `rows` rows that started at `started` still runs at `at` (never under
    /// reduced motion): the caller asks for a frame while this is `true`.
    pub fn running_at(self, rows: usize, started: Instant, at: Instant) -> bool {
        !reduced_motion() && at.saturating_duration_since(started) < self.total(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::testing::reduced_motion_override;

    #[test]
    fn rows_slide_in_from_the_left_staggered_and_settle() {
        let _full = reduced_motion_override(false);
        let t0 = Instant::now();
        let r = RowEnter::BRANCH_OPEN;
        assert_eq!(r.pose_at(0, t0, t0), (-6.0, 0.0));
        // Row 1 waits its 25 ms turn.
        assert_eq!(
            r.pose_at(1, t0, t0 + Duration::from_millis(25)),
            (-6.0, 0.0)
        );
        let (x, o) = r.pose_at(1, t0, t0 + Duration::from_millis(175));
        assert!(x > -6.0 && x < 0.0, "x={x}");
        assert!(o > 0.0 && o < 1.0, "o={o}");
        assert_eq!(
            r.pose_at(1, t0, t0 + Duration::from_millis(325)),
            (0.0, 1.0)
        );
        // Past the 14th row nothing animates (the web slices them off).
        assert_eq!(r.pose_at(14, t0, t0), (0.0, 1.0));
        assert_eq!(r.total(3), Duration::from_millis(350));
        assert_eq!(r.total(100), Duration::from_millis(25 * 13 + 300));
        assert_eq!(r.total(0), Duration::ZERO);
        assert!(r.running_at(3, t0, t0 + Duration::from_millis(349)));
        assert!(!r.running_at(3, t0, t0 + Duration::from_millis(350)));
    }

    #[test]
    fn opacity_enters_on_the_square_of_the_curve() {
        let _full = reduced_motion_override(false);
        let t0 = Instant::now();
        let r = RowEnter::WELCOME;
        let (x, o) = r.pose_at(0, t0, t0 + Duration::from_millis(175));
        let e = gsap::POWER2_OUT.solve(0.5);
        assert!((o - e * e).abs() < 1e-5);
        assert!((x - (-8.0 * (1.0 - e))).abs() < 1e-4);
        assert_eq!(
            RowEnter::EXPAND_ALL.total(40),
            Duration::from_millis(12 * 39 + 300)
        );
    }

    #[test]
    fn reduced_motion_shows_rows_in_place() {
        let _reduced = reduced_motion_override(true);
        let t0 = Instant::now();
        assert_eq!(RowEnter::BRANCH_OPEN.pose_at(0, t0, t0), (0.0, 1.0));
        assert!(!RowEnter::BRANCH_OPEN.running_at(5, t0, t0));
    }
}
