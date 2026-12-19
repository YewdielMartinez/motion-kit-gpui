//! Lote 1d: [`SlideIndicator`], the sliding highlight behind a row of items (web `slideIndicator`:
//! `SIGNATURE` over 450 ms, or the `DOCK_PILL` spring).
//!
//! The web measures `offsetLeft / offsetWidth` of the selected option and tweens the pill's box to
//! it. Here every item measures itself in **prepaint** ([`SlideIndicator::item`]), and the highlight
//! ([`SlideIndicator::layer`]) reads those measurements in **paint** of the same frame (gpui
//! prepaints the whole tree before painting any of it, so they are never a frame stale) and
//! interpolates from the rect it painted last. Nothing is stored in the caller except the
//! [`SlideIndicator`] itself and the selected index.
//!
//! Behaviour:
//!
//! - **Retarget without a jump.** Selecting another item while the pill is travelling restarts from
//!   the rect painted now (a [`Tween`] does; the spring variant also keeps its velocity).
//! - **The first paint snaps.** With no previous rect there is nothing to travel from, so the pill
//!   appears on the selected item with no animation (also after [`SlideIndicator::select`]`(None)`).
//! - **Resize / relayout snaps.** If the selected item's box changes while it stays selected (the
//!   window or the row was resized), the pill follows at once, like the web's `immediate: true`.
//!   Rects are kept relative to the layer, so moving or scrolling the whole row never animates.
//! - **Reduced motion** (see [`reduced_motion`](super::reduced_motion)) snaps to the selected item.
//! - **0 frames at rest:** frames are requested (through [`request_frame`]) only while the pill
//!   moves.
//!
//! The web's optional scroller centring is not ported (a scrolling row is the caller's concern).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{Bounds, Hsla, IntoElement, Pixels, Point, Styled, canvas, fill, px, size};
use mk_theme::motion::{Ease, Spring};

use super::{SpringValue, Tween, duration, ease, now, request_frame, spring};

/// How a [`SlideIndicator`] travels between items.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IndicatorMotion {
    /// An eased tween (the web `slideIndicator`): [`duration::BASE`] with [`ease::SIGNATURE`] by
    /// default (a strong deceleration, no overshoot).
    Tween {
        duration: std::time::Duration,
        ease: Ease,
    },
    /// One physical spring per edge (x, y, width, height), e.g. [`spring::DOCK_PILL`]: keeps its
    /// momentum when retargeted.
    Spring(Spring),
}

impl IndicatorMotion {
    /// `SIGNATURE` over 450 ms: the web `slideIndicator` (tabs, segmented controls). The default.
    pub const SIGNATURE: Self = Self::Tween {
        duration: duration::BASE,
        ease: ease::SIGNATURE,
    };
    /// `SWATCH` over 450 ms: a slight overshoot (the web pagination uses `SWATCH`).
    pub const SWATCH: Self = Self::Tween {
        duration: duration::BASE,
        ease: ease::SWATCH,
    };
    /// The dock's pill: `spring::DOCK_PILL` (380 / 30).
    pub const DOCK_PILL: Self = Self::Spring(spring::DOCK_PILL);
}

impl Default for IndicatorMotion {
    fn default() -> Self {
        Self::SIGNATURE
    }
}

/// Rest thresholds (px, px/s) of the spring variant: sub-pixel, so it stops asking for frames as
/// soon as the pill is visually on its item.
const REST_DELTA: f32 = 0.05;
const REST_SPEED: f32 = 0.5;

struct Inner {
    motion: IndicatorMotion,
    selected: Option<usize>,
    /// Measured boxes of the items, in window coordinates (written in prepaint).
    items: Vec<Option<Bounds<Pixels>>>,
    /// The item the pill is on or travelling to.
    placed: Option<usize>,
    /// Where it is going, relative to the layer.
    target: Option<Bounds<Pixels>>,
    tween: Tween<Bounds<Pixels>>,
    /// `x, y, width, height` for the spring variant.
    springs: [SpringValue; 4],
    /// The last rect produced by [`SlideIndicator::sync_at`], relative to the layer.
    current: Option<Bounds<Pixels>>,
}

impl Inner {
    fn new(motion: IndicatorMotion) -> Self {
        let spring_of = match motion {
            IndicatorMotion::Spring(s) => s,
            IndicatorMotion::Tween { .. } => spring::DOCK_PILL,
        };
        Self {
            motion,
            selected: None,
            items: Vec::new(),
            placed: None,
            target: None,
            tween: Tween::new(Bounds::default()),
            springs: [SpringValue::new(0.0, spring_of).with_rest(REST_DELTA, REST_SPEED); 4],
            current: None,
        }
    }

    fn snap(&mut self, rect: Bounds<Pixels>) {
        self.tween.set(rect);
        for (spring, v) in self.springs.iter_mut().zip(edges(rect)) {
            spring.snap(v);
        }
        self.target = Some(rect);
    }

    fn retarget(&mut self, rect: Bounds<Pixels>, at: Instant) {
        match self.motion {
            IndicatorMotion::Tween { duration, ease } => self.tween.to_at(rect, duration, ease, at),
            IndicatorMotion::Spring(s) => {
                for (spring, v) in self.springs.iter_mut().zip(edges(rect)) {
                    spring.set_spring(s);
                    spring.set_target_at(v, at);
                }
            }
        }
        self.target = Some(rect);
    }

    fn sample(&mut self, at: Instant) -> Bounds<Pixels> {
        match self.motion {
            IndicatorMotion::Tween { .. } => self.tween.value_at(at),
            IndicatorMotion::Spring(_) => {
                let [x, y, w, h] = self.springs.each_mut().map(|s| s.advance_to(at));
                Bounds::new(
                    Point::new(px(x), px(y)),
                    size(px(w.max(0.0)), px(h.max(0.0))),
                )
            }
        }
    }

    fn running_at(&self, at: Instant) -> bool {
        match self.motion {
            IndicatorMotion::Tween { .. } => self.tween.is_running_at(at),
            IndicatorMotion::Spring(_) => self.springs.iter().any(|s| !s.is_settled()),
        }
    }
}

fn edges(b: Bounds<Pixels>) -> [f32; 4] {
    [
        f32::from(b.origin.x),
        f32::from(b.origin.y),
        f32::from(b.size.width),
        f32::from(b.size.height),
    ]
}

/// The sliding highlight behind a row of items: a segmented control's selected pill, a tab
/// underline, a navigation highlight. Create it once, keep it in the entity that renders the row,
/// and clone it freely (clones share the same state).
///
/// 1. Call [`select`](Self::select) in `render` with the selected index (idempotent).
/// 2. Put [`layer`](Self::layer) as the **first** child of the row (it paints behind the items).
/// 3. Put [`item`](Self::item)`(i)` inside each item, so it can be measured.
///
/// The model does not wait for the animation: change the selection and fire callbacks as usual;
/// the pill only decorates the change. Under it, a [`Tween`] (default, `SWATCH` over 450 ms) or one
/// spring per edge ([`IndicatorMotion::DOCK_PILL`]) interpolates between the measured boxes.
///
/// ```
/// use gpui::{Context, InteractiveElement, IntoElement, ParentElement, Render, Styled, Window, div, px};
/// use mk_theme::Theme;
/// use mk_ui::motion::SlideIndicator;
/// # use gpui::StatefulInteractiveElement;
///
/// /// A SegmentedControl-like row: the pill slides between the options.
/// struct Row {
///     theme: Theme,
///     selected: usize,
///     pill: SlideIndicator,
/// }
///
/// impl Render for Row {
///     fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
///         self.pill.select(Some(self.selected));
///         div()
///             .flex()
///             .gap(px(2.))
///             .p(px(2.))
///             // First child: painted behind the items.
///             .child(self.pill.layer(self.theme.selected_fill(), px(8.)))
///             .children(["System", "Dark", "Light"].into_iter().enumerate().map(|(i, label)| {
///                 div()
///                     .id(("opt", i))
///                     .px(px(12.))
///                     .py(px(6.))
///                     .child(self.pill.item(i)) // measures this option in prepaint
///                     .child(label)
///                     .on_click(cx.listener(move |this, _, _, cx| {
///                         this.selected = i; // the model changes at once
///                         cx.notify();
///                     }))
///             }))
///     }
/// }
/// ```
///
/// The dock variant keeps the same wiring and only changes the motion:
///
/// ```
/// use mk_ui::motion::{IndicatorMotion, SlideIndicator};
/// let pill = SlideIndicator::with_motion(IndicatorMotion::DOCK_PILL);
/// assert_eq!(pill.selected(), None);
/// ```
#[derive(Clone)]
pub struct SlideIndicator {
    inner: Rc<RefCell<Inner>>,
}

impl Default for SlideIndicator {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for SlideIndicator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self.inner.borrow();
        f.debug_struct("SlideIndicator")
            .field("motion", &s.motion)
            .field("selected", &s.selected)
            .field("rect", &s.current)
            .finish()
    }
}

impl SlideIndicator {
    /// `SIGNATURE` over 450 ms ([`IndicatorMotion::SIGNATURE`]).
    pub fn new() -> Self {
        Self::with_motion(IndicatorMotion::default())
    }

    /// With an explicit motion ([`IndicatorMotion::DOCK_PILL`] for a spring).
    pub fn with_motion(motion: IndicatorMotion) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner::new(motion))),
        }
    }

    /// Selects the item the pill goes to (`None` hides it). Idempotent: call it on every render.
    pub fn select(&self, index: Option<usize>) {
        self.inner.borrow_mut().selected = index;
    }

    /// The selected index.
    pub fn selected(&self) -> Option<usize> {
        self.inner.borrow().selected
    }

    /// Records the box of item `index` (window coordinates). [`SlideIndicator::item`] does this in
    /// prepaint; call it yourself only from tests or a custom element.
    pub fn measure(&self, index: usize, bounds: Bounds<Pixels>) {
        let mut s = self.inner.borrow_mut();
        if s.items.len() <= index {
            s.items.resize(index + 1, None);
        }
        s.items[index] = Some(bounds);
    }

    /// Forgets the measurements of items from `len` on (the row got shorter).
    pub fn truncate_items(&self, len: usize) {
        self.inner.borrow_mut().items.truncate(len);
    }

    /// The measured box of item `index` (window coordinates), if any.
    pub fn measured(&self, index: usize) -> Option<Bounds<Pixels>> {
        self.inner.borrow().items.get(index).copied().flatten()
    }

    /// An invisible child for each item that measures it in prepaint. It fills the item
    /// (`absolute`, `size_full`) and paints nothing; the item may be any element.
    pub fn item(&self, index: usize) -> impl IntoElement + use<> {
        let this = self.clone();
        canvas(
            move |bounds, _, _| this.measure(index, bounds),
            |_, _, _, _| {},
        )
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
    }

    /// The highlight: an absolutely positioned child (fills the row) that paints a rounded quad of
    /// `fill` (e.g. [`Theme::selected_fill`](mk_theme::Theme::selected_fill)) behind the next
    /// siblings and requests frames only while it moves. Put it **first** in the row. Paints nothing
    /// while no item is selected or measured.
    pub fn layer<C: Into<Hsla>>(&self, color: C, radius: Pixels) -> impl IntoElement + use<C> {
        self.layer_outlined(color, None, radius)
    }

    /// [`SlideIndicator::layer`] with an optional 1 px `border` around the pill (light themes,
    /// where a soft fill alone barely separates from the track).
    pub fn layer_outlined<C: Into<Hsla>>(
        &self,
        color: C,
        border: Option<Hsla>,
        radius: Pixels,
    ) -> impl IntoElement + use<C> {
        let this = self.clone();
        let color = color.into();
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let at = now();
                if let Some(rect) = this.sync_at(bounds.origin, at) {
                    let on_window = Bounds::new(bounds.origin + rect.origin, rect.size);
                    let quad = fill(on_window, color).corner_radii(radius);
                    window.paint_quad(match border {
                        Some(b) => quad.border_widths(px(1.0)).border_color(b),
                        None => quad,
                    });
                    if this.is_running_at(at) {
                        request_frame(window);
                    }
                }
            },
        )
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
    }

    /// Reconciles the selection with the measurements at `at` and returns the pill's rect
    /// **relative to the layer** (`origin` is the layer's window origin), or `None` when nothing is
    /// selected or measured yet. This is what [`SlideIndicator::layer`] calls in paint.
    ///
    /// - first placement (or after `select(None)`): snap;
    /// - another item selected: retarget from the rect now;
    /// - same item, its box changed (resize, relayout): snap.
    pub fn sync_at(&self, origin: Point<Pixels>, at: Instant) -> Option<Bounds<Pixels>> {
        let mut s = self.inner.borrow_mut();
        let Some(selected) = s.selected else {
            s.placed = None;
            s.target = None;
            s.current = None;
            return None;
        };
        let want = s
            .items
            .get(selected)
            .copied()
            .flatten()
            .map(|b| Bounds::new(b.origin - origin, b.size));
        if let Some(rect) = want {
            match s.placed {
                None => s.snap(rect),
                Some(p) if p != selected => s.retarget(rect, at),
                Some(_) if s.target != Some(rect) => s.snap(rect),
                Some(_) => {}
            }
            s.placed = Some(selected);
        }
        // `want == None` with an old placement keeps painting the old rect until the new item
        // is measured; with no placement there is nothing to paint.
        s.placed?;
        let rect = s.sample(at);
        s.current = Some(rect);
        Some(rect)
    }

    /// The last rect [`SlideIndicator::sync_at`] produced (relative to the layer).
    pub fn rect(&self) -> Option<Bounds<Pixels>> {
        self.inner.borrow().current
    }

    /// Where the pill is going (relative to the layer).
    pub fn target(&self) -> Option<Bounds<Pixels>> {
        self.inner.borrow().target
    }

    /// Whether the pill is still travelling at `at` (a frame is needed).
    pub fn is_running_at(&self, at: Instant) -> bool {
        self.inner.borrow().running_at(at)
    }

    /// Whether the pill is still travelling now.
    pub fn is_running(&self) -> bool {
        self.is_running_at(now())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::time::Duration;

    use gpui::{
        Context, InteractiveElement, ParentElement, Render, StatefulInteractiveElement,
        TestAppContext, Window, div, point,
    };

    use super::*;
    use crate::motion::testing::{
        self, FrameProbe, advance, freeze_clock, reduced_motion_override, render_frame,
    };

    const MS: fn(u64) -> Duration = Duration::from_millis;
    const ORIGIN: Point<Pixels> = Point {
        x: px(0.0),
        y: px(0.0),
    };

    fn rect(x: f32, w: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(0.0)), size(px(w), px(28.0)))
    }

    fn x_of(b: Bounds<Pixels>) -> f32 {
        f32::from(b.origin.x)
    }

    /// Three items 60 / 80 / 100 wide, laid out side by side.
    fn row(pill: &SlideIndicator) {
        pill.measure(0, rect(0.0, 60.0));
        pill.measure(1, rect(64.0, 80.0));
        pill.measure(2, rect(148.0, 100.0));
    }

    #[test]
    fn nothing_selected_or_measured_paints_nothing() {
        let _r = reduced_motion_override(false);
        let pill = SlideIndicator::new();
        assert_eq!(pill.sync_at(ORIGIN, now()), None);
        pill.select(Some(0)); // selected but not measured yet
        assert_eq!(pill.sync_at(ORIGIN, now()), None);
        row(&pill);
        assert_eq!(pill.sync_at(ORIGIN, now()), Some(rect(0.0, 60.0)));
        pill.select(None);
        assert_eq!(pill.sync_at(ORIGIN, now()), None, "hidden again");
        assert_eq!(pill.rect(), None);
    }

    #[test]
    fn first_paint_snaps_without_animating() {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let t0 = now();
        let pill = SlideIndicator::new();
        row(&pill);
        pill.select(Some(1));
        assert_eq!(pill.sync_at(ORIGIN, t0), Some(rect(64.0, 80.0)));
        assert!(!pill.is_running_at(t0), "no travel on the first paint");
        // Reappearing after being hidden is a first paint too.
        pill.select(None);
        pill.sync_at(ORIGIN, t0);
        pill.select(Some(2));
        assert_eq!(pill.sync_at(ORIGIN, t0), Some(rect(148.0, 100.0)));
        assert!(!pill.is_running_at(t0));
    }

    #[test]
    fn selecting_another_item_slides_with_swatch_in_450ms_then_stops() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        let pill = SlideIndicator::new();
        row(&pill);
        pill.select(Some(0));
        pill.sync_at(ORIGIN, t0);

        pill.select(Some(2));
        let start = pill.sync_at(ORIGIN, t0).unwrap();
        assert_eq!(start, rect(0.0, 60.0), "starts where it was painted");
        assert!(pill.is_running_at(t0));

        let mid = pill.sync_at(ORIGIN, t0 + MS(150)).unwrap();
        assert!(x_of(mid) > 0.0 && x_of(mid) < 148.0 + 10.0, "{mid:?}");
        assert!(pill.is_running_at(t0 + MS(150)));

        let end = pill.sync_at(ORIGIN, t0 + duration::BASE).unwrap();
        assert_eq!(end, rect(148.0, 100.0));
        assert!(!pill.is_running_at(t0 + duration::BASE));
        assert_eq!(pill.target(), Some(rect(148.0, 100.0)));
    }

    #[test]
    fn default_signature_lands_without_overshoot() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        let pill = SlideIndicator::new();
        row(&pill);
        pill.select(Some(0));
        pill.sync_at(ORIGIN, t0);
        pill.select(Some(2));
        pill.sync_at(ORIGIN, t0);
        let max = (0..=45)
            .map(|i| x_of(pill.sync_at(ORIGIN, t0 + MS(i * 10)).unwrap()))
            .fold(f32::MIN, f32::max);
        assert!(
            max <= 148.0 + 1e-3,
            "SIGNATURE never passes the target: {max}"
        );
    }

    #[test]
    fn swatch_overshoots_the_target_a_little() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        let pill = SlideIndicator::with_motion(IndicatorMotion::SWATCH);
        row(&pill);
        pill.select(Some(0));
        pill.sync_at(ORIGIN, t0);
        pill.select(Some(2));
        pill.sync_at(ORIGIN, t0);
        let max = (0..=45)
            .map(|i| x_of(pill.sync_at(ORIGIN, t0 + MS(i * 10)).unwrap()))
            .fold(f32::MIN, f32::max);
        assert!(max > 148.0, "SWATCH overshoots: {max}");
    }

    #[test]
    fn retarget_mid_flight_does_not_jump() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        let pill = SlideIndicator::new();
        row(&pill);
        pill.select(Some(0));
        pill.sync_at(ORIGIN, t0);
        pill.select(Some(2));
        pill.sync_at(ORIGIN, t0);
        let at = t0 + MS(160);
        let before = pill.sync_at(ORIGIN, at).unwrap();
        // Change of mind: back to the middle one, at the same instant.
        pill.select(Some(1));
        let after = pill.sync_at(ORIGIN, at).unwrap();
        assert!(
            (x_of(before) - x_of(after)).abs() < 1e-3
                && (f32::from(before.size.width) - f32::from(after.size.width)).abs() < 1e-3,
            "jumped {before:?} -> {after:?}"
        );
        // ...then it keeps moving continuously and lands on the new item.
        let next = pill.sync_at(ORIGIN, at + MS(16)).unwrap();
        assert!(
            (x_of(next) - x_of(after)).abs() < 30.0,
            "{after:?} -> {next:?}"
        );
        assert_eq!(
            pill.sync_at(ORIGIN, at + duration::BASE).unwrap(),
            rect(64.0, 80.0)
        );
    }

    #[test]
    fn resizing_the_selected_item_snaps() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        let pill = SlideIndicator::new();
        row(&pill);
        pill.select(Some(1));
        pill.sync_at(ORIGIN, t0);
        // The window got wider: the item moved and grew.
        pill.measure(1, rect(90.0, 120.0));
        assert_eq!(pill.sync_at(ORIGIN, t0), Some(rect(90.0, 120.0)));
        assert!(!pill.is_running_at(t0), "a resize does not animate");
        // Resizing while travelling also lands on the new box at once.
        pill.select(Some(2));
        pill.sync_at(ORIGIN, t0);
        assert!(pill.is_running_at(t0));
        pill.measure(2, rect(170.0, 90.0));
        assert_eq!(pill.sync_at(ORIGIN, t0 + MS(10)), Some(rect(170.0, 90.0)));
        assert!(!pill.is_running_at(t0 + MS(10)));
    }

    #[test]
    fn moving_the_whole_row_does_not_animate() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        let pill = SlideIndicator::new();
        // The row sits at x = 100; the items are measured in window coordinates.
        let at100 = point(px(100.0), px(0.0));
        pill.measure(0, rect(100.0, 60.0));
        pill.measure(1, rect(164.0, 80.0));
        pill.select(Some(1));
        assert_eq!(pill.sync_at(at100, t0), Some(rect(64.0, 80.0)));
        // The row scrolls 30 px: the items and the layer move together, the rect is unchanged.
        let at70 = point(px(70.0), px(0.0));
        pill.measure(0, rect(70.0, 60.0));
        pill.measure(1, rect(134.0, 80.0));
        assert_eq!(pill.sync_at(at70, t0), Some(rect(64.0, 80.0)));
        assert!(!pill.is_running_at(t0));
    }

    #[test]
    fn an_item_measured_late_is_reached_by_travelling() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        let pill = SlideIndicator::new();
        pill.measure(0, rect(0.0, 60.0));
        pill.select(Some(0));
        pill.sync_at(ORIGIN, t0);
        pill.select(Some(1)); // not measured yet: keep painting the old rect
        assert_eq!(pill.sync_at(ORIGIN, t0), Some(rect(0.0, 60.0)));
        assert!(!pill.is_running_at(t0));
        pill.measure(1, rect(64.0, 80.0));
        pill.sync_at(ORIGIN, t0 + MS(16));
        assert!(pill.is_running_at(t0 + MS(16)));
        assert_eq!(
            pill.sync_at(ORIGIN, t0 + MS(16) + duration::BASE),
            Some(rect(64.0, 80.0))
        );
    }

    #[test]
    fn reduced_motion_snaps_to_the_selected_item() {
        let _r = reduced_motion_override(true);
        let t0 = now();
        for motion in [IndicatorMotion::SWATCH, IndicatorMotion::DOCK_PILL] {
            let pill = SlideIndicator::with_motion(motion);
            row(&pill);
            pill.select(Some(0));
            pill.sync_at(ORIGIN, t0);
            pill.select(Some(2));
            assert_eq!(pill.sync_at(ORIGIN, t0), Some(rect(148.0, 100.0)));
            assert!(!pill.is_running_at(t0));
        }
    }

    #[test]
    fn the_dock_spring_keeps_momentum_converges_and_stops() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        let pill = SlideIndicator::with_motion(IndicatorMotion::DOCK_PILL);
        row(&pill);
        pill.select(Some(0));
        assert_eq!(pill.sync_at(ORIGIN, t0), Some(rect(0.0, 60.0)));
        assert!(!pill.is_running_at(t0), "first paint snaps");

        pill.select(Some(2));
        pill.sync_at(ORIGIN, t0);
        assert!(pill.is_running_at(t0));
        let at = t0 + MS(120);
        let before = pill.sync_at(ORIGIN, at).unwrap();
        assert!(x_of(before) > 1.0 && x_of(before) < 148.0, "{before:?}");

        // Retarget mid-flight: no jump (positions identical at the same instant).
        pill.select(Some(1));
        let after = pill.sync_at(ORIGIN, at).unwrap();
        assert!(
            (x_of(before) - x_of(after)).abs() < 1e-3,
            "{before:?} {after:?}"
        );
        let mut t = at;
        while pill.is_running_at(t) {
            t += MS(16);
            pill.sync_at(ORIGIN, t);
            assert!(t < t0 + MS(5000), "the spring never stopped");
        }
        assert_eq!(pill.rect(), Some(rect(64.0, 80.0)), "settled exactly on it");
    }

    // --- in a real window ---------------------------------------------------------------------

    /// A SegmentedControl-like row: the pill layer, then three fixed-width options.
    struct Row {
        selected: usize,
        pill: SlideIndicator,
    }

    impl Render for Row {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.pill.select(Some(self.selected));
            div().size_full().child(
                div()
                    .flex()
                    .w(px(240.0))
                    .h(px(28.0))
                    .child(self.pill.layer(gpui::rgb(0x3355ff), px(8.0)))
                    .children(
                        [60.0_f32, 80.0, 100.0]
                            .into_iter()
                            .enumerate()
                            .map(|(i, w)| {
                                div()
                                    .id(("opt", i))
                                    .relative()
                                    .w(px(w))
                                    .h(px(28.0))
                                    .child(self.pill.item(i))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.selected = i;
                                        cx.notify();
                                    }))
                            }),
                    ),
            )
        }
    }

    fn open_row(
        cx: &mut TestAppContext,
        motion: IndicatorMotion,
    ) -> (gpui::Entity<Row>, &mut gpui::VisualTestContext) {
        crate::testing::open_window(cx, move |_, _| Row {
            selected: 0,
            pill: SlideIndicator::with_motion(motion),
        })
    }

    fn pill_of(view: &gpui::Entity<Row>, vcx: &gpui::VisualTestContext) -> SlideIndicator {
        view.read_with(vcx, |v, _| v.pill.clone())
    }

    #[gpui::test]
    fn window_first_paint_lands_on_the_item_and_asks_for_nothing(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let probe = FrameProbe::start();
        let (view, vcx) = open_row(cx, IndicatorMotion::SWATCH);
        let pill = pill_of(&view, vcx);
        let first = pill.rect().expect("painted on the first frame");
        let item0 = pill.measured(0).unwrap();
        assert_eq!(first.size, item0.size, "snapped to item 0");
        assert_eq!(f32::from(first.origin.x), 0.0);
        assert!(!pill.is_running(), "the first paint does not animate");
        probe.assert_none("first paint");
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn window_selection_slides_retargets_and_settles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_row(cx, IndicatorMotion::SWATCH);
        let pill = pill_of(&view, vcx);

        view.update(vcx, |v, cx| {
            v.selected = 2;
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "travelling asks for frames");
        assert_eq!(
            f32::from(pill.rect().unwrap().origin.x),
            0.0,
            "starts at item 0"
        );

        advance(MS(150));
        render_frame(vcx);
        let mid = pill.rect().unwrap();
        assert!(f32::from(mid.origin.x) > 0.0, "{mid:?}");

        // Change of mind in mid-flight: the pill is continuous at that instant.
        view.update(vcx, |v, cx| {
            v.selected = 1;
            cx.notify();
        });
        render_frame(vcx);
        let after = pill.rect().unwrap();
        assert!(
            (f32::from(mid.origin.x) - f32::from(after.origin.x)).abs() < 1e-3,
            "{mid:?} -> {after:?}"
        );

        testing::settle(vcx);
        let item1 = pill.measured(1).unwrap();
        assert_eq!(pill.rect().unwrap().size, item1.size);
        assert_eq!(f32::from(pill.rect().unwrap().origin.x), 60.0);
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn window_reduced_motion_lands_at_once_and_idles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = open_row(cx, IndicatorMotion::DOCK_PILL);
        let pill = pill_of(&view, vcx);
        view.update(vcx, |v, cx| {
            v.selected = 2;
            cx.notify();
        });
        testing::assert_idle(vcx);
        assert_eq!(f32::from(pill.rect().unwrap().origin.x), 140.0);
    }

    #[gpui::test]
    fn window_spring_settles_and_idles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_row(cx, IndicatorMotion::DOCK_PILL);
        let pill = pill_of(&view, vcx);
        view.update(vcx, |v, cx| {
            v.selected = 1;
            cx.notify();
        });
        render_frame(vcx);
        assert!(pill.is_running());
        testing::settle(vcx);
        assert_eq!(f32::from(pill.rect().unwrap().origin.x), 60.0);
        testing::assert_idle(vcx);
    }
}
