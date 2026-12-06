//! Notification bell button with damped pendulum swing, concentric ripples, unread badge, and
//! optional inverse-glass message bubble.
//!
//! Web parity (`notification-bell.css` / `engine.ts`, `docs/teoria-de-diseno.md` §9.2):
//! - `36 × 36 px` circular button (`rounded_full`, `c.surface_3` fill, Material hover/press
//!   [`state_layer`], [`press_squash`], [`focus::wire`] keyboard focus ring, `Enter`/`Space`
//!   activation).
//! - On [`NotificationBell::ring_at`], [`Icon::Bell`] swings over [`BELL_RING_DURATION`] (`900 ms`)
//!   with `θ(t) = 14° · e^(-4t) · sin(6πt)` via `Transformation::rotate`, two staggered concentric
//!   waves expand on a `canvas`, the unread badge pops, and an optional message bubble enters with
//!   `Enter::Soft`.
//! - Zero frames at rest (`assert_idle`) and instant final state under [`motion::reduced_motion`].
//!
//! ```
//! use std::time::Instant;
//! use mk_theme::Theme;
//! use mk_ui::notification_bell::{
//!     BELL_RING_DURATION, NotificationBell, bell_angle_radians_at, bell_ripple_at,
//! };
//!
//! let theme = Theme::dark();
//! let bell = NotificationBell::new("alerts", &theme)
//!     .count(3)
//!     .message("Nueva alerta")
//!     .ring_at(None);
//!
//! let t0 = Instant::now();
//! assert_eq!(bell_angle_radians_at(None, t0), 0.0);
//! assert!(bell_ripple_at(None, t0).is_none());
//! # let _ = (bell, BELL_RING_DURATION);
//! ```

use std::f32::consts::PI;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, BorderStyle, Bounds, ClickEvent, Corners, Edges, ElementId, FontWeight,
    IntoElement, Pixels, RenderOnce, Rgba, SharedString, Transformation, Window, canvas, div,
    prelude::*, px, radians, size, transparent_black,
};
use mk_icons::{Icon, icon};
use mk_theme::palette::GLASS_INVERSE_ALPHA;
use mk_theme::{Theme, rgb};

use crate::button::{ClickFn, finalize_button, is_squashing, press_state};
use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{
    self, DISABLED_OPACITY, Enter, Interaction, RollAlign, RollingText, elevation,
};
use crate::paint::rgba_bits;
use crate::tooltip::Tooltip;

/// Total duration of the bell swing and concentric ripple animation (`900 ms`).
pub const BELL_RING_DURATION: Duration = Duration::from_millis(900);

const BADGE_POP_DURATION: Duration = Duration::from_millis(800);
const BADGE_ROLL_DURATION: Duration = Duration::from_millis(400);
const WAVE_DURATION: Duration = Duration::from_millis(720);
const WAVE_STAGGER: Duration = Duration::from_millis(180);
const DEFAULT_SIZE: f32 = 36.0;
const BUBBLE_MAX_W: f32 = 240.0;

struct BadgeMotionState {
    last_count: usize,
    last_ring_at: Option<Instant>,
    pop_at: Option<Instant>,
    rolling: RollingText,
    fg_bits: u32,
}

fn format_badge_count(count: usize) -> SharedString {
    if count > 99 {
        SharedString::new_static("99+")
    } else {
        count.to_string().into()
    }
}

/// Returns the damped pendulum swing angle of [`Icon::Bell`] in radians at `at`.
///
/// Formula (`docs/teoria-de-diseno.md` §9.2): `θ(t) = 14° · e^(-4t) · sin(6πt)` for
/// `t = elapsed / 900 ms` in `[0.0, 1.0)`. Returns `0.0` when `ring_at` is `None`,
/// [`motion::reduced_motion()`] is active, or `elapsed >= BELL_RING_DURATION`.
pub fn bell_angle_radians_at(ring_at: Option<Instant>, at: Instant) -> f32 {
    let Some(start) = ring_at else {
        return 0.0;
    };
    if motion::reduced_motion() {
        return 0.0;
    }
    let elapsed = at.saturating_duration_since(start);
    if elapsed >= BELL_RING_DURATION {
        return 0.0;
    }
    let t = elapsed.as_secs_f32() / BELL_RING_DURATION.as_secs_f32();
    let deg = 14.0 * (-4.0 * t).exp() * (6.0 * PI * t).sin();
    deg.to_radians()
}

/// Returns `(scale, opacity)` for the two staggered concentric waves during [`BELL_RING_DURATION`].
///
/// Each wave expands from `0.6 ×` to `1.9 ×` the button diameter while fading from `0.55` to
/// `0.0` (`power2.out`, staggered by `180 ms`). Returns `None` when `ring_at` is `None`,
/// `elapsed >= BELL_RING_DURATION`, or [`motion::reduced_motion()`] is active.
pub fn bell_ripple_at(ring_at: Option<Instant>, at: Instant) -> Option<[(f32, f32); 2]> {
    let start = ring_at?;
    if motion::reduced_motion() {
        return None;
    }
    let elapsed = at.saturating_duration_since(start);
    if elapsed >= BELL_RING_DURATION {
        return None;
    }

    let wave = |index: u32| -> (f32, f32) {
        let delay = WAVE_STAGGER.saturating_mul(index);
        if elapsed < delay {
            return (0.6, 0.0);
        }
        let local = elapsed - delay;
        if local >= WAVE_DURATION {
            return (1.9, 0.0);
        }
        let p = local.as_secs_f32() / WAVE_DURATION.as_secs_f32();
        let u = 1.0 - p;
        let eased = 1.0 - u * u * u;
        (0.6 + 1.3 * eased, 0.55 * (1.0 - eased))
    };

    Some([wave(0), wave(1)])
}

fn is_ringing_at(ring_at: Option<Instant>, at: Instant) -> bool {
    !motion::reduced_motion()
        && ring_at.is_some_and(|start| at.saturating_duration_since(start) < BELL_RING_DURATION)
}

fn badge_pop_offset_at(pop_at: Option<Instant>, at: Instant) -> f32 {
    let Some(start) = pop_at else {
        return 0.0;
    };
    if motion::reduced_motion() {
        return 0.0;
    }
    let elapsed = at.saturating_duration_since(start);
    if elapsed >= BADGE_POP_DURATION {
        return 0.0;
    }
    let p = motion::progress(start, BADGE_POP_DURATION, at);
    let eased = motion::ELASTIC_WEB.solve(p);
    4.0 * (1.0 - eased)
}

fn badge_pop_running_at(pop_at: Option<Instant>, at: Instant) -> bool {
    !motion::reduced_motion()
        && pop_at.is_some_and(|start| at.saturating_duration_since(start) < BADGE_POP_DURATION)
}

fn ripple_canvas(ripples: [(f32, f32); 2], stroke_base: Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let center = bounds.center();
            let base_d = f32::from(bounds.size.width.min(bounds.size.height));
            for (scale, alpha) in ripples {
                if alpha <= 0.001 {
                    continue;
                }
                let d = base_d * scale;
                if d < 1.0 {
                    continue;
                }
                let color = Rgba {
                    a: stroke_base.a * alpha,
                    ..stroke_base
                };
                window.paint_quad(gpui::PaintQuad {
                    bounds: Bounds::centered_at(center, size(px(d), px(d))),
                    corner_radii: Corners::all(px(d * 0.5)),
                    background: transparent_black().into(),
                    border_widths: Edges::all(px(2.0)),
                    border_color: color.into(),
                    border_style: BorderStyle::default(),
                });
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

/// Circular notification bell button (`36 × 36 px` by default) with unread badge, damped ring
/// animation, concentric ripples, and an optional adjacent message bubble.
///
/// ```ignore
/// NotificationBell::new("header-bell", &theme)
///     .count(unread)
///     .ring_at(last_ring)
///     .message("Nueva alerta")
///     .on_click(|_, _, _| {})
/// ```
#[derive(IntoElement)]
pub struct NotificationBell {
    id: ElementId,
    theme: Theme,
    count: usize,
    ring_at: Option<Instant>,
    message: Option<SharedString>,
    size: Pixels,
    disabled: bool,
    focusable: bool,
    tooltip: Option<SharedString>,
    on_click: Option<ClickFn>,
}

impl NotificationBell {
    /// Creates a [`NotificationBell`] with default `36 × 36 px` diameter and `0` unread count.
    pub fn new(id: impl Into<ElementId>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            count: 0,
            ring_at: None,
            message: None,
            size: px(DEFAULT_SIZE),
            disabled: false,
            focusable: true,
            tooltip: None,
            on_click: None,
        }
    }

    /// Sets the unread count (`0` hides the badge; `> 99` displays `"99+"`).
    #[must_use]
    pub fn count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }

    /// Timestamp (`motion::now()`) of the latest notification ring (`None` renders at rest).
    #[must_use]
    pub fn ring_at(mut self, ring_at: Option<Instant>) -> Self {
        self.ring_at = ring_at;
        self
    }

    /// Optional notification bubble rendered beside the bell button.
    #[must_use]
    pub fn message(mut self, message: impl Into<SharedString>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// Diameter of the circular bell button (default `px(36.0)`).
    #[must_use]
    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// Dimmed (`DISABLED_OPACITY`), inert, and excluded from keyboard focus.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus (tab stop + ring); on by default.
    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Optional hover tooltip on the bell button.
    #[must_use]
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// Invoked on pointer click or keyboard `Enter`/`Space` while focused.
    #[must_use]
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }
}

impl RenderOnce for NotificationBell {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let roles = self.theme.mk_roles();
        let enabled = !self.disabled;
        let id = self.id;
        let at = motion::now();

        if is_ringing_at(self.ring_at, at) {
            motion::request_frame(window);
        }

        let bg_rest = c.surface_3;
        let bg_hover = motion::state_layer(c.text, bg_rest, Interaction::Hover);
        let bg_press = motion::state_layer(c.text, bg_rest, Interaction::Press);

        let angle = bell_angle_radians_at(self.ring_at, at);
        let icon_px = (f32::from(self.size) * (16.0 / DEFAULT_SIZE))
            .round()
            .max(12.0);
        let mut bell_svg = icon(Icon::Bell, icon_px, c.text);
        if angle.abs() > 1e-5 {
            bell_svg = bell_svg.with_transformation(Transformation::rotate(radians(angle)));
        }

        let ripples = bell_ripple_at(self.ring_at, at);
        let on_error = rgb(roles.on_error);
        let badge_key =
            ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("bell-badge"));
        let badge_state = window.use_keyed_state(badge_key, cx, |_, _| {
            let initial_text = format_badge_count(self.count);
            let mut rolling = RollingText::new(initial_text.as_ref())
                .font_family(ty.ui_family)
                .text_size(px(10.0))
                .line_height(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(on_error)
                .align(RollAlign::Right)
                .duration(BADGE_ROLL_DURATION);
            rolling.jump_to(initial_text.as_ref());
            BadgeMotionState {
                last_count: self.count,
                last_ring_at: self.ring_at,
                pop_at: None,
                rolling,
                fg_bits: rgba_bits(on_error),
            }
        });

        let label = format_badge_count(self.count);
        let fg_bits = rgba_bits(on_error);
        let (pop_source, rolling_el) = badge_state.update(cx, |st, _| {
            if st.fg_bits != fg_bits {
                st.fg_bits = fg_bits;
                let cur = st.rolling.text().to_string();
                let mut r = RollingText::new(&cur)
                    .font_family(ty.ui_family)
                    .text_size(px(10.0))
                    .line_height(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(on_error)
                    .align(RollAlign::Right)
                    .duration(BADGE_ROLL_DURATION);
                r.jump_to(&cur);
                st.rolling = r;
            }

            let prev_count = st.last_count;
            let ring_changed = self.ring_at != st.last_ring_at;
            st.last_count = self.count;
            st.last_ring_at = self.ring_at;

            if self.count == 0 {
                st.pop_at = None;
                st.rolling.jump_to("0");
            } else if prev_count == 0 {
                st.rolling.jump_to(label.as_ref());
                if !motion::reduced_motion() {
                    st.pop_at = Some(self.ring_at.unwrap_or(at));
                }
            } else if prev_count != self.count {
                st.rolling.set(label.as_ref());
                if ring_changed && !motion::reduced_motion() {
                    st.pop_at = self.ring_at;
                }
            } else if ring_changed && self.ring_at.is_some() && !motion::reduced_motion() {
                st.pop_at = self.ring_at;
            }

            if let Some(p) = st.pop_at
                && !badge_pop_running_at(Some(p), at)
            {
                st.pop_at = None;
            }

            let pop_source = st.pop_at.or(self.ring_at);
            let rolling_el = st
                .rolling
                .is_rolling_at(at)
                .then(|| st.rolling.element(window));
            (pop_source, rolling_el)
        });

        if self.count > 0 && badge_pop_running_at(pop_source, at) {
            motion::request_frame(window);
        }

        let badge: Option<AnyElement> = (self.count > 0).then(|| {
            let dy = badge_pop_offset_at(pop_source, at);
            let content = match rolling_el {
                Some(el) => el.into_any_element(),
                None => div()
                    .font_family(ty.ui_family)
                    .text_size(px(10.0))
                    .line_height(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(on_error)
                    .whitespace_nowrap()
                    .child(label)
                    .into_any_element(),
            };
            div()
                .absolute()
                .top(px(dy))
                .right(px(0.0))
                .min_w(px(16.0))
                .h(px(16.0))
                .px(px(4.0))
                .rounded_full()
                .bg(c.error)
                .flex()
                .items_center()
                .justify_center()
                .child(content)
                .into_any_element()
        });

        let focus = (enabled && self.focusable).then(|| focus::handle(window, cx, &id));
        let ps_entity = press_state(window, cx, &id);
        let ps_val = *ps_entity.read(cx);
        let squashing = is_squashing(ps_val, enabled);

        let button_el = div()
            .id(id.clone())
            .block_mouse_except_scroll()
            .when(squashing.is_some(), |d| d.size_full())
            .when(squashing.is_none(), |d| d.size(self.size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(bg_rest)
            .when(self.disabled, |d| d.opacity(DISABLED_OPACITY))
            .when(enabled, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(bg_hover))
                    .active(move |s| s.bg(bg_press))
            })
            .when_some(ripples, |d, r| d.child(ripple_canvas(r, c.text)))
            .child(bell_svg)
            .when_some(badge, |d, b| d.child(b));

        let mut button_el = mark(button_el, BoxKind::Widget, id.to_string(), false);
        if enabled && let Some(f) = self.on_click {
            button_el = button_el.on_click(move |e, w, cx| f(e, w, cx));
        }
        if let Some(tip) = self.tooltip {
            button_el = button_el.tooltip(Tooltip::text(&self.theme, tip));
        }

        let button = finalize_button(
            button_el,
            &id,
            focus,
            f32::from(self.size) * 0.5,
            self.theme.focus_ring(),
            enabled,
            ps_entity,
            ps_val,
            squashing,
            window,
        );

        let Some(message) = self.message else {
            return button;
        };

        let mut bubble_bg = rgb(roles.glass_inverse);
        bubble_bg.a = GLASS_INVERSE_ALPHA;
        let bubble_fg = rgb(roles.on_glass_inverse);
        let bubble_border = Rgba { a: 0.30, ..c.bg };
        let bubble = div()
            .max_w(px(BUBBLE_MAX_W))
            .px(px(12.0))
            .py(px(6.0))
            .rounded(px(16.0))
            .bg(bubble_bg)
            .border_1()
            .border_color(bubble_border)
            .shadow(elevation::shadow_soft(&self.theme))
            .font_family(ty.ui_family)
            .text_size(px(ty.ui_size_sm))
            .line_height(px(16.0))
            .text_color(bubble_fg)
            .when(self.disabled, |d| d.opacity(DISABLED_OPACITY))
            .child(message);

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .child(button)
            .child(motion::enter(bubble, Enter::Soft, 0, self.ring_at))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::BoxKind;
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
    };
    use crate::testing::{bounds_of, click_id, open_window, press};

    #[test]
    fn badge_pop_uses_gsap_elastic_and_web_duration() {
        // Web: `gsap.fromTo(badge, { scale: 0 }, { scale: 1, duration: 0.8, ease: ELASTIC })`
        // (`notification-bell/engine.ts:120`, ELASTIC = `elastic.out(1, 0.45)`): peak ~1.237.
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        assert_eq!(BADGE_POP_DURATION, ms(800));
        let start = motion::now();
        let mut min_offset = f32::MAX;
        for i in 1..800 {
            let at = start + ms(i);
            min_offset = min_offset.min(badge_pop_offset_at(Some(start), at));
        }
        // offset = 4 * (1 - eased): the lowest value is 4 * (1 - peak).
        let peak = 1.0 - min_offset / 4.0;
        assert!((peak - 1.237).abs() < 0.01, "GSAP elastic peak, got {peak}");
    }

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn bell_angle_oscillates_with_damping_and_settles_to_zero() {
        let _r = reduced_motion_override(false);
        let t0 = Instant::now();

        assert_eq!(bell_angle_radians_at(None, t0), 0.0);
        assert_eq!(bell_angle_radians_at(Some(t0), t0), 0.0);

        // Peak 1 at t = 1/12 (75 ms), peak 2 (negative) at t = 3/12 (225 ms),
        // peak 3 (positive) at t = 5/12 (375 ms).
        let peak1 = bell_angle_radians_at(Some(t0), t0 + ms(75));
        let peak2 = bell_angle_radians_at(Some(t0), t0 + ms(225));
        let peak3 = bell_angle_radians_at(Some(t0), t0 + ms(375));

        let expected_peak1 = (14.0_f32 * (-4.0_f32 / 12.0).exp()).to_radians();
        assert!((peak1 - expected_peak1).abs() < 1e-5, "{peak1}");
        assert!(peak1 > 0.15, "expected substantial initial swing: {peak1}");
        assert!(peak2 < 0.0, "expected opposite swing: {peak2}");
        assert!(
            peak3 > 0.0 && peak3 < peak1,
            "expected damped amplitude: peak1={peak1}, peak3={peak3}"
        );
        assert!(peak2.abs() < peak1.abs());

        // At and after 900 ms, returns exactly 0.0.
        assert_eq!(
            bell_angle_radians_at(Some(t0), t0 + BELL_RING_DURATION),
            0.0
        );
        assert_eq!(bell_angle_radians_at(Some(t0), t0 + ms(1500)), 0.0);
    }

    #[test]
    fn bell_ripple_tracks_two_staggered_waves_and_ends_at_900ms() {
        let _r = reduced_motion_override(false);
        let t0 = Instant::now();

        assert!(bell_ripple_at(None, t0).is_none());

        let start = bell_ripple_at(Some(t0), t0).unwrap();
        assert!((start[0].0 - 0.6).abs() < 1e-5);
        assert!((start[0].1 - 0.55).abs() < 1e-5);
        assert_eq!(start[1].1, 0.0);

        let mid = bell_ripple_at(Some(t0), t0 + ms(360)).unwrap();
        assert!(mid[0].0 > mid[1].0, "first wave leads second");
        assert!(mid[0].1 > 0.0 && mid[1].1 > 0.0);

        assert!(bell_ripple_at(Some(t0), t0 + BELL_RING_DURATION).is_none());
        assert!(bell_ripple_at(Some(t0), t0 + ms(1200)).is_none());
    }

    #[test]
    fn reduced_motion_disables_angle_and_ripples() {
        let _r = reduced_motion_override(true);
        let t0 = Instant::now();
        assert_eq!(bell_angle_radians_at(Some(t0), t0 + ms(75)), 0.0);
        assert!(bell_ripple_at(Some(t0), t0 + ms(200)).is_none());
    }

    struct Host {
        theme: Theme,
        count: usize,
        ring_at: Option<Instant>,
        message: Option<SharedString>,
        disabled: bool,
        hits: Rc<Cell<u32>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let hits = self.hits.clone();
            let mut bell = NotificationBell::new("bell-main", &self.theme)
                .count(self.count)
                .ring_at(self.ring_at)
                .disabled(self.disabled)
                .on_click(move |_, _, _| hits.set(hits.get() + 1));
            if let Some(msg) = &self.message {
                bell = bell.message(msg.clone());
            }
            mark(
                div().w(px(360.0)).p(px(16.0)).child(bell),
                BoxKind::Region,
                "root",
                false,
            )
        }
    }

    #[gpui::test]
    fn badge_formats_zero_count_and_overflow(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let hits = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            count: 0,
            ring_at: None,
            message: None,
            disabled: false,
            hits,
        });

        let texts = |vcx: &mut gpui::VisualTestContext| -> Vec<String> {
            measure(vcx, 400.0, 200.0)
                .texts
                .into_iter()
                .map(|t| t.text)
                .collect()
        };

        assert!(texts(vcx).is_empty(), "count 0 must hide the badge");

        view.update(vcx, |h, cx| {
            h.count = 3;
            cx.notify();
        });
        assert_eq!(texts(vcx), vec!["3"]);

        view.update(vcx, |h, cx| {
            h.count = 120;
            cx.notify();
        });
        assert_eq!(texts(vcx), vec!["99+"]);
    }

    #[gpui::test]
    fn idle_at_rest_and_after_900ms_ring(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let hits = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            count: 2,
            ring_at: None,
            message: Some("Build terminado".into()),
            disabled: false,
            hits,
        });
        assert_idle(vcx);

        let t0 = motion::now();
        view.update(vcx, |h, cx| {
            h.ring_at = Some(t0);
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);

        advance(ms(450));
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);

        advance(ms(450));
        render_frame(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_ring_requests_zero_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let t0 = motion::now();
        let hits = Rc::new(Cell::new(0));
        let (_view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            count: 4,
            ring_at: Some(t0),
            message: Some("Aviso instantáneo".into()),
            disabled: false,
            hits,
        });
        assert_idle(vcx);
    }

    #[gpui::test]
    fn keyboard_enter_and_space_activate_and_disabled_is_inert(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let hits = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            count: 1,
            ring_at: None,
            message: None,
            disabled: false,
            hits: hits.clone(),
        });

        press(vcx, "tab enter");
        assert_eq!(hits.get(), 1);
        press(vcx, "space");
        assert_eq!(hits.get(), 2);

        click_id(vcx, "bell-main");
        assert_eq!(hits.get(), 3);

        view.update(vcx, |h, cx| {
            h.disabled = true;
            cx.notify();
        });
        vcx.run_until_parked();

        click_id(vcx, "bell-main");
        press(vcx, "tab enter space");
        assert_eq!(hits.get(), 3);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn badge_pops_from_zero_and_rolls_when_count_changes(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let hits = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            count: 0,
            ring_at: None,
            message: None,
            disabled: false,
            hits,
        });
        assert_idle(vcx);

        // 0 -> 3: elastic pop animates and settles cleanly.
        view.update(vcx, |h, cx| {
            h.count = 3;
            cx.notify();
        });
        let pop_probe = FrameProbe::start();
        render_frame(vcx);
        assert!(pop_probe.requested() > 0, "0 -> 3 should animate badge pop");
        advance(BADGE_POP_DURATION);
        render_frame(vcx);
        assert_idle(vcx);

        // 3 -> 12: RollingText animates digits and settles to plain text.
        view.update(vcx, |h, cx| {
            h.count = 12;
            cx.notify();
        });
        let roll_probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            roll_probe.requested() > 0,
            "3 -> 12 should roll badge digits"
        );
        advance(ms(500));
        render_frame(vcx);
        assert_idle(vcx);

        let texts: Vec<String> = measure(vcx, 400.0, 200.0)
            .texts
            .into_iter()
            .map(|t| t.text)
            .collect();
        assert_eq!(texts, vec!["12"]);
    }

    #[gpui::test]
    fn notification_bell_passes_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();

        for (count, message, disabled) in [
            (0, None, false),
            (3, None, false),
            (120, Some("Nueva cita a las 10:00"), false),
            (5, Some("Sin conexión"), true),
        ] {
            let hits = Rc::new(Cell::new(0));
            let (_view, vcx) = open_window(cx, move |_, _| Host {
                theme: Theme::light(),
                count,
                ring_at: None,
                message: message.map(SharedString::from),
                disabled,
                hits,
            });
            let frame = measure(vcx, 420.0, 200.0);
            let mut bad = Vec::new();
            let at = |what: &str| what.to_string();
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "root", &["root"], &mut bad);
            assert!(
                bad.is_empty(),
                "layout_audit failed (count={count}, msg={message:?}, disabled={disabled}): {bad:?}"
            );

            let b = bounds_of(vcx, "bell-main").unwrap();
            let w = f32::from(b.size.width);
            let h = f32::from(b.size.height);
            assert!(
                (w - 36.0).abs() <= 0.5 && (h - 36.0).abs() <= 0.5,
                "expected 36x36 button, got {w}x{h}"
            );
        }
    }
}
