//! Hover intent: a pure open / close delay state machine shared by every surface that opens under
//! the pointer (tooltips, hover cards, preview popovers).
//!
//! The web kit keeps this timing in each recipe (`tooltip/engine.ts`, `hover-card/engine.ts`
//! `:40-41`): an **open delay** (hysteresis so passing over a trigger does not flash it) and a
//! **close delay** (so the pointer can cross the gap to another trigger). Keyboard focus opens at
//! once, `Esc` dismisses until pointer and focus leave, and a surface that opened shortly after
//! another closed (the optional [`grace`](HoverIntent::with_grace) window) skips the delay.
//!
//! The machine is pure: [`set_hovered`](HoverIntent::set_hovered) and
//! [`set_focused`](HoverIntent::set_focused) return `Some((epoch, wait))` when a timer must be
//! scheduled, and [`fire`](HoverIntent::fire) completes it later (stale epochs are ignored). It
//! never asks for animation frames on its own; the caller schedules [`fire`](HoverIntent::fire)
//! with its own timer (see `TooltipWrap`).
//!
//! ```
//! use std::time::Duration;
//! use mk_ui::motion::HoverIntent;
//!
//! // A hover card, as in the web engine: 120 ms to open, 140 ms to close.
//! let mut intent = HoverIntent::new(Duration::from_millis(120), Duration::from_millis(140));
//! let t0 = std::time::Instant::now();
//! let (epoch, wait) = intent.set_hovered(true, t0).expect("open delay");
//! assert_eq!(wait, Duration::from_millis(120));
//! assert!(intent.fire(epoch, t0 + wait));
//! assert!(intent.is_visible());
//! ```

use std::cell::Cell;
use std::time::{Duration, Instant};

thread_local! {
    static LAST_HIDDEN_AT: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Where a hover surface is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IntentPhase {
    Hidden,
    /// Waiting for the open delay.
    Waiting,
    /// On screen since `at`; `warm` when it skipped the delay.
    Shown {
        at: Instant,
        warm: bool,
    },
    /// Still on screen, hiding when the close delay ends.
    Hiding {
        at: Instant,
        warm: bool,
    },
    /// Hidden by `Esc` until pointer and focus leave.
    Dismissed,
}

/// Delay-based hover intent (open / close hysteresis) for tooltips, hover cards and previews.
///
/// See the [module docs](self) for the contract. The machine does not run timers: every pending
/// step is returned as `Some((epoch, wait))` and the caller later passes it back to
/// [`fire`](Self::fire).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HoverIntent {
    open_delay: Duration,
    close_delay: Duration,
    grace: Duration,
    hovered: bool,
    focused: bool,
    phase: IntentPhase,
    epoch: u64,
}

impl HoverIntent {
    /// Open delay used by tooltips and hover cards that do not pass one (`400 ms`).
    pub const DEFAULT_OPEN_DELAY: Duration = Duration::from_millis(400);
    /// Close delay used when none is passed (`100 ms`).
    pub const DEFAULT_CLOSE_DELAY: Duration = Duration::from_millis(100);
    /// Warm window used when none is passed (`400 ms`, the tooltip's `< 400 ms` rule).
    pub const DEFAULT_GRACE: Duration = Duration::from_millis(400);

    /// A machine that opens after `open_delay` and hides after `close_delay` (no warm window).
    pub const fn new(open_delay: Duration, close_delay: Duration) -> Self {
        Self {
            open_delay,
            close_delay,
            grace: Duration::ZERO,
            hovered: false,
            focused: false,
            phase: IntentPhase::Hidden,
            epoch: 0,
        }
    }

    /// Sets the warm window: a surface that opens less than `grace` after another one on this
    /// thread hid opens at once. `Duration::ZERO` disables it.
    pub const fn with_grace(mut self, grace: Duration) -> Self {
        self.grace = grace;
        self
    }

    /// The open delay.
    pub const fn open_delay(&self) -> Duration {
        self.open_delay
    }

    /// The close delay.
    pub const fn close_delay(&self) -> Duration {
        self.close_delay
    }

    /// The warm window.
    pub const fn grace(&self) -> Duration {
        self.grace
    }

    pub fn set_open_delay(&mut self, open_delay: Duration) {
        self.open_delay = open_delay;
    }

    pub fn set_close_delay(&mut self, close_delay: Duration) {
        self.close_delay = close_delay;
    }

    pub fn set_grace(&mut self, grace: Duration) {
        self.grace = grace;
    }

    pub fn is_visible(&self) -> bool {
        matches!(
            self.phase,
            IntentPhase::Shown { .. } | IntentPhase::Hiding { .. }
        )
    }

    pub fn is_active(&self) -> bool {
        self.hovered || self.focused
    }

    pub fn is_hovered(&self) -> bool {
        self.hovered
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }

    /// The token of the current pending step (stale tokens are ignored by [`fire`](Self::fire)).
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// When the surface opened, or `None` while hidden.
    pub fn shown_at(&self) -> Option<Instant> {
        match self.phase {
            IntentPhase::Shown { at, .. } | IntentPhase::Hiding { at, .. } => Some(at),
            _ => None,
        }
    }

    /// Whether the surface opened within the warm window (it skipped the delay).
    pub fn is_warm(&self) -> bool {
        matches!(
            self.phase,
            IntentPhase::Shown { warm: true, .. } | IntentPhase::Hiding { warm: true, .. }
        )
    }

    /// Timestamp when the most recent hover surface closed on this thread.
    pub fn last_hidden_at() -> Option<Instant> {
        LAST_HIDDEN_AT.with(Cell::get)
    }

    /// Clears the thread-local warm timestamp (primarily for deterministic tests).
    pub fn clear_last_hidden() {
        LAST_HIDDEN_AT.with(|c| c.set(None));
    }

    /// Whether `now` falls inside the warm window (`< grace` after the previous surface closed).
    pub fn in_warm_window(&self, now: Instant) -> bool {
        Self::last_hidden_at()
            .and_then(|closed| now.checked_duration_since(closed))
            .is_some_and(|elapsed| elapsed < self.grace)
    }

    /// Delay required to open at `now`: zero with keyboard focus (focus shows at once) or when
    /// another surface closed within `< grace`.
    pub fn effective_delay(&self, now: Instant) -> Duration {
        if self.focused || self.open_delay.is_zero() || self.in_warm_window(now) {
            Duration::ZERO
        } else {
            self.open_delay
        }
    }

    /// Updates pointer hover state. Returns `Some((epoch, wait))` when [`fire`](Self::fire) must
    /// be scheduled (an open delay or a close delay); `None` when nothing is pending.
    pub fn set_hovered(&mut self, hovered: bool, now: Instant) -> Option<(u64, Duration)> {
        if self.hovered == hovered {
            return None;
        }
        let was_active = self.is_active();
        self.hovered = hovered;
        self.sync_active(was_active, now)
    }

    /// Updates keyboard focus state. Same contract as [`set_hovered`](Self::set_hovered); focus
    /// arriving while the open delay runs shows the surface at once.
    pub fn set_focused(&mut self, focused: bool, now: Instant) -> Option<(u64, Duration)> {
        if self.focused == focused {
            return None;
        }
        let was_active = self.is_active();
        self.focused = focused;
        if was_active && focused && self.phase == IntentPhase::Waiting {
            // Focus arriving while the hover delay runs shows it at once.
            self.epoch = self.epoch.wrapping_add(1);
            self.phase = IntentPhase::Shown {
                at: now,
                warm: false,
            };
            return None;
        }
        self.sync_active(was_active, now)
    }

    fn hide_now(&mut self, now: Instant) {
        self.phase = IntentPhase::Hidden;
        LAST_HIDDEN_AT.with(|c| c.set(Some(now)));
    }

    fn sync_active(&mut self, was_active: bool, now: Instant) -> Option<(u64, Duration)> {
        let now_active = self.is_active();
        if !was_active && now_active {
            match self.phase {
                IntentPhase::Hiding { at, warm } => {
                    // Back within the close delay: stays open.
                    self.epoch = self.epoch.wrapping_add(1);
                    self.phase = IntentPhase::Shown { at, warm };
                    None
                }
                IntentPhase::Shown { .. } | IntentPhase::Dismissed | IntentPhase::Waiting => None,
                IntentPhase::Hidden => {
                    let wait = self.effective_delay(now);
                    self.epoch = self.epoch.wrapping_add(1);
                    if wait.is_zero() {
                        self.phase = IntentPhase::Shown {
                            at: now,
                            warm: !self.focused && self.in_warm_window(now),
                        };
                        None
                    } else {
                        self.phase = IntentPhase::Waiting;
                        Some((self.epoch, wait))
                    }
                }
            }
        } else if was_active && !now_active {
            self.epoch = self.epoch.wrapping_add(1);
            match self.phase {
                IntentPhase::Shown { at, warm } if !self.close_delay.is_zero() => {
                    self.phase = IntentPhase::Hiding { at, warm };
                    Some((self.epoch, self.close_delay))
                }
                IntentPhase::Shown { .. } | IntentPhase::Hiding { .. } => {
                    self.hide_now(now);
                    None
                }
                IntentPhase::Waiting | IntentPhase::Dismissed | IntentPhase::Hidden => {
                    self.phase = IntentPhase::Hidden;
                    None
                }
            }
        } else {
            None
        }
    }

    /// Completes a scheduled step if `epoch` is still current: the open delay (shows it while the
    /// trigger is still active) or the close delay (hides it). Returns `true` when visibility
    /// changed.
    pub fn fire(&mut self, epoch: u64, now: Instant) -> bool {
        if epoch != self.epoch {
            return false;
        }
        match self.phase {
            IntentPhase::Waiting if self.is_active() => {
                self.phase = IntentPhase::Shown {
                    at: now,
                    warm: false,
                };
                true
            }
            IntentPhase::Hiding { .. } if !self.is_active() => {
                self.hide_now(now);
                true
            }
            _ => false,
        }
    }

    /// Dismisses an open surface (`Esc`), keeping it hidden until pointer and focus leave.
    /// Returns `true` if a visible surface was hidden.
    pub fn dismiss(&mut self, now: Instant) -> bool {
        self.epoch = self.epoch.wrapping_add(1);
        let was_visible = self.is_visible();
        if was_visible {
            LAST_HIDDEN_AT.with(|c| c.set(Some(now)));
        }
        self.phase = if self.is_active() {
            IntentPhase::Dismissed
        } else {
            IntentPhase::Hidden
        };
        was_visible
    }

    /// Resets state (e.g. when disabled) without updating the global warm timestamp.
    pub fn reset(&mut self) {
        self.hovered = false;
        self.focused = false;
        self.phase = IntentPhase::Hidden;
        self.epoch = self.epoch.wrapping_add(1);
    }
}

impl Default for HoverIntent {
    /// 400 ms to open, 100 ms to close, 400 ms warm window (the tooltip defaults).
    fn default() -> Self {
        Self::new(Self::DEFAULT_OPEN_DELAY, Self::DEFAULT_CLOSE_DELAY)
            .with_grace(Self::DEFAULT_GRACE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn waits_for_the_open_delay_and_fires() {
        HoverIntent::clear_last_hidden();
        let t0 = Instant::now();
        let mut intent = HoverIntent::new(ms(120), ms(140)).with_grace(ms(400));

        let (epoch, wait) = intent.set_hovered(true, t0).expect("open delay");
        assert_eq!(wait, ms(120));
        assert!(!intent.is_visible());

        assert!(intent.fire(epoch, t0 + wait));
        assert!(intent.is_visible());
        assert_eq!(intent.shown_at(), Some(t0 + ms(120)));

        let (close_epoch, close_wait) = intent
            .set_hovered(false, t0 + ms(300))
            .expect("close delay");
        assert_eq!(close_wait, ms(140));
        assert!(intent.is_visible());
        assert!(intent.fire(close_epoch, t0 + ms(440)));
        assert!(!intent.is_visible());
        assert_eq!(HoverIntent::last_hidden_at(), Some(t0 + ms(440)));
    }

    #[test]
    fn stale_epochs_are_ignored() {
        HoverIntent::clear_last_hidden();
        let t0 = Instant::now();
        let mut intent = HoverIntent::new(ms(120), ms(140));
        let (ep1, _) = intent.set_hovered(true, t0).expect("schedule");
        intent.set_hovered(false, t0 + ms(50));
        assert!(!intent.fire(ep1, t0 + ms(120)));
        let (ep2, _) = intent
            .set_hovered(true, t0 + ms(60))
            .expect("schedule again");
        assert_ne!(ep1, ep2);
        assert!(!intent.fire(ep1, t0 + ms(300)));
        assert!(intent.fire(ep2, t0 + ms(300)));
    }

    #[test]
    fn focus_opens_at_once() {
        HoverIntent::clear_last_hidden();
        let t0 = Instant::now();
        let mut intent = HoverIntent::new(ms(120), ms(140));
        assert!(intent.set_focused(true, t0).is_none());
        assert!(intent.is_visible());
        assert_eq!(intent.shown_at(), Some(t0));
    }

    #[test]
    fn a_grace_window_skips_the_delay_per_thread() {
        HoverIntent::clear_last_hidden();
        let t0 = Instant::now();
        let mut a = HoverIntent::new(ms(400), Duration::ZERO).with_grace(ms(400));
        let mut b = HoverIntent::default().with_grace(ms(400));

        let (ep, _) = a.set_hovered(true, t0).expect("delay");
        assert!(a.fire(ep, t0 + ms(400)));
        a.set_hovered(false, t0 + ms(1000));
        assert!(!a.is_visible());

        // 100 ms later: inside the warm window, opens with no pending timer.
        assert!(b.set_hovered(true, t0 + ms(1100)).is_none());
        assert!(b.is_visible());
        assert!(b.is_warm());
    }

    #[test]
    fn zero_close_delay_hides_at_once_and_dismiss_waits_for_leave() {
        HoverIntent::clear_last_hidden();
        let t0 = Instant::now();
        let mut intent = HoverIntent::new(ms(0), ms(0));
        assert!(intent.set_hovered(true, t0).is_none());
        assert!(intent.is_visible());
        assert!(intent.dismiss(t0 + ms(10)));
        assert!(!intent.is_visible());
        // Still hovered: re-entering the trigger does not reopen until it has left.
        assert!(intent.set_hovered(false, t0 + ms(20)).is_none());
        assert!(intent.set_hovered(true, t0 + ms(30)).is_none());
        assert!(intent.is_visible());
    }

    #[test]
    fn reduced_motion_does_not_change_the_timing_machine() {
        // HoverIntent is pure timing; the recipe decides how to show under reduced motion.
        let intent = HoverIntent::new(ms(120), ms(140));
        assert!(!intent.is_visible());
        assert_eq!(intent.effective_delay(Instant::now()), ms(120));
    }
}
