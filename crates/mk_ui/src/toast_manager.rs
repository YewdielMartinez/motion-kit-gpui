// Adapted from longbridge/gpui-kit crates/base/src/toast.rs @88530860, Apache-2.0,
// (c) Longbridge. Modified: extracted pure lifecycle state machine (`ToastManager`, `ToastEntry`,
// `ToastPhase`, `ToastConfig`) without `Anchor`/`Role`/rendering dependencies.
// See `docs/referencia-gpui-kit.md` §2.3.

//! `ToastManager`: pure lifecycle state machine for toast notifications.
//!
//! Manages insertion and replacement by id, phase transitions (`Starting -> Present -> Ending`),
//! hover/focus timer pausing while preserving remaining duration, visibility capping that still
//! retains exiting toasts, and deadline queries so the host never polls.

use std::time::{Duration, Instant};

/// Lifecycle phase of a toast entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToastPhase {
    /// Entering the viewport (`ToastConfig::enter_duration`).
    Starting,
    /// Fully visible and counting down `remaining` (unless paused or persistent).
    Present,
    /// Exiting the viewport (`ToastConfig::exit_duration`) before removal.
    Ending,
}

/// Timing and capacity configuration for [`ToastManager`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToastConfig {
    /// Duration of [`ToastPhase::Starting`].
    pub enter_duration: Duration,
    /// Default auto-dismiss duration when [`ToastManager::push`] is given `None`.
    pub default_duration: Duration,
    /// Duration of [`ToastPhase::Ending`] before the entry is removed.
    pub exit_duration: Duration,
    /// Maximum number of active (`Starting` / `Present`) entries returned by [`ToastManager::visible`].
    /// Entries already in [`ToastPhase::Ending`] are also included so exit animations can finish.
    pub max_visible: usize,
}

impl Default for ToastConfig {
    fn default() -> Self {
        Self {
            enter_duration: Duration::from_millis(250),
            default_duration: Duration::from_secs(4),
            exit_duration: Duration::from_millis(250),
            max_visible: 5,
        }
    }
}

/// One notification tracked by [`ToastManager`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastEntry<I, T> {
    pub id: I,
    pub payload: T,
    pub phase: ToastPhase,
    /// Configured auto-dismiss duration (`None` for persistent toasts).
    pub duration: Option<Duration>,
    /// Remaining auto-dismiss time while in [`ToastPhase::Present`].
    pub remaining: Option<Duration>,
    phase_started_at: Instant,
    last_tick_at: Instant,
}

impl<I, T> ToastEntry<I, T> {
    /// Time elapsed in the current [`ToastPhase`] at `now`.
    pub fn phase_elapsed(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.phase_started_at)
    }

    /// Normalized `0.0..=1.0` progress of the current [`ToastPhase`] (`1.0` for `Present` or zero durations).
    pub fn phase_progress(&self, config: &ToastConfig, now: Instant) -> f32 {
        let dur = match self.phase {
            ToastPhase::Starting => config.enter_duration,
            ToastPhase::Present => return 1.0,
            ToastPhase::Ending => config.exit_duration,
        };
        if dur.is_zero() {
            return 1.0;
        }
        let elapsed = self.phase_elapsed(now).as_secs_f32();
        (elapsed / dur.as_secs_f32()).clamp(0.0, 1.0)
    }
}

/// Pure, time-driven toast notification lifecycle manager.
///
/// ```
/// use std::time::{Duration, Instant};
/// use mk_ui::toast_manager::{ToastManager, ToastPhase};
///
/// let mut tm = ToastManager::with_default();
/// let t0 = Instant::now();
/// tm.push("saved", "Saved", None, t0);
/// assert_eq!(tm.visible()[0].phase, ToastPhase::Starting);
///
/// tm.advance(t0 + Duration::from_millis(250), false);
/// assert_eq!(tm.visible()[0].phase, ToastPhase::Present);
/// ```
#[derive(Clone, Debug)]
pub struct ToastManager<I, T> {
    config: ToastConfig,
    entries: Vec<ToastEntry<I, T>>,
}

impl<I, T> Default for ToastManager<I, T>
where
    I: PartialEq,
{
    fn default() -> Self {
        Self::with_default()
    }
}

impl<I, T> ToastManager<I, T>
where
    I: PartialEq,
{
    /// Creates a manager with `config`.
    pub fn new(config: ToastConfig) -> Self {
        Self {
            config,
            entries: Vec::new(),
        }
    }

    /// Creates a manager with [`ToastConfig::default`].
    pub fn with_default() -> Self {
        Self::new(ToastConfig::default())
    }

    /// Returns the active [`ToastConfig`].
    pub fn config(&self) -> &ToastConfig {
        &self.config
    }

    /// Inserts a toast or replaces an existing one with the same `id`.
    ///
    /// When `duration` is `None`, [`ToastConfig::default_duration`] is used (for a non-expiring
    /// toast, use [`ToastManager::push_persistent`]).
    pub fn push(&mut self, id: I, payload: T, duration: Option<Duration>, now: Instant) {
        let effective_duration = Some(duration.unwrap_or(self.config.default_duration));
        self.push_inner(id, payload, effective_duration, now);
    }

    /// Inserts a persistent toast (`duration: None`, `remaining: None`) that stays until dismissed.
    pub fn push_persistent(&mut self, id: I, payload: T, now: Instant) {
        self.push_inner(id, payload, None, now);
    }

    fn push_inner(&mut self, id: I, payload: T, duration: Option<Duration>, now: Instant) {
        self.entries.retain(|e| e.id != id);
        let phase = if self.config.enter_duration.is_zero() {
            ToastPhase::Present
        } else {
            ToastPhase::Starting
        };
        self.entries.push(ToastEntry {
            id,
            payload,
            phase,
            duration,
            remaining: duration,
            phase_started_at: now,
            last_tick_at: now,
        });
    }

    /// Starts dismissing the toast with `id`, returning `true` if an active toast was found.
    ///
    /// If `exit_duration` is zero, the toast is removed immediately.
    pub fn dismiss(&mut self, id: &I, now: Instant) -> bool {
        let Some(ix) = self.entries.iter().position(|e| &e.id == id) else {
            return false;
        };
        if self.entries[ix].phase == ToastPhase::Ending {
            return false;
        }
        if self.config.exit_duration.is_zero() {
            self.entries.remove(ix);
        } else {
            let entry = &mut self.entries[ix];
            entry.phase = ToastPhase::Ending;
            entry.phase_started_at = now;
            entry.last_tick_at = now;
            entry.remaining = None;
        }
        true
    }

    /// Dismisses every active toast (removing immediately if `exit_duration` is zero).
    pub fn dismiss_all(&mut self, now: Instant) {
        if self.config.exit_duration.is_zero() {
            self.entries.clear();
            return;
        }
        for entry in &mut self.entries {
            if entry.phase != ToastPhase::Ending {
                entry.phase = ToastPhase::Ending;
                entry.phase_started_at = now;
                entry.last_tick_at = now;
                entry.remaining = None;
            }
        }
    }

    /// Advances all toast timers and phase transitions to `now`.
    ///
    /// When `paused` is `true`, [`ToastPhase::Present`] countdowns are suspended (preserving
    /// `remaining`), while `Starting` and `Ending` transitions still complete. Returns `true` if
    /// any entry changed phase or was removed.
    pub fn advance(&mut self, now: Instant, paused: bool) -> bool {
        let mut changed = false;
        let enter_dur = self.config.enter_duration;
        let exit_dur = self.config.exit_duration;

        let mut i = 0;
        while i < self.entries.len() {
            let mut remove = false;
            {
                let entry = &mut self.entries[i];

                if entry.phase == ToastPhase::Starting {
                    let elapsed = now.saturating_duration_since(entry.phase_started_at);
                    if elapsed >= enter_dur {
                        let t_present = entry.phase_started_at + enter_dur;
                        entry.phase = ToastPhase::Present;
                        entry.phase_started_at = t_present;
                        entry.last_tick_at = t_present;
                        changed = true;
                    }
                }

                if entry.phase == ToastPhase::Present {
                    if !paused && let Some(rem) = entry.remaining {
                        let dt = now.saturating_duration_since(entry.last_tick_at);
                        if dt >= rem {
                            let t_end = entry.last_tick_at + rem;
                            entry.remaining = None;
                            if exit_dur.is_zero() {
                                remove = true;
                            } else {
                                entry.phase = ToastPhase::Ending;
                                entry.phase_started_at = t_end;
                                entry.last_tick_at = t_end;
                            }
                            changed = true;
                        } else {
                            entry.remaining = Some(rem - dt);
                        }
                    }
                    if !remove && entry.phase == ToastPhase::Present {
                        entry.last_tick_at = entry.last_tick_at.max(now);
                    }
                }

                if !remove && entry.phase == ToastPhase::Ending {
                    let elapsed = now.saturating_duration_since(entry.phase_started_at);
                    if elapsed >= exit_dur {
                        remove = true;
                        changed = true;
                    } else {
                        entry.last_tick_at = entry.last_tick_at.max(now);
                    }
                }
            }

            if remove {
                self.entries.remove(i);
            } else {
                i += 1;
            }
        }

        changed
    }

    /// Returns the earliest future (or due) [`Instant`] at which [`ToastManager::advance`] will
    /// trigger a phase transition or removal, or `None` if everything is idle/paused.
    pub fn next_deadline(&self, _now: Instant, paused: bool) -> Option<Instant> {
        self.entries
            .iter()
            .filter_map(|entry| match entry.phase {
                ToastPhase::Starting => entry
                    .phase_started_at
                    .checked_add(self.config.enter_duration),
                ToastPhase::Present => {
                    if paused {
                        None
                    } else {
                        entry
                            .remaining
                            .and_then(|rem| entry.last_tick_at.checked_add(rem))
                    }
                }
                ToastPhase::Ending => entry
                    .phase_started_at
                    .checked_add(self.config.exit_duration),
            })
            .min()
    }

    /// Returns the visible entries: up to `max_visible` of the newest active (`Starting`/`Present`)
    /// entries, plus any entries currently in [`ToastPhase::Ending`] so exit animations can finish.
    pub fn visible(&self) -> Vec<&ToastEntry<I, T>> {
        let active_count = self
            .entries
            .iter()
            .filter(|e| e.phase != ToastPhase::Ending)
            .count();
        let skip_active = active_count.saturating_sub(self.config.max_visible);
        let mut active_seen = 0usize;
        let mut out = Vec::with_capacity(self.entries.len().min(self.config.max_visible + 4));

        for entry in &self.entries {
            if entry.phase == ToastPhase::Ending {
                out.push(entry);
            } else {
                if active_seen >= skip_active {
                    out.push(entry);
                }
                active_seen += 1;
            }
        }
        out
    }

    /// Returns `true` while any entry is in [`ToastPhase::Starting`] or [`ToastPhase::Ending`]
    /// and its phase duration has not elapsed at `now`.
    pub fn is_animating(&self, now: Instant) -> bool {
        self.entries.iter().any(|entry| match entry.phase {
            ToastPhase::Starting => entry.phase_elapsed(now) < self.config.enter_duration,
            ToastPhase::Present => false,
            ToastPhase::Ending => entry.phase_elapsed(now) < self.config.exit_duration,
        })
    }

    /// Total number of tracked entries (including queued or exiting entries).
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when there are no tracked entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Removes all entries immediately.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Looks up an entry by `id`.
    pub fn get(&self, id: &I) -> Option<&ToastEntry<I, T>> {
        self.entries.iter().find(|e| &e.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn push_replaces_existing_by_id() {
        let mut tm = ToastManager::with_default();
        let t0 = Instant::now();
        tm.push("save", "Saving...", None, t0);
        tm.advance(t0 + ms(300), false);
        assert_eq!(tm.visible()[0].phase, ToastPhase::Present);

        tm.push("save", "Saved!", Some(ms(2000)), t0 + ms(500));
        assert_eq!(tm.len(), 1);
        let e = tm.visible()[0];
        assert_eq!(e.payload, "Saved!");
        assert_eq!(e.phase, ToastPhase::Starting);
        assert_eq!(e.remaining, Some(ms(2000)));
    }

    #[test]
    fn full_lifecycle_starting_present_ending_removed() {
        let mut tm = ToastManager::new(ToastConfig {
            enter_duration: ms(200),
            default_duration: ms(1000),
            exit_duration: ms(300),
            max_visible: 5,
        });
        let t0 = Instant::now();
        tm.push(1, "one", None, t0);

        assert!(tm.is_animating(t0));
        assert!(!tm.advance(t0 + ms(100), false));
        assert_eq!(tm.visible()[0].phase, ToastPhase::Starting);

        // Transition Starting -> Present at +200ms
        assert!(tm.advance(t0 + ms(200), false));
        assert_eq!(tm.visible()[0].phase, ToastPhase::Present);
        assert!(!tm.is_animating(t0 + ms(200)));

        // Mid-Present
        assert!(!tm.advance(t0 + ms(700), false));
        assert_eq!(tm.visible()[0].remaining, Some(ms(500)));

        // Present expires at +1200ms -> Ending
        assert!(tm.advance(t0 + ms(1200), false));
        assert_eq!(tm.visible()[0].phase, ToastPhase::Ending);
        assert_eq!(tm.visible()[0].remaining, None);
        assert!(tm.is_animating(t0 + ms(1200)));

        // Mid-Ending
        assert!(!tm.advance(t0 + ms(1400), false));
        assert_eq!(tm.len(), 1);

        // Ending completes at +1500ms -> removed
        assert!(tm.advance(t0 + ms(1500), false));
        assert!(tm.is_empty());
        assert!(!tm.is_animating(t0 + ms(1500)));
    }

    #[test]
    fn pause_preserves_remaining_while_enter_and_exit_still_finish() {
        let mut tm = ToastManager::new(ToastConfig {
            enter_duration: ms(250),
            default_duration: ms(1000),
            exit_duration: ms(250),
            max_visible: 5,
        });
        let t0 = Instant::now();
        tm.push("a", "hi", None, t0);

        // Even when paused, Starting transitions to Present at +250ms, and remaining stays 1000ms.
        assert!(tm.advance(t0 + ms(500), true));
        let e = tm.visible()[0];
        assert_eq!(e.phase, ToastPhase::Present);
        assert_eq!(e.remaining, Some(ms(1000)));
        assert_eq!(tm.next_deadline(t0 + ms(500), true), None);

        // Stay paused for another 5s: remaining is still 1000ms.
        assert!(!tm.advance(t0 + ms(5500), true));
        assert_eq!(tm.visible()[0].remaining, Some(ms(1000)));

        // Unpause at +5500ms, then advance 400ms -> 600ms remaining.
        assert!(!tm.advance(t0 + ms(5500), false));
        assert!(!tm.advance(t0 + ms(5900), false));
        assert_eq!(tm.visible()[0].remaining, Some(ms(600)));

        // Dismiss while paused -> Ending still completes!
        assert!(tm.dismiss(&"a", t0 + ms(5900)));
        assert_eq!(tm.visible()[0].phase, ToastPhase::Ending);
        assert!(tm.advance(t0 + ms(6150), true));
        assert!(tm.is_empty());
    }

    #[test]
    fn single_large_advance_completes_entire_lifecycle() {
        let mut tm = ToastManager::with_default();
        let t0 = Instant::now();
        tm.push("a", "msg", Some(ms(500)), t0);
        // 250ms enter + 500ms present + 250ms exit = 1000ms
        assert!(tm.advance(t0 + ms(1000), false));
        assert!(tm.is_empty());
    }

    #[test]
    fn dismiss_and_dismiss_all_behavior() {
        let mut tm = ToastManager::with_default();
        let t0 = Instant::now();
        tm.push(1, "one", None, t0);
        tm.push(2, "two", None, t0);

        assert!(!tm.dismiss(&999, t0));
        assert!(tm.dismiss(&1, t0 + ms(10)));
        // Dismissing an already-Ending toast returns false.
        assert!(!tm.dismiss(&1, t0 + ms(20)));
        assert_eq!(tm.get(&1).map(|e| e.phase), Some(ToastPhase::Ending));
        assert_eq!(tm.get(&2).map(|e| e.phase), Some(ToastPhase::Starting));

        tm.dismiss_all(t0 + ms(30));
        assert_eq!(tm.get(&2).map(|e| e.phase), Some(ToastPhase::Ending));
        assert!(tm.advance(t0 + ms(300), false));
        assert!(tm.is_empty());
    }

    #[test]
    fn zero_exit_duration_removes_immediately() {
        let mut tm = ToastManager::new(ToastConfig {
            enter_duration: ms(0),
            default_duration: ms(500),
            exit_duration: ms(0),
            max_visible: 5,
        });
        let t0 = Instant::now();
        tm.push(1, "one", None, t0);
        assert_eq!(tm.visible()[0].phase, ToastPhase::Present);
        assert!(tm.dismiss(&1, t0));
        assert!(tm.is_empty());

        tm.push(2, "two", Some(ms(100)), t0);
        assert!(tm.advance(t0 + ms(100), false));
        assert!(tm.is_empty());

        tm.push(3, "three", None, t0);
        tm.push(4, "four", None, t0);
        tm.dismiss_all(t0);
        assert!(tm.is_empty());
    }

    #[test]
    fn visible_caps_active_toasts_while_retaining_ending_toasts() {
        let mut tm = ToastManager::new(ToastConfig {
            enter_duration: ms(100),
            default_duration: ms(5000),
            exit_duration: ms(200),
            max_visible: 2,
        });
        let t0 = Instant::now();
        tm.push(1, "one", None, t0);
        tm.push(2, "two", None, t0);
        tm.push(3, "three", None, t0);
        tm.push(4, "four", None, t0);

        // Dismiss #1 so it is Ending while 2, 3, 4 are Starting.
        assert!(tm.dismiss(&1, t0 + ms(10)));

        let vis: Vec<i32> = tm.visible().iter().map(|e| e.id).collect();
        // Ending (#1) + newest 2 active (#3, #4)
        assert_eq!(vis, vec![1, 3, 4]);
    }

    #[test]
    fn next_deadline_tracks_earliest_transition() {
        let mut tm = ToastManager::new(ToastConfig {
            enter_duration: ms(250),
            default_duration: ms(4000),
            exit_duration: ms(250),
            max_visible: 5,
        });
        let t0 = Instant::now();
        assert_eq!(tm.next_deadline(t0, false), None);

        tm.push_persistent("persist", "stay", t0);
        assert_eq!(tm.next_deadline(t0, false), Some(t0 + ms(250)));

        tm.advance(t0 + ms(250), false);
        assert_eq!(tm.next_deadline(t0 + ms(250), false), None);

        tm.push("temp", "bye", Some(ms(1000)), t0 + ms(300));
        assert_eq!(tm.next_deadline(t0 + ms(300), false), Some(t0 + ms(550)));

        tm.advance(t0 + ms(550), false);
        assert_eq!(tm.next_deadline(t0 + ms(550), false), Some(t0 + ms(1550)));
        assert_eq!(tm.next_deadline(t0 + ms(550), true), None);
    }

    #[test]
    fn clear_empties_manager() {
        let mut tm = ToastManager::with_default();
        let t0 = Instant::now();
        tm.push(1, "a", None, t0);
        tm.push(2, "b", None, t0);
        assert_eq!(tm.len(), 2);
        tm.clear();
        assert!(tm.is_empty());
        assert_eq!(tm.len(), 0);
    }
}
