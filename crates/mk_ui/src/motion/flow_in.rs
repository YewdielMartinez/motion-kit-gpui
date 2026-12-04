//! The `flowIn` entrances of the web kit as one reusable staggered primitive: the named presets of
//! `motion/entrances.ts` (`flowInMenu`, `flowInForm`, `flowInPalette`) over `motion/flow.ts`.
//!
//! Each item grows from `start_scale` (and may drop `offset_y` px into place) on the curve, after
//! its stagger turn; the order is first-to-last, or last-to-first with `reverse` (the menu). The
//! web blurs the items in as well; GPUI has no per-element blur, so the opacity follows `e²`
//! instead of `e` (the kit's blur stand-in, as in [`enter_pose`](super::enter_pose)).
//!
//! ```
//! use std::time::Duration;
//! use mk_ui::motion::FlowIn;
//!
//! // Three menu options, 0.3 s in: the last one already runs, the first one has not landed.
//! let menu = FlowIn::menu();
//! let last = menu.pose(2, 3, Duration::from_millis(300));
//! let first = menu.pose(0, 3, Duration::from_millis(300));
//! if !mk_ui::reduced_motion() {
//!     assert!(last.opacity > first.opacity);
//! }
//! ```

use std::time::Duration;

use super::{Ease, Pose, Stagger, ease, reduced_motion};

/// One `flowIn` entrance: the timing, the start scale, the drop and the curve of a set of items.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlowIn {
    /// Per-item duration, gap between items and delay before the first (`TIMING.*`).
    pub stagger: Stagger,
    /// Scale of an item before its turn and at the start of its own run (`startScale`).
    pub start_scale: f32,
    /// Vertical distance in px the item travels down into place (`0` for the pure grow).
    pub offset_y: f32,
    /// Last item first (`reverse: true`).
    pub reverse: bool,
    /// The easing of each item's own run (`EASE.flow`).
    pub curve: Ease,
}

impl FlowIn {
    /// `flowInMenu`: options grow from 90 %, last first, 350 ms each, 40 ms apart, after 100 ms
    /// (`motion/entrances.ts:9-10`, `TIMING.menu`).
    pub const fn menu() -> Self {
        Self {
            stagger: Stagger::MENU,
            start_scale: 0.9,
            offset_y: 0.0,
            reverse: true,
            curve: ease::FLOW,
        }
    }

    /// `flowInForm`: cards grow from 90 %, first first, 350 ms each, 40 ms apart
    /// (`motion/entrances.ts:16-17`, `TIMING.form`).
    pub const fn form() -> Self {
        Self {
            stagger: Stagger::FORM,
            start_scale: 0.9,
            offset_y: 0.0,
            reverse: false,
            curve: ease::FLOW,
        }
    }

    /// `flowInPalette`: swatches pop in from half size, 100 ms each, 10 ms apart, first first
    /// (`motion/entrances.ts:12-13`, `TIMING.palette`).
    pub const fn palette() -> Self {
        Self {
            stagger: Stagger::PALETTE,
            start_scale: 0.5,
            offset_y: 0.0,
            reverse: false,
            curve: ease::FLOW,
        }
    }

    /// Sets the per-item duration, keeping the gap and the delay.
    pub const fn with_duration(mut self, item: Duration) -> Self {
        self.stagger.item = item;
        self
    }

    /// Sets the gap between items and the delay before the first.
    pub const fn with_stagger(mut self, gap: Duration, delay: Duration) -> Self {
        self.stagger.gap = gap;
        self.stagger.delay = delay;
        self
    }

    pub const fn with_start_scale(mut self, start_scale: f32) -> Self {
        self.start_scale = start_scale;
        self
    }

    pub const fn with_offset_y(mut self, offset_y: f32) -> Self {
        self.offset_y = offset_y;
        self
    }

    pub const fn with_curve(mut self, curve: Ease) -> Self {
        self.curve = curve;
        self
    }

    pub const fn reversed(mut self, reverse: bool) -> Self {
        self.reverse = reverse;
        self
    }

    /// Position of item `ix` of `count` in the run order.
    fn order(&self, ix: usize, count: usize) -> usize {
        if self.reverse {
            count.saturating_sub(1).saturating_sub(ix)
        } else {
            ix
        }
    }

    /// The pose of item `ix` of `count`, `elapsed` after the container opened. Before its turn it
    /// is hidden at its start pose; [`Pose::REST`] once it has landed and under reduced motion.
    pub fn pose(&self, ix: usize, count: usize, elapsed: Duration) -> Pose {
        if reduced_motion() {
            return Pose::REST;
        }
        let p = self.stagger.progress(elapsed, self.order(ix, count));
        if p >= 1.0 {
            return Pose::REST;
        }
        let e = self.curve.solve(p).clamp(0.0, 1.0);
        Pose {
            opacity: e * e,
            x: 0.0,
            y: self.offset_y * (1.0 - e),
            scale: self.start_scale + (1.0 - self.start_scale) * e,
        }
    }

    /// Whether any of `count` items is still running `elapsed` after the open (frames needed).
    pub fn running(&self, count: usize, elapsed: Duration) -> bool {
        !self.stagger.is_done(elapsed, count)
    }
}

/// The generic `motion::flow_in` entrance: `FlowIn` presets with the same behaviour
/// ([`FlowIn::pose`] / [`FlowIn::running`]) as a free function.
pub fn flow_in(preset: FlowIn, ix: usize, count: usize, elapsed: Duration) -> Pose {
    preset.pose(ix, count, elapsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::testing::reduced_motion_override;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn menu_runs_last_first_after_the_delay() {
        let _full = reduced_motion_override(false);
        let menu = FlowIn::menu();
        // Before the 100 ms delay every option waits hidden at 90 %.
        let p = menu.pose(0, 3, ms(50));
        assert_eq!(p.opacity, 0.0);
        assert!((p.scale - 0.9).abs() < 1e-6);
        // At 200 ms the last option (order 0) has run 100 ms, the first (order 2) only 20 ms.
        let last = menu.pose(2, 3, ms(200));
        let first = menu.pose(0, 3, ms(200));
        assert!(last.opacity > first.opacity);
        assert!(last.scale > first.scale);
        // All three land at 100 + 2 * 40 + 350 = 530 ms.
        assert!(menu.running(3, ms(529)));
        assert!(!menu.running(3, ms(530)));
        assert_eq!(menu.pose(0, 3, ms(530)), Pose::REST);
    }

    #[test]
    fn form_and_palette_run_first_to_last() {
        let _full = reduced_motion_override(false);
        // Form: item 0 started first, so at 200 ms it is ahead of item 2 (delay 0, gap 40 ms).
        let form = FlowIn::form();
        assert!(form.pose(0, 3, ms(200)).opacity > form.pose(2, 3, ms(200)).opacity);
        // Palette: 100 ms items, 10 ms apart, from half size.
        let palette = FlowIn::palette();
        let first = palette.pose(0, 3, ms(5));
        assert!(first.scale > 0.5 && first.scale < 1.0);
        assert!(
            palette.pose(2, 3, ms(5)).opacity == 0.0,
            "last palette item waits its turn"
        );
        assert_eq!(palette.pose(0, 3, ms(100)), Pose::REST);
    }

    #[test]
    fn offset_drops_into_place() {
        let _full = reduced_motion_override(false);
        let drop = FlowIn::form().with_offset_y(-12.0);
        assert_eq!(drop.pose(0, 1, Duration::ZERO).y, -12.0);
        assert_eq!(drop.pose(0, 1, ms(600)).y, 0.0);
    }

    #[test]
    fn presets_keep_the_web_timings() {
        assert_eq!(FlowIn::menu().stagger, Stagger::MENU);
        assert_eq!(FlowIn::form().stagger, Stagger::FORM);
        assert_eq!(FlowIn::palette().stagger, Stagger::PALETTE);
        assert!(FlowIn::menu().reverse && !FlowIn::form().reverse && !FlowIn::palette().reverse);
    }

    #[test]
    fn builders_change_one_field_each() {
        let custom = FlowIn::menu()
            .with_duration(ms(200))
            .with_stagger(ms(20), ms(0))
            .with_start_scale(0.8)
            .reversed(false);
        assert_eq!(custom.stagger, Stagger::new(ms(200), ms(20), ms(0)));
        assert_eq!(custom.start_scale, 0.8);
        assert!(!custom.reverse);
    }

    #[test]
    fn reduced_motion_is_at_rest_at_once() {
        let _reduced = reduced_motion_override(true);
        assert_eq!(FlowIn::menu().pose(0, 4, Duration::ZERO), Pose::REST);
        assert_eq!(flow_in(FlowIn::palette(), 1, 4, Duration::ZERO), Pose::REST);
        assert!(!FlowIn::menu().running(4, Duration::ZERO));
    }

    #[test]
    fn empty_container_and_single_item_do_not_panic() {
        let _full = reduced_motion_override(false);
        assert!(!FlowIn::menu().running(0, Duration::ZERO));
        assert_eq!(FlowIn::menu().order(0, 0), 0);
    }

    struct FlowList {
        opened_at: Option<std::time::Instant>,
    }

    impl gpui::Render for FlowList {
        fn render(
            &mut self,
            window: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            use gpui::prelude::*;

            let preset = FlowIn::form();
            let elapsed = self
                .opened_at
                .map(|start| super::super::now().saturating_duration_since(start));
            let rows = (0..4).map(|ix| {
                let pose = elapsed.map_or(Pose::REST, |e| preset.pose(ix, 4, e));
                gpui::div()
                    .h(gpui::px(24.))
                    .opacity(pose.opacity)
                    .child(format!("Row {ix}"))
            });
            if elapsed.is_some_and(|e| preset.running(4, e)) {
                super::super::request_frame(window);
            }
            gpui::div().size_full().children(rows)
        }
    }

    #[gpui::test]
    fn a_flow_list_asks_for_frames_only_until_it_lands(cx: &mut gpui::TestAppContext) {
        use crate::motion::testing::{FrameProbe, assert_idle, freeze_clock, render_frame, settle};

        let _full = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| FlowList { opened_at: None });
        assert_idle(vcx);

        view.update(vcx, |v, _| v.opened_at = Some(super::super::now()));
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn a_flow_list_under_reduced_motion_is_idle(cx: &mut gpui::TestAppContext) {
        use crate::motion::testing::assert_idle;

        let _reduced = reduced_motion_override(true);
        let (view, vcx) = crate::testing::open_window(cx, |_, _| FlowList { opened_at: None });
        view.update(vcx, |v, _| v.opened_at = Some(super::super::now()));
        assert_idle(vcx);
    }
}
