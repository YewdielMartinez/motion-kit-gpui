//! Motion shared by input chips, multi-select chips and tag-input chips.
//!
//! The timings mirror `core/chips.ts`: arrivals pop in, surviving items reflow with FLIP and
//! departures fold down to 80% before their owner removes them. GPUI cannot blur a child, so the
//! opacity and scale carry the same visual weight without inventing a different curve.
//!
//! The owner still owns the list. A departure is a two-step handshake:
//!
//! 1. [`ChipMotion::begin_leave`] marks the key as leaving.
//! 2. [`ChipMotion::item`] keeps the chip in place, fades it with the web pose and drives frames;
//!    the owner passes [`ChipMotion::exit_scale`] to its component (for example
//!    [`Chip::scale`](crate::Chip::scale)) to shrink it.
//! 3. When [`ChipMotion::leave_done`] is true, the owner removes the item from the list and calls
//!    [`ChipMotion::clear_leave`]. The remaining chips reflow with the FLIP configured here.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{AnyElement, IntoElement, ParentElement, SharedString, Styled, div};
use mk_theme::motion::gsap;

use super::internal::drive_frames;
use super::{
    REFLOW_DURATION, REFLOW_EASE, ReflowContainer, ReflowEnter, ReflowState, now, progress,
    reduced_motion,
};

/// Web `core/chips.ts` arrival duration (`0.3s`).
pub const CHIP_ENTER_DURATION: Duration = Duration::from_millis(300);
/// Web chip arrival scale (`0.6 -> 1`).
pub const CHIP_ENTER_SCALE: f32 = 0.6;
/// Web chip arrival stagger (`0.04s`).
pub const CHIP_STAGGER: Duration = Duration::from_millis(40);
/// Web chip departure duration (`0.22s`).
pub const CHIP_EXIT_DURATION: Duration = Duration::from_millis(220);
/// Web chip departure scale (`0.8`).
pub const CHIP_EXIT_SCALE: f32 = 0.8;

/// The visual state of a chip that is leaving the list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChipExitPose {
    pub opacity: f32,
    pub scale: f32,
}

/// Computes the web chip departure state at `at` (`power2.in`, `core/chips.ts:105-108`).
///
/// The chip folds to `scale 0.8` and `opacity 0`; reduced motion returns the end state at once.
pub fn chip_exit_pose_at(started: Instant, at: Instant) -> ChipExitPose {
    let t = progress(started, CHIP_EXIT_DURATION, at);
    let eased = gsap::POWER2_IN.solve(t).clamp(0.0, 1.0);
    ChipExitPose {
        opacity: 1.0 - eased,
        scale: 1.0 - (1.0 - CHIP_EXIT_SCALE) * eased,
    }
}

/// Shared FLIP configuration and departure state for a list of chips.
///
/// Call [`ChipMotion::begin_frame`] from the owner render, wrap the row in
/// [`ChipMotion::container`] and every chip in [`ChipMotion::item`]. New chips pop in (300 ms,
/// `0.6 -> 1`, 40 ms stagger, `POP`); a moved chip glides with FLIP (620 ms, `springPath(0.52)`).
#[derive(Clone, Debug)]
pub struct ChipMotion {
    state: Rc<RefCell<ReflowState>>,
    leaving: Rc<RefCell<HashMap<SharedString, Instant>>>,
}

impl Default for ChipMotion {
    fn default() -> Self {
        Self::new()
    }
}

impl ChipMotion {
    pub fn new() -> Self {
        let mut state = ReflowState::new();
        state.set_travel(REFLOW_DURATION, REFLOW_EASE);
        state.set_scale_size(true);
        state.set_enter(ReflowEnter::Pop {
            scale: CHIP_ENTER_SCALE,
            duration: CHIP_ENTER_DURATION,
            delay: Duration::ZERO,
            stagger: CHIP_STAGGER,
            ease: mk_theme::tokens::ease::POP,
        });
        Self {
            state: Rc::new(RefCell::new(state)),
            leaving: Rc::new(RefCell::new(HashMap::new())),
        }
    }

    pub fn begin_frame(&self) {
        self.state.borrow_mut().begin_frame(now());
    }

    pub fn container(&self, child: impl IntoElement) -> ReflowContainer {
        super::reflow_container(self.state.clone(), child)
    }

    /// Wraps one chip. A chip marked as leaving keeps its slot (so the others reflow around the
    /// exit), fades with [`chip_exit_pose_at`] and asks for frames only while it is folding.
    pub fn item(
        &self,
        key: impl Into<SharedString>,
        rank: usize,
        child: impl IntoElement,
    ) -> AnyElement {
        let key: SharedString = key.into();
        let at = now();
        let leaving = self.leaving.borrow().get(&key).copied();
        if let Some(started) = leaving {
            let pose = chip_exit_pose_at(started, at);
            let running =
                !reduced_motion() && at.saturating_duration_since(started) < CHIP_EXIT_DURATION;
            return div()
                .relative()
                .flex_none()
                .opacity(pose.opacity)
                .children(drive_frames(running))
                .child(child.into_any_element())
                .into_any_element();
        }
        super::reflow_item(&self.state, key, rank, child)
            .flex_none()
            .into_any_element()
    }

    /// Marks `key` as leaving (idempotent: the first instant wins).
    pub fn begin_leave(&self, key: impl Into<SharedString>) {
        let at = now();
        self.leaving.borrow_mut().entry(key.into()).or_insert(at);
    }

    /// Forgets the departure of `key`; call it after removing the item from the list.
    pub fn clear_leave(&self, key: &str) {
        self.leaving.borrow_mut().remove(key);
    }

    /// The instant at which `key` started leaving, if it is leaving.
    pub fn leave_started(&self, key: &str) -> Option<Instant> {
        self.leaving.borrow().get(key).copied()
    }

    /// The current departure pose of `key` (the component shrinks with [`ChipExitPose::scale`]).
    pub fn exit_pose(&self, key: &str) -> Option<ChipExitPose> {
        self.leave_started(key)
            .map(|started| chip_exit_pose_at(started, now()))
    }

    /// [`ChipExitPose::scale`] of `key`, ready for [`Chip::scale`](crate::Chip::scale).
    pub fn exit_scale(&self, key: &str) -> Option<f32> {
        self.exit_pose(key).map(|pose| pose.scale)
    }

    /// Whether the departure of `key` has finished (`false` when it is not leaving). Under reduced
    /// motion it is true immediately.
    pub fn leave_done(&self, key: &str) -> bool {
        self.leave_started(key).is_some_and(|started| {
            reduced_motion() || progress(started, CHIP_EXIT_DURATION, now()) >= 1.0
        })
    }

    pub fn state(&self) -> Rc<RefCell<ReflowState>> {
        self.state.clone()
    }

    pub fn is_animating(&self) -> bool {
        let leaving = self
            .leaving
            .borrow()
            .values()
            .any(|&started| progress(started, CHIP_EXIT_DURATION, now()) < 1.0);
        (self.state.borrow().is_animating() || leaving) && !reduced_motion()
    }
}

#[cfg(test)]
mod tests {
    use gpui::{
        Context, InteractiveElement, Render, SharedString, TestAppContext, Window, div, px,
    };
    use mk_theme::Theme;

    use super::*;
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{bounds_of, open_window};

    struct ChipHost {
        items: Vec<&'static str>,
        motion: ChipMotion,
    }

    impl Render for ChipHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.motion.begin_frame();
            let chips = self.items.iter().enumerate().map(|(ix, &tag)| {
                let sel = format!("cm-{tag}");
                let chip = div()
                    .id(SharedString::from(sel.clone()))
                    .debug_selector(move || sel)
                    .w(px(64.0))
                    .h(px(28.0))
                    .child(tag);
                self.motion.item(tag, ix, chip)
            });
            let row = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .children(chips);
            div()
                .size_full()
                .p(px(12.0))
                .child(self.motion.container(row))
        }
    }

    fn open_host(
        cx: &mut TestAppContext,
    ) -> (gpui::Entity<ChipHost>, &mut gpui::VisualTestContext) {
        open_window(cx, |_, _| ChipHost {
            items: vec!["alpha", "beta"],
            motion: ChipMotion::new(),
        })
    }

    #[test]
    fn chip_exit_uses_power2_in() {
        let start = Instant::now();
        let mid = chip_exit_pose_at(start, start + CHIP_EXIT_DURATION / 2);
        // power2.in(0.5) = 0.125: the fold is slow at first, then rushes out.
        assert!((mid.scale - 0.975).abs() < 1e-4, "{mid:?}");
        assert!((mid.opacity - 0.875).abs() < 1e-4, "{mid:?}");
        assert_eq!(
            chip_exit_pose_at(start, start + CHIP_EXIT_DURATION),
            ChipExitPose {
                opacity: 0.0,
                scale: CHIP_EXIT_SCALE
            }
        );
    }

    #[test]
    fn reduced_motion_finishes_chip_exit_without_a_flight() {
        let _reduced = reduced_motion_override(true);
        let start = Instant::now();
        assert_eq!(
            chip_exit_pose_at(start, start),
            ChipExitPose {
                opacity: 0.0,
                scale: CHIP_EXIT_SCALE
            }
        );
    }

    #[gpui::test]
    fn arrival_pops_and_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_host(cx);
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.items.push("gamma");
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "a new chip pops in");
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reorder_glides_then_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_host(cx);
        assert_idle(vcx);
        let before = bounds_of(vcx, "cm-alpha").expect("alpha bounds");

        view.update(vcx, |h, cx| {
            h.items = vec!["beta", "alpha"];
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "a reorder starts FLIP travel");
        let at_start = bounds_of(vcx, "cm-alpha").expect("alpha bounds");
        assert!(
            (f32::from(at_start.origin.x) - f32::from(before.origin.x)).abs() <= 1.0,
            "the chip is still at its old slot when the flight starts"
        );

        advance(REFLOW_DURATION / 2);
        render_frame(vcx);
        let mid = bounds_of(vcx, "cm-alpha").expect("alpha bounds");
        assert!(f32::from(mid.origin.x) > f32::from(before.origin.x));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn departure_fades_drives_frames_and_goes_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_host(cx);
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.motion.begin_leave("alpha");
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "a departure asks for frames");
        let start_pose = vcx
            .read(|cx| view.read(cx).motion.exit_pose("alpha"))
            .expect("leaving");
        assert!((start_pose.scale - 1.0).abs() < 1e-4);

        advance(CHIP_EXIT_DURATION / 2);
        render_frame(vcx);
        let mid = vcx
            .read(|cx| view.read(cx).motion.exit_pose("alpha"))
            .expect("leaving");
        assert!((mid.scale - 0.975).abs() < 1e-4, "{mid:?}");
        assert!(!vcx.read(|cx| view.read(cx).motion.leave_done("alpha")));

        advance(CHIP_EXIT_DURATION);
        render_frame(vcx);
        assert!(vcx.read(|cx| view.read(cx).motion.leave_done("alpha")));
        view.update(vcx, |h, cx| {
            h.items.retain(|&tag| tag != "alpha");
            h.motion.clear_leave("alpha");
            cx.notify();
        });
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_skips_entrance_and_exit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (view, vcx) = open_host(cx);
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.items.push("gamma");
            h.motion.begin_leave("alpha");
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert_eq!(probe.requested(), 0, "reduced motion asks for no frames");
        assert!(vcx.read(|cx| view.read(cx).motion.leave_done("alpha")));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn theme_is_available_for_scale_handoffs(cx: &mut TestAppContext) {
        // Keeps the public handoff (`Chip::scale`) wired to a real theme in the module tests.
        let t = Theme::dark();
        let _ = crate::Chip::input("cm-chip", &t, "alpha").scale(0.8);
        let _ = cx;
    }
}
