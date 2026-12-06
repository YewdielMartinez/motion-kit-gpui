//! Shared pieces of the count badge: the visual `"99+"` format, the `rollDigits` row and the
//! `badge-button` pop pose.
//!
//! Used by `IconButton::badge` (`components/badge-button/engine.ts:68-82`): digits roll with
//! `rollDigits` (0.34 s, `:79`) and the badge pops from `(scale .35, y 7)` when it appears or
//! `(.8, 0)` when it changes, 0.5 s `POP` / `SWATCH` (`:71-72`). It lives in its own module so
//! `button.rs` (also edited elsewhere) only gets an additive hook; `notification_bell.rs` keeps its
//! own badge untouched.
//!
//! GPUI cannot scale text: the box shrinks with the pose and the row is clipped, which is invisible
//! under the near-zero opacity at the start of the pop (`docs/teoria-de-diseno.md` §8.3).

use std::time::{Duration, Instant};

use gpui::{FontWeight, Hsla, SharedString};
use mk_theme::motion::ease;

use crate::motion::{self, RollAlign, RollingText};

/// Count from which the badge reads `"99+"` (`badge-button/engine.ts:83`).
pub(crate) const MAX_COUNT: usize = 99;
/// Length of the badge pop (`badge-button/engine.ts:72`).
pub(crate) const POP_DURATION: Duration = Duration::from_millis(500);
/// Length of the digits' roll (`badge-button/engine.ts:79`).
pub(crate) const ROLL_DURATION: Duration = Duration::from_millis(340);
/// Scale the badge comes from when it first appears (`badge-button/engine.ts:71`).
pub(crate) const APPEAR_SCALE: f32 = 0.35;
/// Vertical offset it comes from when it first appears (`badge-button/engine.ts:71`).
pub(crate) const APPEAR_OFFSET: f32 = 7.0;
/// Scale it comes from when its value changes (`badge-button/engine.ts:71`).
pub(crate) const CHANGE_SCALE: f32 = 0.8;

/// The visual text of a count: `99+` above [`MAX_COUNT`] (`badge-button/engine.ts:83`,
/// `notification-bell/engine.ts:72`).
pub(crate) fn format_count(count: usize, max: usize) -> SharedString {
    if count > max {
        SharedString::from(format!("{max}+"))
    } else {
        count.to_string().into()
    }
}

/// Rounds and clamps an arbitrary number to a non-negative integer
/// (`badge-button/engine.ts:27`).
#[cfg(test)]
pub(crate) fn normalize_count(value: f64) -> usize {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    value.round().min(usize::MAX as f64) as usize
}

/// The `rollDigits` row of a badge: right-aligned, tabular digits, `duration` per changed cell.
pub(crate) fn roller(
    text: impl Into<String>,
    family: &'static str,
    size: f32,
    line_height: f32,
    weight: FontWeight,
    color: Hsla,
    duration: Duration,
) -> RollingText {
    let mut rolling = RollingText::new(text)
        .font_family(family)
        .text_size(gpui::px(size))
        .line_height(gpui::px(line_height))
        .font_weight(weight)
        .text_color(color)
        .align(RollAlign::Right)
        .duration(duration);
    let current = rolling.text().to_string();
    rolling.jump_to(current);
    rolling
}

/// The `badge-button` pop pose at `at`: the badge's scale and vertical offset from its resting
/// place (`badge-button/engine.ts:71-72`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BadgePose {
    pub(crate) scale: f32,
    /// Positive moves the badge down (`y: 7 -> 0`).
    pub(crate) offset: f32,
}

impl BadgePose {
    /// In place at full size.
    pub(crate) const REST: Self = Self {
        scale: 1.0,
        offset: 0.0,
    };
}

/// The pose of the pop that started at `start` (`appearing` when the badge came from hidden, so it
/// uses the larger `(.35, 7)` start and the `POP` curve). [`BadgePose::REST`] with no start, when it
/// finished and under reduced motion.
pub(crate) fn pop_at(start: Option<Instant>, appearing: bool, at: Instant) -> BadgePose {
    let Some(start) = start else {
        return BadgePose::REST;
    };
    if motion::reduced_motion() || at.saturating_duration_since(start) >= POP_DURATION {
        return BadgePose::REST;
    }
    let t = motion::progress(start, POP_DURATION, at);
    let eased = if appearing {
        ease::POP.solve(t)
    } else {
        ease::SWATCH.solve(t)
    };
    let scale_from = if appearing {
        APPEAR_SCALE
    } else {
        CHANGE_SCALE
    };
    let offset_from = if appearing { APPEAR_OFFSET } else { 0.0 };
    BadgePose {
        scale: (scale_from + (1.0 - scale_from) * eased).max(0.0),
        offset: offset_from + (0.0 - offset_from) * eased,
    }
}

/// Whether the pop that started at `start` is still moving at `at`.
pub(crate) fn pop_running_at(start: Option<Instant>, at: Instant) -> bool {
    !motion::reduced_motion()
        && start.is_some_and(|start| at.saturating_duration_since(start) < POP_DURATION)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn count_reads_ninety_nine_plus_and_rounds_to_whole_numbers() {
        assert_eq!(format_count(0, MAX_COUNT).as_ref(), "0");
        assert_eq!(format_count(99, MAX_COUNT).as_ref(), "99");
        assert_eq!(format_count(100, MAX_COUNT).as_ref(), "99+");
        assert_eq!(format_count(usize::MAX, MAX_COUNT).as_ref(), "99+");
        assert_eq!(normalize_count(-3.0), 0);
        assert_eq!(normalize_count(2.6), 3);
        assert_eq!(normalize_count(f64::NAN), 0);
    }

    #[test]
    fn appearing_pop_starts_small_and_low_and_ends_in_place() {
        let _r = crate::motion::testing::reduced_motion_override(false);
        let _clock = crate::motion::testing::freeze_clock();
        let t0 = motion::now();
        let start = pop_at(Some(t0), true, t0);
        assert!((start.scale - APPEAR_SCALE).abs() < 1e-6);
        assert!((start.offset - APPEAR_OFFSET).abs() < 1e-6);
        let end = pop_at(Some(t0), true, t0 + ms(500));
        assert_eq!(end, BadgePose::REST);
        // The POP curve overshoots, so the badge briefly passes full size.
        let peak = (1..500)
            .map(|i| pop_at(Some(t0), true, t0 + ms(i)).scale)
            .fold(0.0_f32, f32::max);
        assert!(peak > 1.0, "POP overshoot, got {peak}");
        assert!(!pop_running_at(Some(t0), t0 + ms(500)));
        assert!(pop_running_at(Some(t0), t0 + ms(100)));
    }

    #[test]
    fn changing_pop_starts_at_eighty_percent_without_offset() {
        let _r = crate::motion::testing::reduced_motion_override(false);
        let _clock = crate::motion::testing::freeze_clock();
        let t0 = motion::now();
        let start = pop_at(Some(t0), false, t0);
        assert!((start.scale - CHANGE_SCALE).abs() < 1e-6);
        assert_eq!(start.offset, 0.0);
        assert_eq!(pop_at(Some(t0), false, t0 + ms(500)), BadgePose::REST);
    }

    #[test]
    fn reduced_motion_and_no_start_are_the_rest_pose() {
        let _r = crate::motion::testing::reduced_motion_override(true);
        let t0 = Instant::now();
        assert_eq!(pop_at(None, true, t0), BadgePose::REST);
        assert_eq!(pop_at(Some(t0), true, t0), BadgePose::REST);
        assert!(!pop_running_at(Some(t0), t0));
    }

    #[test]
    fn the_shared_roller_shows_the_text_and_keeps_tabular_right_alignment() {
        let mut r = roller(
            "99+",
            "Test",
            12.0,
            16.0,
            FontWeight::SEMIBOLD,
            gpui::black(),
            ROLL_DURATION,
        );
        assert_eq!(r.text(), "99+");
        r.set("100");
        assert!(r.is_rolling());
    }
}
