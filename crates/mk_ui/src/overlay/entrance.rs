//! The entrance of the options of an anchored surface: web `flowInMenu`
//! (`motion/entrances.ts:10-11` with `TIMING.menu`, `core/timing.ts:25`). Menu, popover and
//! select options grow from 90 % on `EASE.flow`, 350 ms each, 40 ms apart, after 100 ms, **always
//! from the last option to the first** (`reverse: true`).
//!
//! The web fades them out of a 4 px blur; GPUI has no per-element blur, so the opacity follows
//! `e²` instead of `e` (the kit's usual blur stand-in, see [`enter_pose`](crate::motion::enter_pose)).

use std::time::Duration;

use gpui::{AnyElement, IntoElement, ParentElement, Pixels, Styled, div, relative};

use crate::motion::{Pose, Stagger, ease, reduced_motion};

/// `TIMING.menu`: 350 ms per option, 40 ms apart, 100 ms delay.
pub(crate) const ITEM_TIMING: Stagger = Stagger::MENU;
/// `flowInMenu`'s `startScale`.
pub(crate) const ITEM_START_SCALE: f32 = 0.9;

/// Order in which option `ix` of `count` enters: the last option first.
fn order(ix: usize, count: usize) -> usize {
    count.saturating_sub(1).saturating_sub(ix)
}

/// The pose of option `ix` of `count`, `elapsed` after the surface opened. [`Pose::REST`] once it
/// landed and under reduced motion.
pub(crate) fn item_pose(ix: usize, count: usize, elapsed: Duration) -> Pose {
    if reduced_motion() {
        return Pose::REST;
    }
    let p = ITEM_TIMING.progress(elapsed, order(ix, count));
    if p >= 1.0 {
        return Pose::REST;
    }
    let e = ease::FLOW.solve(p).clamp(0.0, 1.0);
    Pose {
        opacity: e * e,
        scale: ITEM_START_SCALE + (1.0 - ITEM_START_SCALE) * e,
        ..Pose::REST
    }
}

/// Whether any of `count` options is still entering `elapsed` after the open (frames needed).
pub(crate) fn items_running(count: usize, elapsed: Duration) -> bool {
    !ITEM_TIMING.is_done(elapsed, count)
}

/// Wraps a full-width row of fixed `height` so it shows at `pose`: a slot of the row's height
/// (the layout does not move, as with a CSS transform) holding the row's box shrunk to
/// `pose.scale` around its centre, faded to `pose.opacity`. The row itself must fill its box
/// (`size_full()`); text keeps its size (GPUI cannot scale glyphs), the box scales.
pub(crate) fn scaled_row(row: impl IntoElement, height: Pixels, pose: Pose) -> AnyElement {
    if pose.is_rest() {
        return row.into_any_element();
    }
    div()
        .w_full()
        .h(height)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .opacity(pose.opacity)
        .child(
            div()
                .w(relative(pose.scale))
                .h(height * pose.scale)
                .flex()
                .child(row),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::testing::reduced_motion_override;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn last_option_enters_first_after_the_delay() {
        let _full = reduced_motion_override(false);
        // Before the 100 ms delay every option waits hidden at 90 %.
        let p = item_pose(0, 3, ms(50));
        assert_eq!(p.opacity, 0.0);
        assert!((p.scale - ITEM_START_SCALE).abs() < 1e-6);
        // At 200 ms the last option (order 0) has run 100 ms, the first (order 2) only 20 ms.
        let last = item_pose(2, 3, ms(200));
        let first = item_pose(0, 3, ms(200));
        assert!(last.opacity > first.opacity);
        assert!(last.scale > first.scale);
        // All three land at 100 + 2 * 40 + 350 = 530 ms.
        assert!(items_running(3, ms(529)));
        assert!(!items_running(3, ms(530)));
        assert_eq!(item_pose(0, 3, ms(530)), Pose::REST);
    }

    #[test]
    fn reduced_motion_is_at_rest_at_once() {
        let _reduced = reduced_motion_override(true);
        assert_eq!(item_pose(0, 4, Duration::ZERO), Pose::REST);
        assert!(!items_running(4, Duration::ZERO));
    }
}
