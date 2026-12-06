//! `PageDots`: the morphing page indicator of `components/morphing-page-dots/` (web).
//!
//! A row of 44 px dot buttons on a `surface_2` rail. The current page hides its dot; a 24 × 8 px
//! pill ([`BLOB_WIDTH`] × [`BLOB_HEIGHT`]) marks it. Choosing another page **stretches the leading
//! edge** of the pill: first it widens toward the target and squashes vertically (`scaleY` 0.68)
//! over 180 ms with `WIPE`, then its tail catches up on the shared `SWATCH` curve over 480 ms,
//! starting 130 ms in (`morphing-page-dots/engine.ts:68-69`, `:78-80`). Retargeting mid-flight
//! starts from the pill painted now, like the web.
//!
//! Dimensions, colours and the 150 ms dot fade are the web's (`morphing-page-dots.css:4-11`):
//! 44 px buttons with no gap, an 8 px `.45` muted dot, `.85` on hover, hidden on the current page,
//! a `surface_2` rail with a full radius, and the root at 0.4 opacity when disabled.
//!
//! Keyboard follows the web engine: `←` / `→` walk the pages with wrapping, `Home` / `End` jump to
//! the extremes and move the focus with the value (`engine.ts:85-94`). Only the current page is a
//! tab stop (roving tabindex). GPUI has no RTL direction switch, so the web's RTL arrow mapping is
//! not ported. Click and keyboard update the model at once; the animation only decorates it, and
//! reduced motion places the pill directly with no frames at rest.
//!
//! ```ignore
//! let dots = PageDots::new("pages", &theme, 4, self.page)
//!     .disabled(false)
//!     .on_change(move |index, _, cx| {
//!         entity.update(cx, |this, cx| {
//!             this.page = index;
//!             cx.notify();
//!         });
//!     });
//! ```
//!
//! The web's optional `labels` / `pageIds` / `aria-controls` have no GPUI counterpart (no
//! accessibility tree in this gpui), so they are not exposed.

use std::time::{Duration, Instant};

use gpui::{
    App, ElementId, Entity, IntoElement, RenderOnce, Rgba, SharedString, Window, div, prelude::*,
    px,
};
use mk_theme::{Radius, Theme, motion::ease};

use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{self, Tween};
use crate::press_wiring::{ButtonRoot, Press};

/// Width (px) of one dot button (`morphing-page-dots.css:5` `flex: 0 0 44px`, `width: 44px`).
pub const DOT_SIZE: f32 = 44.0;
/// Diameter (px) of a resting dot (`morphing-page-dots.css:6` `width: 8px`).
pub const DOT_DIAMETER: f32 = 8.0;
/// Width (px) of the travelling pill (`morphing-page-dots.css:11` `width: 24px`).
pub const BLOB_WIDTH: f32 = 24.0;
/// Height (px) of the travelling pill (`morphing-page-dots.css:11` `height: 8px`).
pub const BLOB_HEIGHT: f32 = 8.0;
/// Vertical position (px) of the pill inside the 44 px rail (`morphing-page-dots.css:11` `top: 18px`).
pub const BLOB_TOP: f32 = 18.0;
/// Resting opacity of a dot (`morphing-page-dots.css:6` `opacity: .45`).
pub const DOT_OPACITY: f32 = 0.45;
/// Opacity of a hovered dot (`morphing-page-dots.css:7`).
pub const DOT_HOVER_OPACITY: f32 = 0.85;
/// Fade of the dot opacity (`morphing-page-dots.css:6` `transition: opacity 150ms`).
pub const DOT_FADE: Duration = Duration::from_millis(150);
/// Step 1 of the morph: stretch the leading edge (`morphing-page-dots/engine.ts:78`, `.18` s).
pub const STRETCH_DURATION: Duration = Duration::from_millis(180);
/// `scaleY` the pill squashes to while it stretches (`morphing-page-dots/engine.ts:78`, `.68`).
pub const STRETCH_SCALE_Y: f32 = 0.68;
/// Step 2: the tail catches up (`morphing-page-dots/engine.ts:79`, `.48` s).
pub const TAIL_DURATION: Duration = Duration::from_millis(480);
/// Step 2 starts this long after the stretch (`morphing-page-dots/engine.ts:79`, `.13` s).
pub const TAIL_DELAY: Duration = Duration::from_millis(130);
/// The pill's horizontal left edge (px) for page `index`: the dot's centre minus half the pill
/// (`engine.ts:60-64`: `offsetLeft + size / 2 - 12`).
pub const fn blob_left(index: usize) -> f32 {
    index as f32 * DOT_SIZE + DOT_SIZE / 2.0 - BLOB_WIDTH / 2.0
}

type ChangeFn = std::rc::Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

/// Where the pill is painted at one instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlobPose {
    pub left: f32,
    pub width: f32,
    /// Vertical scale (`1.0` at rest, down to [`STRETCH_SCALE_Y`] mid-stretch).
    pub scale_y: f32,
}

impl BlobPose {
    fn height(self) -> f32 {
        BLOB_HEIGHT * self.scale_y
    }

    fn top(self) -> f32 {
        // `scaleY` around the centre keeps the middle fixed; respacing the height does the same.
        BLOB_TOP + BLOB_HEIGHT * (1.0 - self.scale_y) / 2.0
    }
}

#[derive(Clone, Copy, Debug)]
struct BlobAnim {
    start: Instant,
    from_left: f32,
    from_width: f32,
    from_scale_y: f32,
    end_left: f32,
}

impl BlobAnim {
    fn pose_at(self, at: Instant) -> BlobPose {
        let span = (self.end_left - self.from_left).abs();
        let lead = self.from_left.min(self.end_left);
        let split = TAIL_DELAY.as_secs_f32() / STRETCH_DURATION.as_secs_f32();

        let stretch = motion::progress(self.start, STRETCH_DURATION, at);
        let e1 = ease::WIPE.solve(stretch);
        let step1 = BlobPose {
            left: lerp(self.from_left, lead, e1),
            width: (lerp(self.from_width, span + BLOB_WIDTH, e1)).max(0.0),
            scale_y: lerp(self.from_scale_y, STRETCH_SCALE_Y, e1),
        };

        let elapsed = at.saturating_duration_since(self.start);
        if elapsed <= TAIL_DELAY {
            return step1;
        }
        let from2 = blob_step1_at(self, split);
        let tail = motion::progress(self.start + TAIL_DELAY, TAIL_DURATION, at);
        let e2 = ease::SWATCH.solve(tail);
        BlobPose {
            left: lerp(from2.left, self.end_left, e2),
            width: (lerp(from2.width, BLOB_WIDTH, e2)).max(0.0),
            scale_y: lerp(from2.scale_y, 1.0, e2),
        }
    }

    fn running_at(self, at: Instant) -> bool {
        at.saturating_duration_since(self.start) < TAIL_DELAY + TAIL_DURATION
    }
}

fn blob_step1_at(anim: BlobAnim, t: f32) -> BlobPose {
    let span = (anim.end_left - anim.from_left).abs();
    let lead = anim.from_left.min(anim.end_left);
    let e1 = ease::WIPE.solve(t.clamp(0.0, 1.0));
    BlobPose {
        left: lerp(anim.from_left, lead, e1),
        width: (lerp(anim.from_width, span + BLOB_WIDTH, e1)).max(0.0),
        scale_y: lerp(anim.from_scale_y, STRETCH_SCALE_Y, e1),
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn static_pose(index: usize) -> BlobPose {
    BlobPose {
        left: blob_left(index),
        width: BLOB_WIDTH,
        scale_y: 1.0,
    }
}

fn clamp_index(index: usize, count: usize) -> usize {
    index.min(count.saturating_sub(1))
}

/// The page `key` moves to, with the web wrapping (`engine.ts:88-92`): `←` / `→` step and wrap,
/// `Home` / `End` go to the extremes. `None` for any other key.
fn key_target(key: &str, value: usize, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let last = count - 1;
    match key {
        "left" => Some(if value == 0 { last } else { value - 1 }),
        "right" => Some(if value >= last { 0 } else { value + 1 }),
        "home" => Some(0),
        "end" => Some(last),
        _ => None,
    }
}

struct PageDotsState {
    initialized: bool,
    last_value: usize,
    last_count: usize,
    anim: Option<BlobAnim>,
    hovered: Option<usize>,
    hover: Vec<Tween<f32>>,
}

impl PageDotsState {
    fn new() -> Self {
        Self {
            initialized: false,
            last_value: 0,
            last_count: 0,
            anim: None,
            hovered: None,
            hover: Vec::new(),
        }
    }
}

/// The morphing page indicator. See the [module docs](crate::page_dots).
#[derive(IntoElement)]
pub struct PageDots {
    id: ElementId,
    theme: Theme,
    count: usize,
    value: usize,
    disabled: bool,
    focusable: bool,
    on_change: Option<ChangeFn>,
}

impl PageDots {
    /// Creates an indicator for `count` pages (clamped to 1..=20, like `engine.ts:30`) with the
    /// current `value` (clamped to the last page).
    pub fn new(id: impl Into<ElementId>, theme: &Theme, count: usize, value: usize) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            count: count.clamp(1, 20),
            value,
            disabled: false,
            focusable: true,
            on_change: None,
        }
    }

    /// Dims the whole rail to 0.4 and makes every dot inert (`morphing-page-dots.css:9`).
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus (one roving tab stop + ring); on by default.
    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Called with the new 0-based page on click or keyboard, before the owner re-renders.
    #[must_use]
    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(std::rc::Rc::new(f));
        self
    }
}

impl RenderOnce for PageDots {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let theme = self.theme;
        let c = theme.colors;
        let ring = theme.focus_ring();
        let value = clamp_index(self.value, self.count);
        let count = self.count;
        let interactive = !self.disabled;
        let focusable = interactive && self.focusable;
        let at = motion::now();

        let state_id = ElementId::NamedChild(
            Box::new(self.id.clone()),
            SharedString::new_static("page-dots-state"),
        );
        let state: Entity<PageDotsState> =
            window.use_keyed_state(state_id, cx, |_, _| PageDotsState::new());

        let pose = state.update(cx, |st, _| {
            if st.hover.len() != count {
                st.hover.resize_with(count, || Tween::new(DOT_OPACITY));
            }
            let snap_hover = !st.initialized || st.last_count != count;
            if !st.initialized {
                st.initialized = true;
                st.last_value = value;
                st.last_count = count;
                st.anim = None;
            } else if st.last_count != count {
                st.last_count = count;
                st.last_value = value;
                st.anim = None;
            }
            for (ix, fade) in st.hover.iter_mut().enumerate() {
                let target = if ix == value {
                    0.0
                } else if st.hovered == Some(ix) {
                    DOT_HOVER_OPACITY
                } else {
                    DOT_OPACITY
                };
                if snap_hover {
                    fade.set(target);
                } else {
                    fade.to_at(target, DOT_FADE, ease::FLOW, at);
                }
            }
            if snap_hover {
                return static_pose(value);
            }
            if st.last_value != value {
                let from = match st.anim {
                    Some(anim) if anim.running_at(at) => anim.pose_at(at),
                    _ => static_pose(st.last_value),
                };
                st.anim = Some(BlobAnim {
                    start: at,
                    from_left: from.left,
                    from_width: from.width,
                    from_scale_y: from.scale_y,
                    end_left: blob_left(value),
                });
                st.last_value = value;
            }
            match st.anim {
                Some(anim) if anim.running_at(at) => anim.pose_at(at),
                _ => static_pose(value),
            }
        });

        let anim_running = state.read(cx).anim.is_some_and(|anim| anim.running_at(at));
        let hover_running = state
            .read(cx)
            .hover
            .iter()
            .any(|fade| fade.is_running_at(at));
        if (anim_running || hover_running) && !motion::reduced_motion() {
            motion::request_frame(window);
        }

        let root_id = self.id.clone();
        let mut handles: Vec<gpui::FocusHandle> = Vec::with_capacity(count);
        let mut dots: Vec<gpui::AnyElement> = Vec::with_capacity(count);
        let on_change = self.on_change.clone();

        for ix in 0..count {
            let dot_id = ElementId::NamedChild(
                Box::new(root_id.clone()),
                SharedString::from(format!("dot-{ix}")),
            );
            let current = ix == value;
            let opacity = state
                .read(cx)
                .hover
                .get(ix)
                .map_or(DOT_OPACITY, |fade| fade.value_at(at));
            let dot = div()
                .size(px(DOT_DIAMETER))
                .rounded_full()
                .bg(c.muted)
                .opacity(opacity)
                .into_any_element();

            let mut button = div()
                .id(dot_id.clone())
                .relative()
                .flex_none()
                .w(px(DOT_SIZE))
                .h(px(DOT_SIZE))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .when(interactive, |d| d.cursor_pointer())
                .child(dot);

            let handle = if focusable {
                let handle = focus::handle(window, cx, &dot_id);
                handle.clone().tab_stop(current);
                handles.push(handle.clone());
                Some(handle)
            } else {
                None
            };

            if interactive {
                let hover_state = state.clone();
                button = button.on_hover(move |inside, window, cx| {
                    let changed = hover_state.update(cx, |st, _| {
                        let next = if *inside {
                            Some(ix)
                        } else if st.hovered == Some(ix) {
                            None
                        } else {
                            st.hovered
                        };
                        let changed = st.hovered != next;
                        st.hovered = next;
                        changed
                    });
                    if changed {
                        window.refresh();
                    }
                });
                let this_value = value;
                let cb = on_change.clone();
                let click_handle = handle.clone();
                button = button.on_click(move |_, window, cx| {
                    if let Some(handle) = &click_handle {
                        window.focus(handle);
                    }
                    if ix != this_value
                        && let Some(cb) = &cb
                    {
                        cb(ix, window, cx);
                    }
                });
            }

            let press = Press::new(window, cx, &dot_id, interactive);
            dots.push(press.finish(
                button,
                ButtonRoot {
                    id: &dot_id,
                    focus: handle,
                    ring_radius: Radius::FULL,
                    ring_color: ring,
                },
                window,
            ));
        }

        if interactive && focusable && count > 1 {
            let cb = on_change.clone();
            let targets = handles.clone();
            let mut root = div();
            root = root.on_key_down(move |ev: &gpui::KeyDownEvent, window, cx| {
                let m = ev.keystroke.modifiers;
                if m.control || m.alt || m.platform || m.function {
                    return;
                }
                if let Some(next) = key_target(ev.keystroke.key.as_str(), value, count) {
                    cx.stop_propagation();
                    if next != value {
                        window.focus(&targets[next]);
                        if let Some(cb) = &cb {
                            cb(next, window, cx);
                        }
                    }
                }
            });
            return mark(
                root.id(self.id)
                    .flex()
                    .items_center()
                    .when(self.disabled, |d| d.opacity(0.4))
                    .child(rail(count, pose, c.surface_2, c.text, dots)),
                BoxKind::Widget,
                "page-dots",
                false,
            );
        }

        let mut root = div().id(self.id).flex().items_center();
        if self.disabled {
            root = root.opacity(0.4);
        }
        mark(
            root.child(rail(count, pose, c.surface_2, c.text, dots)),
            BoxKind::Widget,
            "page-dots",
            false,
        )
    }
}

fn rail(
    count: usize,
    pose: BlobPose,
    surface: Rgba,
    blob: Rgba,
    dots: Vec<gpui::AnyElement>,
) -> impl IntoElement {
    let width = DOT_SIZE * count as f32;
    div()
        .relative()
        .flex()
        .items_center()
        .w(px(width))
        .h(px(DOT_SIZE))
        .rounded_full()
        .bg(surface)
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .left(px(pose.left))
                .top(px(pose.top()))
                .w(px(pose.width))
                .h(px(pose.height()))
                .rounded_full()
                .bg(blob),
        )
        .children(dots)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{click_id, open_window, press};

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn pill_geometry_matches_the_web() {
        assert_eq!(DOT_SIZE, 44.0);
        assert_eq!(BLOB_WIDTH, 24.0);
        assert_eq!(BLOB_HEIGHT, 8.0);
        assert_eq!(BLOB_TOP, 18.0);
        assert_eq!(blob_left(0), 10.0);
        assert_eq!(blob_left(1), 54.0);
        assert_eq!(blob_left(3), 142.0);
        assert_eq!(
            (STRETCH_DURATION, TAIL_DURATION, TAIL_DELAY),
            (MS(180), MS(480), MS(130)),
            "engine.ts:78-79"
        );
        assert_eq!(STRETCH_SCALE_Y, 0.68);
    }

    #[test]
    fn stretch_then_tail_reaches_the_target_in_610ms() {
        let _r = reduced_motion_override(false);
        let t0 = motion::now();
        let anim = BlobAnim {
            start: t0,
            from_left: blob_left(0),
            from_width: BLOB_WIDTH,
            from_scale_y: 1.0,
            end_left: blob_left(3),
        };
        let start = anim.pose_at(t0);
        assert_eq!(start.left, 10.0);
        assert_eq!(start.width, 24.0);
        assert_eq!(start.scale_y, 1.0);

        // 90 ms: the leading (left) edge stays, the trailing edge stretches right and the pill
        // squashes. The first tween targets `min(from, to)`, like `engine.ts:78`.
        let mid = anim.pose_at(t0 + MS(90));
        assert_eq!(mid.left, 10.0);
        assert!(mid.width > 24.0);
        assert!(mid.scale_y < 1.0 && mid.scale_y > STRETCH_SCALE_Y);

        // At 130 ms the tail starts from the stretched pose (the first tween has squashed, but
        // `engine.ts:79` overlaps the tail 50 ms before the 180 ms stretch ends).
        let tail_start = anim.pose_at(t0 + TAIL_DELAY);
        assert!(tail_start.width > 24.0);
        assert!(tail_start.scale_y < 1.0 && tail_start.scale_y >= STRETCH_SCALE_Y);

        // 610 ms: tail arrived, resting width and height again.
        let end = anim.pose_at(t0 + TAIL_DELAY + TAIL_DURATION);
        assert!((end.left - blob_left(3)).abs() < 1e-3, "{end:?}");
        assert!((end.width - BLOB_WIDTH).abs() < 1e-3);
        assert!((end.scale_y - 1.0).abs() < 1e-3);
        assert!(!anim.running_at(t0 + TAIL_DELAY + TAIL_DURATION));
        assert!(anim.running_at(t0 + MS(300)));
    }

    #[test]
    fn backwards_and_retarget_are_continuous() {
        let _r = reduced_motion_override(false);
        let t0 = motion::now();
        let anim = BlobAnim {
            start: t0,
            from_left: blob_left(4),
            from_width: BLOB_WIDTH,
            from_scale_y: 1.0,
            end_left: blob_left(1),
        };
        let start = anim.pose_at(t0);
        assert_eq!(start.left, blob_left(4));
        // The leading (left) edge moves immediately toward the smaller target.
        let a = anim.pose_at(t0 + MS(40));
        assert!(a.left < blob_left(4) && a.left > blob_left(1));
        assert!(a.width > BLOB_WIDTH);

        // A retarget reads the pill painted now as its starting pose (no jump).
        let now_pose = anim.pose_at(t0 + MS(200));
        let next = BlobAnim {
            start: t0 + MS(200),
            from_left: now_pose.left,
            from_width: now_pose.width,
            from_scale_y: now_pose.scale_y,
            end_left: blob_left(2),
        };
        assert_eq!(next.pose_at(t0 + MS(200)), now_pose);
    }

    #[test]
    fn keyboard_moves_with_wrapping_and_extremes() {
        assert_eq!(key_target("left", 0, 4), Some(3));
        assert_eq!(key_target("right", 3, 4), Some(0));
        assert_eq!(key_target("right", 1, 4), Some(2));
        assert_eq!(key_target("home", 2, 4), Some(0));
        assert_eq!(key_target("end", 1, 4), Some(3));
        assert_eq!(key_target("enter", 1, 4), None);
    }

    struct Host {
        theme: Theme,
        value: usize,
        count: usize,
        disabled: bool,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let entity = cx.entity();
            PageDots::new("dots-main", &self.theme, self.count, self.value)
                .disabled(self.disabled)
                .on_change(move |index, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.value = index;
                        cx.notify();
                    });
                })
        }
    }

    fn open(
        cx: &mut TestAppContext,
        value: usize,
    ) -> (gpui::Entity<Host>, &mut gpui::VisualTestContext) {
        open_window(cx, move |_, _| Host {
            theme: Theme::dark(),
            value,
            count: 4,
            disabled: false,
        })
    }

    #[gpui::test]
    fn click_and_keyboard_change_the_page_and_settle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open(cx, 0);
        assert_idle(vcx);

        // Click page 3 (dot index 2).
        click_id(vcx, "dots-main-dot-2");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 2);
        settle(vcx);
        assert_idle(vcx);
        assert_eq!(view.read_with(vcx, |h, _| h.value), 2);

        // Keyboard: the current dot is a tab stop; End goes to the last, then → wraps to 0.
        press(vcx, "end");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 3);
        press(vcx, "right");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 0);
        press(vcx, "left");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 3);
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_places_the_pill_without_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = open(cx, 0);
        let probe = FrameProbe::start();
        render_frame(vcx);
        probe.assert_none("reduced motion");
        click_id(vcx, "dots-main-dot-3");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 3);
        let probe = FrameProbe::start();
        render_frame(vcx);
        probe.assert_none("reduced navigation");
        assert_idle(vcx);
    }
}
