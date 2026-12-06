//! Lote 1 / Paridad web: FLIP layout reflow (`src/motion/layout.ts`, `recipes/reflow`):
//! [`ReflowState`], [`reflow_container`], and [`reflow_item`].
//!
//! Items keep their normal flex/grid flow layout (never `position: absolute`). Each frame records
//! each keyed child's resting bounds **relative to the container origin** (so scrolling the window
//! or a parent scroll view never triggers spurious moves). When a persistent key changes position
//! (or size when [`ReflowState::set_scale_size`] is enabled), [`ReflowItem`] smoothly flies it from
//! its previous visual bounds to its new layout bounds using `offset` in prepaint (interruptible
//! mid-flight with zero jump). Newly appearing keys enter with the configured [`ReflowEnter`]
//! preset (`Grow` by default: `0.94 -> 1.0`, `opacity 0 -> 1`, 60 % of `REFLOW_DURATION`).
//!
//! At rest (`0` active flights / entrances) and under [`reduced_motion`](super::reduced_motion),
//! zero animation frames are requested (`motion::testing::assert_idle`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Length, Pixels, Point, SharedString, Size, Style, Window, div, point, prelude::*, px,
};
use mk_theme::motion::Ease;

use super::internal::{power2_out, scaled_box};
use super::{Lerp, now, progress, reduced_motion, request_frame};

/// Default FLIP travel duration (`620 ms`, web `TIMING.layoutTravel`).
pub const REFLOW_DURATION: Duration = Duration::from_millis(620);

/// Default FLIP travel curve (`springPath(0.52)`, web `EASE.layoutReflow`).
pub const REFLOW_EASE: Ease = Ease::Ratio(0.52);

/// Share of [`REFLOW_DURATION`] used for new items entering a reflow (`0.6`, `372 ms`).
pub const REFLOW_ENTER_FACTOR: f32 = 0.6;

/// Default initial scale for newly entering items (`0.94`, web `layout.ts`).
pub const REFLOW_ENTER_SCALE: f32 = 0.94;

/// How newly arriving keys enter inside a [`ReflowContainer`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ReflowEnter {
    /// Appear immediately with no entrance effect.
    None,
    /// Grow in from `scale -> 1` and `opacity 0 -> 1` (web `layout.ts` default).
    Grow {
        scale: f32,
        duration: Duration,
        delay: Duration,
        ease: Ease,
    },
    /// Slide horizontally/vertically with opacity fade and optional rank stagger (`Breadcrumb`).
    Slide {
        offset_x: f32,
        offset_y: f32,
        duration: Duration,
        stagger: Duration,
        ease: Ease,
    },
    /// Pop in with delayed stagger (`FileExplorer` newly created/moved items).
    Pop {
        scale: f32,
        duration: Duration,
        delay: Duration,
        stagger: Duration,
        ease: Ease,
    },
}

impl Default for ReflowEnter {
    fn default() -> Self {
        Self::Grow {
            scale: REFLOW_ENTER_SCALE,
            duration: REFLOW_DURATION.mul_f32(REFLOW_ENTER_FACTOR),
            delay: Duration::ZERO,
            ease: REFLOW_EASE,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct MoveFlight {
    from: Bounds<Pixels>,
    to: Bounds<Pixels>,
    started_at: Instant,
    duration: Duration,
    ease: Ease,
}

#[derive(Clone, Copy, Debug)]
struct EnterFlight {
    spec: ReflowEnter,
    rank: usize,
    started_at: Instant,
}

#[derive(Clone, Debug, Default)]
struct ReflowEntry {
    last_gen: u64,
    last_layout: Option<Bounds<Pixels>>,
    last_visual: Option<Bounds<Pixels>>,
    move_flight: Option<MoveFlight>,
    enter_flight: Option<EnterFlight>,
}

/// Shared state tracking item bounds across renders for FLIP [`reflow_container`] / [`reflow_item`].
#[derive(Debug)]
pub struct ReflowState {
    generation: u64,
    mounted: bool,
    frame_at: Instant,
    container_origin: Option<Point<Pixels>>,
    travel_duration: Duration,
    travel_ease: Ease,
    enter: ReflowEnter,
    scale_size: bool,
    entries: HashMap<SharedString, ReflowEntry>,
}

impl Default for ReflowState {
    fn default() -> Self {
        Self::new()
    }
}

impl ReflowState {
    /// Creates an unmounted reflow tracker with web defaults (`620 ms`, `Ease::Ratio(0.52)`).
    pub fn new() -> Self {
        Self {
            generation: 0,
            mounted: false,
            frame_at: now(),
            container_origin: None,
            travel_duration: REFLOW_DURATION,
            travel_ease: REFLOW_EASE,
            enter: ReflowEnter::default(),
            scale_size: false,
            entries: HashMap::new(),
        }
    }

    /// Sets the travel duration and easing curve used for moved items.
    pub fn set_travel(&mut self, duration: Duration, curve: Ease) {
        self.travel_duration = duration;
        self.travel_ease = curve;
    }

    /// Configures how newly added items enter after the container has mounted.
    pub fn set_enter(&mut self, enter: ReflowEnter) {
        self.enter = enter;
    }

    /// Controls whether size changes (not just position) also trigger/interpolate FLIP visual scaling.
    pub fn set_scale_size(&mut self, scale_size: bool) {
        self.scale_size = scale_size;
    }

    /// Marks the start of a render pass at `at`. Removes keys that were absent in the previous pass.
    pub fn begin_frame(&mut self, at: Instant) {
        self.frame_at = at;
        if self.generation > 0 {
            let prev_gen = self.generation;
            self.entries.retain(|_, entry| entry.last_gen >= prev_gen);
        }
        self.generation += 1;

        if reduced_motion() {
            for entry in self.entries.values_mut() {
                entry.move_flight = None;
                entry.enter_flight = None;
            }
        } else {
            for entry in self.entries.values_mut() {
                if let Some(m) = entry.move_flight
                    && progress(m.started_at, m.duration, at) >= 1.0
                {
                    entry.move_flight = None;
                }
                if let Some(e) = entry.enter_flight
                    && enter_done(e, at)
                {
                    entry.enter_flight = None;
                }
            }
        }
    }

    /// Drops all remembered layout history and active flights (next render mounts cleanly at rest).
    pub fn reset(&mut self) {
        self.entries.clear();
        self.mounted = false;
        self.generation = 0;
    }

    /// The last known layout bounds of `key`, relative to the container origin.
    pub(super) fn last_bounds(&self, key: &SharedString) -> Option<Bounds<Pixels>> {
        self.entries.get(key).and_then(|e| e.last_layout)
    }

    /// Returns `true` when any item currently has an active move or enter flight.
    pub fn is_animating(&self) -> bool {
        !reduced_motion()
            && self
                .entries
                .values()
                .any(|e| e.move_flight.is_some() || e.enter_flight.is_some())
    }
}

fn enter_total_duration(spec: ReflowEnter, rank: usize) -> Duration {
    match spec {
        ReflowEnter::None => Duration::ZERO,
        ReflowEnter::Grow {
            duration, delay, ..
        } => delay + duration,
        ReflowEnter::Slide {
            duration, stagger, ..
        } => stagger.saturating_mul(rank as u32) + duration,
        ReflowEnter::Pop {
            duration,
            delay,
            stagger,
            ..
        } => delay + stagger.saturating_mul(rank as u32) + duration,
    }
}

fn enter_delay(spec: ReflowEnter, rank: usize) -> Duration {
    match spec {
        ReflowEnter::None => Duration::ZERO,
        ReflowEnter::Grow { delay, .. } => delay,
        ReflowEnter::Slide { stagger, .. } => stagger.saturating_mul(rank as u32),
        ReflowEnter::Pop { delay, stagger, .. } => delay + stagger.saturating_mul(rank as u32),
    }
}

fn enter_done(flight: EnterFlight, at: Instant) -> bool {
    if reduced_motion() {
        return true;
    }
    let total = enter_total_duration(flight.spec, flight.rank);
    total.is_zero() || at.saturating_duration_since(flight.started_at) >= total
}

#[derive(Clone, Copy, Debug)]
struct EnterPose {
    opacity: f32,
    offset_x: f32,
    offset_y: f32,
    scale: f32,
    running: bool,
}

impl Default for EnterPose {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            scale: 1.0,
            running: false,
        }
    }
}

fn eval_enter(flight: EnterFlight, at: Instant) -> EnterPose {
    if reduced_motion() {
        return EnterPose::default();
    }
    let elapsed = at.saturating_duration_since(flight.started_at);
    let delay = enter_delay(flight.spec, flight.rank);
    let wait = elapsed < delay;
    let active_elapsed = elapsed.saturating_sub(delay);

    match flight.spec {
        ReflowEnter::None => EnterPose::default(),
        ReflowEnter::Grow {
            scale,
            duration,
            ease,
            ..
        } => {
            if duration.is_zero() || active_elapsed >= duration && !wait {
                return EnterPose::default();
            }
            if wait {
                return EnterPose {
                    opacity: 0.0,
                    offset_x: 0.0,
                    offset_y: 0.0,
                    scale,
                    running: true,
                };
            }
            let p = (active_elapsed.as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0);
            let e = ease.solve(p);
            EnterPose {
                opacity: e.clamp(0.0, 1.0),
                offset_x: 0.0,
                offset_y: 0.0,
                scale: scale + (1.0 - scale) * e,
                running: true,
            }
        }
        ReflowEnter::Slide {
            offset_x,
            offset_y,
            duration,
            ease,
            ..
        } => {
            if duration.is_zero() || (!wait && active_elapsed >= duration) {
                return EnterPose::default();
            }
            if wait {
                return EnterPose {
                    opacity: 0.0,
                    offset_x,
                    offset_y,
                    scale: 1.0,
                    running: true,
                };
            }
            let p = (active_elapsed.as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0);
            let e = ease.solve(p);
            let op = power2_out(p).clamp(0.0, 1.0);
            EnterPose {
                opacity: op,
                offset_x: offset_x * (1.0 - e),
                offset_y: offset_y * (1.0 - e),
                scale: 1.0,
                running: true,
            }
        }
        ReflowEnter::Pop {
            scale,
            duration,
            ease,
            ..
        } => {
            if duration.is_zero() || (!wait && active_elapsed >= duration) {
                return EnterPose::default();
            }
            if wait {
                return EnterPose {
                    opacity: 0.0,
                    offset_x: 0.0,
                    offset_y: 0.0,
                    scale,
                    running: true,
                };
            }
            let p = (active_elapsed.as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0);
            let e = ease.solve(p);
            EnterPose {
                opacity: e.clamp(0.0, 1.0).powi(2),
                offset_x: 0.0,
                offset_y: 0.0,
                scale: scale + (1.0 - scale) * e,
                running: true,
            }
        }
    }
}

/// Wraps a reflow container element so children compute positions relative to its origin.
pub fn reflow_container(
    state: Rc<RefCell<ReflowState>>,
    child: impl IntoElement,
) -> ReflowContainer {
    ReflowContainer {
        state,
        child: child.into_any_element(),
    }
}

/// Container [`Element`] that establishes the relative coordinate space for [`ReflowItem`] children.
pub struct ReflowContainer {
    state: Rc<RefCell<ReflowState>>,
    child: AnyElement,
}

impl IntoElement for ReflowContainer {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for ReflowContainer {
    type RequestLayoutState = LayoutId;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let child_layout = self.child.request_layout(window, cx);
        let style = Style {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            min_size: Size {
                width: Length::Definite(px(0.0).into()),
                height: Length::Auto,
            },
            ..Style::default()
        };
        let layout_id = window.request_layout(style, [child_layout], cx);
        (layout_id, child_layout)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.state.borrow_mut().container_origin = Some(bounds.origin);
        self.child.prepaint(window, cx);
        self.state.borrow_mut().mounted = true;
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

/// Wraps a keyed child inside [`reflow_container`] so it glides via FLIP when reordered or moved.
pub fn reflow_item(
    state: &Rc<RefCell<ReflowState>>,
    key: impl Into<SharedString>,
    enter_rank: usize,
    child: impl IntoElement,
) -> ReflowItem {
    let key: SharedString = key.into();
    let (at, pose, known_layout) = {
        let mut st = state.borrow_mut();
        let at = st.frame_at;
        let gen_now = st.generation;
        let mounted = st.mounted;
        let enter_spec = st.enter;

        let entry = st.entries.entry(key.clone()).or_default();
        let was_present_last_frame = entry.last_gen + 1 == gen_now;
        if mounted
            && !was_present_last_frame
            && !reduced_motion()
            && !matches!(enter_spec, ReflowEnter::None)
            && entry.enter_flight.is_none()
        {
            entry.enter_flight = Some(EnterFlight {
                spec: enter_spec,
                rank: enter_rank,
                started_at: at,
            });
        }
        entry.last_gen = gen_now;

        let pose = entry
            .enter_flight
            .map(|ef| eval_enter(ef, at))
            .unwrap_or_default();
        (at, pose, entry.last_layout)
    };

    let content = if !pose.running {
        child.into_any_element()
    } else {
        let mut inner = child.into_any_element();
        if (pose.scale - 1.0).abs() > 0.001
            && let Some(known) = known_layout
            && known.size.width > px(0.0)
            && known.size.height > px(0.0)
        {
            inner = scaled_box(inner, known.size, pose.scale, pose.scale).into_any_element();
        }
        div()
            .relative()
            .min_w_0()
            .flex_shrink()
            .when(pose.offset_x.abs() > 0.1, |d| d.left(px(pose.offset_x)))
            .when(pose.offset_y.abs() > 0.1, |d| d.top(px(pose.offset_y)))
            .opacity(pose.opacity)
            .child(inner)
            .into_any_element()
    };

    ReflowItem {
        state: state.clone(),
        key,
        at,
        enter_running: pose.running,
        flex_shrink: 1.0,
        min_w_0: false,
        child: content,
    }
}

/// Keyed child [`Element`] that measures relative layout bounds and applies FLIP offset in prepaint.
pub struct ReflowItem {
    state: Rc<RefCell<ReflowState>>,
    key: SharedString,
    at: Instant,
    enter_running: bool,
    flex_shrink: f32,
    min_w_0: bool,
    child: AnyElement,
}

impl ReflowItem {
    /// Allows the wrapped item to shrink below its content's intrinsic minimum width (useful for
    /// truncating trailing items inside flex rows).
    pub fn shrink(mut self) -> Self {
        self.flex_shrink = 1.0;
        self.min_w_0 = true;
        self
    }

    /// Prevents the wrapped item from shrinking inside a tight flex container.
    pub fn flex_none(mut self) -> Self {
        self.flex_shrink = 0.0;
        self.min_w_0 = false;
        self
    }
}

impl IntoElement for ReflowItem {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

fn bounds_moved(a: Bounds<Pixels>, b: Bounds<Pixels>, check_size: bool) -> bool {
    let dx = (f32::from(a.origin.x) - f32::from(b.origin.x)).abs();
    let dy = (f32::from(a.origin.y) - f32::from(b.origin.y)).abs();
    if dx > 1.0 || dy > 1.0 {
        return true;
    }
    if check_size {
        let dw = (f32::from(a.size.width) - f32::from(b.size.width)).abs();
        let dh = (f32::from(a.size.height) - f32::from(b.size.height)).abs();
        if dw > 1.0 || dh > 1.0 {
            return true;
        }
    }
    false
}

impl Element for ReflowItem {
    type RequestLayoutState = LayoutId;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let child_layout = self.child.request_layout(window, cx);
        let mut style = Style {
            flex_shrink: self.flex_shrink,
            ..Style::default()
        };
        if self.min_w_0 {
            style.min_size.width = Length::Definite(px(0.0).into());
        }
        let layout_id = window.request_layout(style, [child_layout], cx);
        (layout_id, child_layout)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let (delta, need_frame) = {
            let mut st = self.state.borrow_mut();
            let origin = st.container_origin.unwrap_or_default();
            let rel_bounds = Bounds::new(bounds.origin - origin, bounds.size);
            let mounted = st.mounted;
            let travel_duration = st.travel_duration;
            let travel_ease = st.travel_ease;
            let scale_size = st.scale_size;
            let entry = st.entries.entry(self.key.clone()).or_default();

            if reduced_motion() || !mounted {
                entry.move_flight = None;
                entry.last_layout = Some(rel_bounds);
                entry.last_visual = Some(rel_bounds);
                (Point::default(), false)
            } else {
                if let Some(prev_layout) = entry.last_layout
                    && bounds_moved(prev_layout, rel_bounds, scale_size)
                {
                    let from = entry.last_visual.unwrap_or(prev_layout);
                    entry.move_flight = Some(MoveFlight {
                        from,
                        to: rel_bounds,
                        started_at: self.at,
                        duration: travel_duration,
                        ease: travel_ease,
                    });
                }
                entry.last_layout = Some(rel_bounds);

                let (visual, move_running) = if let Some(flight) = entry.move_flight {
                    let p = progress(flight.started_at, flight.duration, self.at);
                    if p >= 1.0 {
                        entry.move_flight = None;
                        (rel_bounds, false)
                    } else {
                        let e = flight.ease.solve(p);
                        (Bounds::lerp(flight.from, flight.to, e), true)
                    }
                } else {
                    (rel_bounds, false)
                };
                entry.last_visual = Some(Bounds::new(visual.origin, rel_bounds.size));
                let dx = (f32::from(visual.origin.x) - f32::from(rel_bounds.origin.x)).round();
                let dy = (f32::from(visual.origin.y) - f32::from(rel_bounds.origin.y)).round();
                (point(px(dx), px(dy)), move_running || self.enter_running)
            }
        };

        if need_frame {
            request_frame(window);
        }

        if f32::from(delta.x).abs() > 0.0 || f32::from(delta.y).abs() > 0.0 {
            window.with_element_offset(delta, |window| {
                self.child.prepaint(window, cx);
            });
        } else {
            self.child.prepaint(window, cx);
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui::{
        Context, IntoElement, ParentElement, Render, SharedString, Styled, TestAppContext, Window,
        div, px,
    };

    use super::*;
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{bounds_of, open_window};

    struct ReflowHarness {
        items: Vec<&'static str>,
        scroll_y: f32,
        state: Rc<RefCell<ReflowState>>,
    }

    impl Render for ReflowHarness {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let at = now();
            self.state.borrow_mut().begin_frame(at);
            let rows =
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .children(self.items.iter().enumerate().map(|(ix, &name)| {
                        let sel = format!("rf-{name}");
                        reflow_item(
                            &self.state,
                            SharedString::from(name),
                            ix,
                            div()
                                .id(SharedString::from(sel.clone()))
                                .debug_selector(move || sel)
                                .w(px(120.0))
                                .h(px(32.0))
                                .child(name),
                        )
                    }));
            div()
                .size_full()
                .pt(px(self.scroll_y))
                .child(reflow_container(self.state.clone(), rows))
        }
    }

    #[gpui::test]
    fn reorder_glides_with_flip_and_settles_to_zero_idle_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| ReflowHarness {
            items: vec!["alpha", "beta", "gamma"],
            scroll_y: 0.0,
            state: Rc::new(RefCell::new(ReflowState::new())),
        });
        assert_idle(vcx);

        let a_before = bounds_of(vcx, "rf-alpha").unwrap();
        let c_before = bounds_of(vcx, "rf-gamma").unwrap();
        assert!(a_before.origin.y < c_before.origin.y);

        view.update(vcx, |h, cx| {
            h.items = vec!["gamma", "beta", "alpha"];
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "reorder starts FLIP travel");
        // At t = 0 of flight, alpha is still visually near its old origin.
        let a_t0 = bounds_of(vcx, "rf-alpha").unwrap();
        assert!((f32::from(a_t0.origin.y) - f32::from(a_before.origin.y)).abs() <= 2.0);

        advance(REFLOW_DURATION / 2);
        render_frame(vcx);
        let a_mid = bounds_of(vcx, "rf-alpha").unwrap();
        assert!(
            a_mid.origin.y > a_before.origin.y && a_mid.origin.y <= c_before.origin.y + px(12.0),
            "alpha is mid-flight toward gamma's slot: before={a_before:?} mid={a_mid:?}"
        );

        settle(vcx);
        assert_idle(vcx);
        let a_end = bounds_of(vcx, "rf-alpha").unwrap();
        assert!((f32::from(a_end.origin.y) - f32::from(c_before.origin.y)).abs() <= 1.0);
    }

    #[gpui::test]
    fn container_offset_change_does_not_trigger_fake_reflow(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| ReflowHarness {
            items: vec!["alpha", "beta"],
            scroll_y: 12.0,
            state: Rc::new(RefCell::new(ReflowState::new())),
        });
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.scroll_y = 84.0;
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert_eq!(probe.requested(), 0, "scrolling must not trigger reflow");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn new_item_and_reduced_motion_behave_correctly(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        {
            let _r = reduced_motion_override(false);
            let (view, vcx) = open_window(cx, |_, _| ReflowHarness {
                items: vec!["alpha", "beta"],
                scroll_y: 0.0,
                state: Rc::new(RefCell::new(ReflowState::new())),
            });
            assert_idle(vcx);
            view.update(vcx, |h, cx| {
                h.items = vec!["alpha", "beta", "delta"];
                cx.notify();
            });
            let probe = FrameProbe::start();
            render_frame(vcx);
            assert!(probe.requested() > 0, "newly added item animates entrance");
            settle(vcx);
            assert_idle(vcx);
        }
        {
            let _r = reduced_motion_override(true);
            let (view, vcx) = open_window(cx, |_, _| ReflowHarness {
                items: vec!["alpha", "beta"],
                scroll_y: 0.0,
                state: Rc::new(RefCell::new(ReflowState::new())),
            });
            view.update(vcx, |h, cx| {
                h.items = vec!["beta", "alpha", "delta"];
                cx.notify();
            });
            let probe = FrameProbe::start();
            render_frame(vcx);
            assert_eq!(probe.requested(), 0);
            assert_idle(vcx);
        }
    }
}
