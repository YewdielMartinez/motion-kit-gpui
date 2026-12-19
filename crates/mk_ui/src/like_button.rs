//! `LikeButton`: a heart and a count on a tonal pill, the web `components/like-button`
//! (`engine.ts`, `like-button.css`, demo `apps/playground/src/demos/like-button`).
//!
//! - Pill (`like-button.css:7-27`): `min-height 2.75rem` (44 px), `padding: 0 1rem 0 .8rem`
//!   (right 16, left 12.8), `gap .45rem` (7.2), radius 64 px, `surface_3` fill, `text` label in DM
//!   Sans 500 with tabular digits. Hover: `surface_4` and the inline padding opens to
//!   `.95rem / 1.15rem` (15.2 / 18.4) in 400 ms `cubic-bezier(.38,.49,0,2)` (`:24-32`); the
//!   background fades in 200 ms CSS `ease`. Liked: `color-mix(in srgb, #f43f5e 14%, surface_3)`
//!   (`:34-36`). Focus outline 2 px `accent`, offset 3 (`:38-41`).
//! - Heart (`:49-74`): a 24 x 24 SVG, outline `currentColor` 1.8 px, fill `#f43f5e`; the fill is
//!   hidden at rest when not liked (`:68-70`) and the outline turns `#f43f5e` when liked
//!   (`:72-74`).
//! - Motion (`engine.ts:102-128`): liking starts squeezing the icon to `.7` in 0.12 s `power2.in`,
//!   the fill grows from its centre `(12, 14.1)` in 0.3 s `EASE.pop` starting 50 ms in, and the
//!   spring (placed at `'<'`, also 50 ms in, later in the timeline so it wins) takes the icon from
//!   the scale it caught there (~.98) back to 1 in 0.9 s `ELASTIC` (`elastic.out(1,.45)`, [`ELASTIC_WEB`], **not** the CSS
//!   token), a burst of 7 pairs flies 30 px in `#f43f5e` / `#fb923c` and the count
//!   rolls 0.4 s (`rollDigits`). Unliking empties the fill in 0.25 s `power2.in` while the icon
//!   settles from `.85` in 0.5 s `EASE.click`. Reduced motion jumps to the final state, no burst.
//! - Count: `numberFormat` with compact notation above 10 000 (`engine.ts:49`; `README.md:11`).
//!
//! The like state and the count are **host-owned**, like the React wrapper's controlled mode: the
//! widget receives [`LikeButton::liked`] and [`LikeButton::count`] and reports the next pair from
//! [`LikeButton::on_change`] on activation (pointer, `Enter` or `Space`).
//!
//! ```ignore
//! LikeButton::new("like", &theme)
//!     .liked(liked)
//!     .count(count)
//!     .on_change(move |liked, count, _, cx| this.update(cx, |s, cx| {
//!         s.liked = liked;
//!         s.count = count;
//!         cx.notify();
//!     }))
//! ```

use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ClickEvent, ElementId, FontWeight, Hsla, IntoElement, PathBuilder, Pixels,
    RenderOnce, Rgba, SharedString, Stateful, Window, canvas, div, point, prelude::*, px,
};
use mk_theme::motion::{CubicBezier, Ease, ease, gsap};
use mk_theme::{Theme, rgb};

use crate::badge_pop;
use crate::focus::{self, FocusNext, FocusPrev};
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{self, Burst, ELASTIC_WEB, RollAlign, RollDirection, RollingText, Tween, lerp};

/// Pill height, `min-height: 2.75rem` (`like-button.css:14`).
pub const LIKE_HEIGHT: f32 = 44.0;
/// Resting left padding, `.8rem` (`like-button.css:15`).
pub const LIKE_PAD_LEFT: f32 = 12.8;
/// Resting right padding, `1rem` (`like-button.css:15`).
pub const LIKE_PAD_RIGHT: f32 = 16.0;
/// Hover left padding, `.95rem` (`like-button.css:31`).
pub const LIKE_PAD_LEFT_HOVER: f32 = 15.2;
/// Hover right padding, `1.15rem` (`like-button.css:31`).
pub const LIKE_PAD_RIGHT_HOVER: f32 = 18.4;
/// Gap between the heart and the count, `.45rem` (`like-button.css:13`).
pub const LIKE_GAP: f32 = 7.2;
/// Pill radius, `64px` (`like-button.css:17`).
pub const LIKE_RADIUS: f32 = 64.0;
/// Label size, the inherited UI body (the web uses `font: inherit`).
pub const LIKE_TEXT_SIZE: f32 = 14.0;
/// Heart box, `1.5rem` (`like-button.css:50-52`).
pub const LIKE_ICON_SIZE: f32 = 24.0;
/// Heart outline width, `stroke-width: 1.8` (`like-button.css:58`).
pub const LIKE_STROKE: f32 = 1.8;
/// The like colour, `--mk-like-color` (`like-button.css:8`).
pub const LIKE_COLOR_HEX: u32 = 0xF43F5E;
/// The particle accent, `--mk-like-color-2` (`like-button.css:9`).
pub const LIKE_COLOR_2_HEX: u32 = 0xFB923C;
/// Share of the like colour in the pressed fill, `14%` (`like-button.css:35`).
pub const LIKE_TINT: f32 = 0.14;
/// Background fade, `background-color 0.2s ease` (`like-button.css:24-26`).
pub const LIKE_BG_DURATION: Duration = Duration::from_millis(200);
/// Hover padding glide, `padding 400ms cubic-bezier(.38,.49,0,2)` (`like-button.css:25-26`).
pub const LIKE_PAD_DURATION: Duration = Duration::from_millis(400);
/// Icon squeeze, `scale: .7, duration: .12` (`engine.ts:115`).
pub const LIKE_SQUEEZE: Duration = Duration::from_millis(120);
/// Delay before the fill grows, `'<0.05'` (`engine.ts:116`).
pub const LIKE_SPRING_DELAY: Duration = Duration::from_millis(50);
/// Fill pop, `duration: .3` (`engine.ts:116`).
pub const LIKE_FILL: Duration = Duration::from_millis(300);
/// Icon elastic spring, `duration: .9` (`engine.ts:117`).
pub const LIKE_ELASTIC: Duration = Duration::from_millis(900);
/// Fill empties, `duration: .25` (`engine.ts:124`).
pub const LIKE_UNFILL: Duration = Duration::from_millis(250);
/// Icon settles after unliking, `duration: .5` (`engine.ts:125`).
pub const LIKE_UNSETTLE: Duration = Duration::from_millis(500);
/// Count roll, `rollDigits(..., 0.4)` (`engine.ts:103`).
pub const LIKE_ROLL: Duration = Duration::from_millis(400);
/// Burst pairs, `burst(heart, { count: 7 })` (`engine.ts:119`).
pub const LIKE_BURST_COUNT: usize = 7;
/// Burst reach, `distance: 30` (`engine.ts:119`).
pub const LIKE_BURST_DISTANCE: f32 = 30.0;
/// The like fill / outline colour (`--mk-like-color`).
pub const LIKE_COLOR: Rgba = rgb(LIKE_COLOR_HEX);
/// The trailing particle colour (`--mk-like-color-2`).
pub const LIKE_COLOR_2: Rgba = rgb(LIKE_COLOR_2_HEX);

/// CSS `ease`, the timing of `background-color 0.2s ease` (`like-button.css:24-26`).
const CSS_EASE: Ease = Ease::Cubic(CubicBezier::new(0.25, 0.1, 0.25, 1.0));
/// The padding glide's `cubic-bezier(.38,.49,0,2)` (`like-button.css:25-26`), not `WIPE` (its
/// second `y` is 1, not 2).
const PAD_EASE: Ease = Ease::Cubic(CubicBezier::new(0.38, 0.49, 0.0, 2.0));

/// Total like animation (50 ms delay + elastic), used to stop asking for frames.
pub const LIKE_TOTAL: Duration = Duration::from_millis(950);

type ChangeFn = Box<dyn Fn(bool, usize, &mut Window, &mut App) + 'static>;

/// The heart's animation at an instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LikePose {
    /// Scale of the icon (outline and fill).
    pub icon_scale: f32,
    /// Scale of the fill around its centre `(12, 14.1)`.
    pub fill_scale: f32,
    /// Whether more frames are needed.
    pub running: bool,
}

impl LikePose {
    /// The resting pose: full icon, fill shown only when liked.
    pub const fn rest(liked: bool) -> Self {
        Self {
            icon_scale: 1.0,
            fill_scale: if liked { 1.0 } else { 0.0 },
            running: false,
        }
    }
}

/// The heart pose at `at` for a like (or unlike) that started at `start` (`engine.ts:111-127`).
/// No start, a finished animation or reduced motion give [`LikePose::rest`].
pub fn like_pose_at(start: Option<Instant>, liked: bool, at: Instant) -> LikePose {
    let Some(start) = start else {
        return LikePose::rest(liked);
    };
    if motion::reduced_motion() {
        return LikePose::rest(liked);
    }
    let elapsed = at.saturating_duration_since(start);
    if elapsed >= LIKE_TOTAL {
        return LikePose::rest(liked);
    }
    let t = elapsed.as_secs_f32();
    let squeeze = |t: f32| 1.0 - 0.3 * gsap::POWER2_IN.solve((t / 0.12).clamp(0.0, 1.0));
    if liked {
        let delay = LIKE_SPRING_DELAY.as_secs_f32();
        let fill = if t < delay {
            0.0
        } else {
            ease::POP.solve(((t - delay) / LIKE_FILL.as_secs_f32()).clamp(0.0, 1.0))
        };
        // The spring sits at `'<'` of the fill (`engine.ts:117`), so it starts 50 ms in and, being
        // later in the timeline, overrides the squeeze from the scale it caught there.
        let icon = if t < delay {
            squeeze(t)
        } else {
            let from = squeeze(delay);
            let e = ELASTIC_WEB.solve(((t - delay) / LIKE_ELASTIC.as_secs_f32()).clamp(0.0, 1.0));
            from + (1.0 - from) * e
        };
        LikePose {
            icon_scale: icon,
            fill_scale: fill.max(0.0),
            running: true,
        }
    } else {
        let fill: f32 =
            1.0 - gsap::POWER2_IN.solve((t / LIKE_UNFILL.as_secs_f32()).clamp(0.0, 1.0));
        let icon =
            0.85 + 0.15 * ease::CLICK.solve((t / LIKE_UNSETTLE.as_secs_f32()).clamp(0.0, 1.0));
        LikePose {
            icon_scale: icon,
            fill_scale: fill.max(0.0),
            running: elapsed < LIKE_UNSETTLE,
        }
    }
}

/// The count text: grouped below 10 000 and compact above (`engine.ts:49`, `README.md:11`).
pub fn format_like_count(count: usize) -> SharedString {
    if count < 10_000 {
        return motion::NumberFormat::EN.format(count as f64).into();
    }
    let compact = |value: f64, unit: &str| {
        let rounded = if value >= 10.0 {
            value.round()
        } else {
            (value * 10.0).round() / 10.0
        };
        let text = if rounded.fract().abs() < f64::EPSILON {
            format!("{rounded:.0}")
        } else {
            format!("{rounded:.1}")
        };
        SharedString::from(format!("{text}{unit}"))
    };
    if count >= 1_000_000 {
        compact(count as f64 / 1_000_000.0, "M")
    } else {
        compact(count as f64 / 1_000.0, "K")
    }
}

/// The count after an activation: `count + 1` when liking, `count - 1` (floored at 0) when not.
pub fn next_like_count(count: usize, liked: bool) -> usize {
    if liked {
        count.saturating_add(1)
    } else {
        count.saturating_sub(1)
    }
}

/// Per-button state kept across frames.
struct LikeState {
    liked: bool,
    count: usize,
    started_at: Option<Instant>,
    burst_at: Option<Instant>,
    hover: bool,
    rolling: RollingText,
    liked_mix: Tween<f32>,
    hover_mix: Tween<f32>,
    pad_left: Tween<f32>,
    pad_right: Tween<f32>,
}

fn new_roller(theme: &Theme, text: &str, color: Rgba) -> RollingText {
    let mut r = badge_pop::roller(
        text,
        theme.typography.ui_family,
        LIKE_TEXT_SIZE,
        18.0,
        FontWeight::MEDIUM,
        color.into(),
        LIKE_ROLL,
    )
    .align(RollAlign::Right);
    r.jump_to(text);
    r
}

/// A heart and a count on a tonal pill. See the [module docs](self).
#[derive(IntoElement)]
pub struct LikeButton {
    id: ElementId,
    theme: Theme,
    liked: bool,
    count: usize,
    hide_count: bool,
    disabled: bool,
    focusable: bool,
    on_change: Option<ChangeFn>,
}

impl LikeButton {
    /// A resting like button with no likes.
    pub fn new(id: impl Into<ElementId>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            liked: false,
            count: 0,
            hide_count: false,
            disabled: false,
            focusable: true,
            on_change: None,
        }
    }

    /// Whether the heart is filled (host-owned).
    #[must_use]
    pub fn liked(mut self, liked: bool) -> Self {
        self.liked = liked;
        self
    }

    /// The visible count (host-owned).
    #[must_use]
    pub fn count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }

    /// Hides the count (`hideCount`, `engine.ts:21`).
    #[must_use]
    pub fn hide_count(mut self, hide: bool) -> Self {
        self.hide_count = hide;
        self
    }

    /// Dimmed to 0.38 and inert (the web like button has no disabled state; this is the kit rule).
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus (tab stop and ring); on by default.
    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Called with the next `(liked, count)` on a pointer click, `Enter` or `Space`.
    #[must_use]
    pub fn on_change(mut self, f: impl Fn(bool, usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Box::new(f));
        self
    }
}

/// The SVG heart path's points, transformed by the icon scale (around the 12, 12 box centre) and
/// the fill scale (around `12, 14.1`), then mapped into the canvas.
fn heart_canvas(
    bounds: Bounds<Pixels>,
    icon: f32,
    fill: f32,
) -> (impl Fn(f32, f32) -> gpui::Point<Pixels>, f32) {
    let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let box_scale = (bw.min(bh) / 24.0).max(f32::EPSILON);
    let ox = f32::from(bounds.origin.x) + (bw - 24.0 * box_scale) * 0.5;
    let oy = f32::from(bounds.origin.y) + (bh - 24.0 * box_scale) * 0.5;
    let map = move |x: f32, y: f32| {
        let (cx, cy) = (12.0, 12.0);
        let mut px_ = cx + (x - cx) * icon;
        let mut py_ = cy + (y - cy) * icon;
        let (fx, fy) = (12.0, 14.1);
        px_ = fx + (px_ - fx) * fill;
        py_ = fy + (py_ - fy) * fill;
        point(px(ox + px_ * box_scale), px(oy + py_ * box_scale))
    };
    (map, box_scale)
}

/// Paints the web heart (`engine.ts:40`) with its outline and, when `fill` scale is not zero, the
/// fill. Both use the same path, like the two SVG `<path>`s.
fn build_heart(
    bounds: Bounds<Pixels>,
    icon: f32,
    fill: f32,
    fill_style: bool,
) -> Option<gpui::Path<Pixels>> {
    let (map, box_scale) = heart_canvas(bounds, icon, fill);
    let mut b = if fill_style {
        PathBuilder::fill()
    } else {
        PathBuilder::stroke(px(LIKE_STROKE * box_scale * icon))
    };
    b.move_to(map(12.0, 20.5));
    b.cubic_bezier_to(map(4.5, 10.4), map(12.0, 20.5), map(4.5, 15.9));
    let r = px(4.4 * box_scale * icon * fill);
    b.arc_to(point(r, r), px(0.0), false, true, map(12.0, 7.6));
    b.arc_to(point(r, r), px(0.0), false, true, map(19.5, 10.4));
    b.cubic_bezier_to(map(12.0, 20.5), map(19.5, 15.9), map(12.0, 20.5));
    b.close();
    b.build().ok()
}

#[derive(IntoElement)]
struct HeartShape {
    icon_scale: f32,
    fill_scale: f32,
    stroke: Hsla,
}

impl RenderOnce for HeartShape {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                if let Some(path) = build_heart(bounds, self.icon_scale, 1.0, false) {
                    window.paint_path(path, self.stroke);
                }
                if self.fill_scale > 0.001
                    && let Some(path) = build_heart(bounds, self.icon_scale, self.fill_scale, true)
                {
                    window.paint_path(path, LIKE_COLOR);
                }
            },
        )
        .absolute()
        .size_full()
    }
}

impl RenderOnce for LikeButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let enabled = !self.disabled;
        let id = self.id.clone();
        let text = format_like_count(self.count);
        let at = motion::now();

        let state = window.use_keyed_state(
            ElementId::NamedChild(Box::new(id.clone()), "like-button-state".into()),
            cx,
            |_, _| LikeState {
                liked: self.liked,
                count: self.count,
                started_at: None,
                burst_at: None,
                hover: false,
                rolling: new_roller(&self.theme, text.as_ref(), c.text),
                liked_mix: Tween::new(if self.liked { 1.0 } else { 0.0 }),
                hover_mix: Tween::new(0.0),
                pad_left: Tween::new(LIKE_PAD_LEFT),
                pad_right: Tween::new(LIKE_PAD_RIGHT),
            },
        );

        let (pose, rolling_el, liked_mix, hover_mix, pad_left, pad_right, burst_at) =
            state.update(cx, |st, _| {
                if st.liked != self.liked {
                    st.liked = self.liked;
                    st.started_at = Some(at);
                    st.burst_at = (self.liked && !motion::reduced_motion()).then_some(at);
                    st.liked_mix.to(
                        if self.liked { 1.0 } else { 0.0 },
                        LIKE_BG_DURATION,
                        CSS_EASE,
                    );
                }
                if st.count != self.count {
                    let dir = if self.count >= st.count {
                        RollDirection::Up
                    } else {
                        RollDirection::Down
                    };
                    st.count = self.count;
                    st.rolling.set_with(text.as_ref(), dir);
                }
                if !st.rolling.is_rolling_at(at) && st.rolling.text() != text.as_ref() {
                    st.rolling.jump_to(text.as_ref());
                }
                let left = if st.hover {
                    LIKE_PAD_LEFT_HOVER
                } else {
                    LIKE_PAD_LEFT
                };
                let right = if st.hover {
                    LIKE_PAD_RIGHT_HOVER
                } else {
                    LIKE_PAD_RIGHT
                };
                st.pad_left.to(left, LIKE_PAD_DURATION, PAD_EASE);
                st.pad_right.to(right, LIKE_PAD_DURATION, PAD_EASE);
                let pose = like_pose_at(st.started_at, st.liked, at);
                if !pose.running {
                    st.started_at = None;
                }
                let rolling_el = st
                    .rolling
                    .is_rolling_at(at)
                    .then(|| st.rolling.element(window));
                (
                    pose,
                    rolling_el,
                    st.liked_mix.tick(window),
                    st.hover_mix.tick(window),
                    st.pad_left.tick(window),
                    st.pad_right.tick(window),
                    st.burst_at,
                )
            });
        if pose.running {
            motion::request_frame(window);
        }

        let hover_bg = lerp(c.surface_3, c.surface_4, hover_mix);
        let tint = lerp(c.surface_3, LIKE_COLOR, LIKE_TINT);
        let bg = lerp(hover_bg, tint, liked_mix);
        let stroke = if self.liked {
            LIKE_COLOR.into()
        } else {
            c.text.into()
        };

        let filler = match rolling_el {
            Some(el) => el.into_any_element(),
            None => div()
                .font_family(ty.ui_family)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(LIKE_TEXT_SIZE))
                .line_height(px(18.0))
                .text_color(c.text)
                .whitespace_nowrap()
                .child(text.clone())
                .into_any_element(),
        };

        let heart = div()
            .relative()
            .flex_none()
            .size(px(LIKE_ICON_SIZE))
            .child(HeartShape {
                icon_scale: pose.icon_scale,
                fill_scale: pose.fill_scale,
                stroke,
            })
            .child(
                Burst::new(LIKE_COLOR)
                    .count(LIKE_BURST_COUNT)
                    .distance(px(LIKE_BURST_DISTANCE))
                    .colors([LIKE_COLOR, LIKE_COLOR_2])
                    .started(burst_at),
            );

        let hover_state = state.clone();
        let mut el = div()
            .id(id.clone())
            .relative()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(LIKE_GAP))
            .pl(px(pad_left))
            .pr(px(pad_right))
            .min_h(px(LIKE_HEIGHT))
            .rounded(px(LIKE_RADIUS))
            .bg(bg)
            .text_color(c.text)
            .font_family(ty.ui_family)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(LIKE_TEXT_SIZE))
            .whitespace_nowrap()
            .when(self.disabled, |d| {
                d.opacity(crate::DISABLED_OPACITY).cursor_not_allowed()
            })
            .when(enabled, |d| {
                d.cursor_pointer().on_hover(move |hovered, window, cx| {
                    let hovered = *hovered;
                    hover_state.update(cx, |s, _| {
                        s.hover = hovered;
                        s.hover_mix
                            .to(if hovered { 1.0 } else { 0.0 }, LIKE_BG_DURATION, CSS_EASE);
                    });
                    window.refresh();
                })
            })
            .child(heart)
            .when(!self.hide_count, |d| {
                d.child(
                    div()
                        .min_w(px(LIKE_TEXT_SIZE * 0.6))
                        .flex_none()
                        .child(filler),
                )
            });

        el = mark(el, BoxKind::Widget, text.to_string(), false);

        if enabled {
            let on_change = self.on_change;
            let (liked, count) = (self.liked, self.count);
            el = el.on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let next = !liked;
                let next_count = next_like_count(count, next);
                if let Some(f) = &on_change {
                    f(next, next_count, window, cx);
                }
            });
        }

        let focus_handle = (enabled && self.focusable).then(|| focus::handle(window, cx, &id));
        // `outline-offset: 3px` (`like-button.css:40`): `focus::wire` without a handle only adds
        // the debug selector; the ring is placed 3 px outside the pill here.
        let mut el: Stateful<gpui::Div> =
            focus::wire(el, None, &id, LIKE_RADIUS, self.theme.focus_ring());
        if let Some(handle) = focus_handle {
            let ring = focus::ring_element(
                handle.clone(),
                id.to_string(),
                LIKE_RADIUS,
                self.theme.focus_ring(),
            );
            el = el
                .track_focus(&handle)
                .on_action(|_: &FocusNext, window, _| window.focus_next())
                .on_action(|_: &FocusPrev, window, _| window.focus_prev())
                .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                    window.prevent_default()
                })
                .child(
                    div()
                        .absolute()
                        .top(px(-3.0))
                        .left(px(-3.0))
                        .right(px(-3.0))
                        .bottom(px(-3.0))
                        .child(ring),
                );
        }
        el
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext, div, px};

    use super::*;
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{click_id, open_window, press};

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn web_measures_are_the_css_ones() {
        assert_eq!(LIKE_HEIGHT, 2.75 * 16.0);
        assert!((LIKE_PAD_LEFT - 0.8 * 16.0).abs() < 1e-4);
        assert_eq!(LIKE_PAD_RIGHT, 16.0);
        assert!((LIKE_PAD_LEFT_HOVER - 0.95 * 16.0).abs() < 1e-4);
        assert!((LIKE_PAD_RIGHT_HOVER - 1.15 * 16.0).abs() < 1e-4);
        assert!((LIKE_GAP - 0.45 * 16.0).abs() < 1e-4);
        assert_eq!(
            (LIKE_RADIUS, LIKE_ICON_SIZE, LIKE_STROKE),
            (64.0, 24.0, 1.8)
        );
        assert_eq!((LIKE_COLOR_HEX, LIKE_COLOR_2_HEX), (0xF43F5E, 0xFB923C));
        assert!((LIKE_TINT - 0.14).abs() < 1e-6);
        assert_eq!((LIKE_SQUEEZE, LIKE_SPRING_DELAY), (ms(120), ms(50)));
        assert_eq!((LIKE_FILL, LIKE_ELASTIC), (ms(300), ms(900)));
        assert_eq!((LIKE_UNFILL, LIKE_UNSETTLE), (ms(250), ms(500)));
        assert_eq!(LIKE_ROLL, ms(400));
        assert_eq!((LIKE_BURST_COUNT, LIKE_BURST_DISTANCE), (7, 30.0));
        assert_eq!(LIKE_BG_DURATION, ms(200));
        assert_eq!(LIKE_PAD_DURATION, ms(400));
    }

    #[test]
    fn count_groups_and_compacts_like_number_format() {
        assert_eq!(format_like_count(0).as_ref(), "0");
        assert_eq!(format_like_count(1204).as_ref(), "1,204");
        assert_eq!(format_like_count(9999).as_ref(), "9,999");
        assert_eq!(format_like_count(10_000).as_ref(), "10K");
        assert_eq!(format_like_count(12_800).as_ref(), "13K");
        assert_eq!(format_like_count(1_400_000).as_ref(), "1.4M");
    }

    #[test]
    fn count_moves_one_step_floored_at_zero() {
        assert_eq!(next_like_count(3, true), 4);
        assert_eq!(next_like_count(3, false), 2);
        assert_eq!(next_like_count(0, false), 0);
    }

    #[test]
    fn like_pose_squeezes_springs_and_ends() {
        let _r = reduced_motion_override(false);
        let t0 = Instant::now();
        let p0 = like_pose_at(Some(t0), true, t0);
        assert!((p0.icon_scale - 1.0).abs() < 1e-4);
        assert_eq!(p0.fill_scale, 0.0);
        assert!(p0.running);

        // The spring takes over at 50 ms from the squeeze's value there, as GSAP renders it.
        let caught = like_pose_at(Some(t0), true, t0 + LIKE_SPRING_DELAY);
        let expected = 1.0 - 0.3 * (0.05_f32 / 0.12).powi(3);
        assert!((caught.icon_scale - expected).abs() < 1e-3, "{caught:?}");
        // The fill starts 50 ms in and reaches 1.
        assert!(like_pose_at(Some(t0), true, t0 + ms(40)).fill_scale == 0.0);
        assert!((like_pose_at(Some(t0), true, t0 + LIKE_TOTAL).fill_scale - 1.0).abs() < 1e-4);
        assert_eq!(
            like_pose_at(Some(t0), true, t0 + LIKE_TOTAL),
            LikePose::rest(true)
        );

        // The spring overshoots past 1 (the GSAP elastic, not a CSS ease).
        let peak = (0..=95)
            .map(|i| like_pose_at(Some(t0), true, t0 + ms(50 + i * 10)).icon_scale)
            .fold(0.0_f32, f32::max);
        assert!(peak > 1.001, "elastic should overshoot, got {peak}");

        // Unliking empties the fill in 250 ms and settles the icon from .85 in 500 ms.
        let u0 = like_pose_at(Some(t0), false, t0);
        assert_eq!(u0.icon_scale, 0.85);
        assert!((u0.fill_scale - 1.0).abs() < 1e-4);
        assert_eq!(
            like_pose_at(Some(t0), false, t0 + LIKE_UNSETTLE),
            LikePose::rest(false)
        );
    }

    #[test]
    fn reduced_motion_jumps_to_the_final_pose() {
        let _r = reduced_motion_override(true);
        let t0 = Instant::now();
        assert_eq!(like_pose_at(Some(t0), true, t0), LikePose::rest(true));
        assert_eq!(like_pose_at(Some(t0), false, t0), LikePose::rest(false));
    }

    struct Host {
        theme: Theme,
        liked: bool,
        count: usize,
        hide: bool,
        disabled: bool,
        changes: Rc<Cell<u32>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let this = cx.entity();
            let changes = self.changes.clone();
            let btn = LikeButton::new("like-main", &self.theme)
                .liked(self.liked)
                .count(self.count)
                .hide_count(self.hide)
                .disabled(self.disabled)
                .on_change(move |liked, count, _, cx| {
                    changes.set(changes.get() + 1);
                    this.update(cx, |h, cx| {
                        h.liked = liked;
                        h.count = count;
                        cx.notify();
                    });
                });
            div().w(px(320.0)).p(px(16.0)).child(btn)
        }
    }

    fn host(changes: Rc<Cell<u32>>) -> Host {
        Host {
            theme: Theme::dark(),
            liked: false,
            count: 128,
            hide: false,
            disabled: false,
            changes,
        }
    }

    #[gpui::test]
    fn click_and_keyboard_toggle_and_roll_the_count(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let changes = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, move |_, _| host(changes));
        assert_idle(vcx);

        click_id(vcx, "like-main");
        assert_eq!(view.read_with(vcx, |h, _| (h.liked, h.count)), (true, 129));
        // The heart springs, the fill pops and the count rolls: frames while it runs.
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);
        settle(vcx);
        assert_idle(vcx);

        // Enter toggles back (the count rolls down).
        press(vcx, "tab enter");
        assert_eq!(view.read_with(vcx, |h, _| (h.liked, h.count)), (false, 128));
        settle(vcx);
        assert_idle(vcx);

        // Space likes again.
        press(vcx, "space");
        assert_eq!(view.read_with(vcx, |h, _| (h.liked, h.count)), (true, 129));
        settle(vcx);
        assert_idle(vcx);
        assert_eq!(view.read_with(vcx, |h, _| h.changes.get()), 3);
    }

    #[gpui::test]
    fn disabled_like_button_ignores_click_and_keyboard(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let changes = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, move |_, _| Host {
            disabled: true,
            ..host(changes)
        });
        click_id(vcx, "like-main");
        press(vcx, "tab enter space");
        assert_eq!(view.read_with(vcx, |h, _| (h.liked, h.count)), (false, 128));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_requests_zero_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let changes = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, move |_, _| host(changes));
        assert_idle(vcx);
        let probe = FrameProbe::start();
        click_id(vcx, "like-main");
        probe.assert_none("LikeButton under reduced motion");
        assert_eq!(view.read_with(vcx, |h, _| (h.liked, h.count)), (true, 129));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn hide_count_keeps_the_same_activation(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let changes = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, move |_, _| Host {
            hide: true,
            ..host(changes)
        });
        click_id(vcx, "like-main");
        assert_eq!(view.read_with(vcx, |h, _| (h.liked, h.count)), (true, 129));
        settle(vcx);
        assert_idle(vcx);
    }
}
