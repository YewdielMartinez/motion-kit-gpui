//! `Slider` and `RangeSlider`: horizontal continuous or stepped range inputs, the web
//! `range-slider` (`components/range-slider/engine.ts`, `range-slider.css`).
//!
//! - The drawn fill and thumbs **glide** to a new value: 0.5 s `SWATCH` for keys, clicks on the
//!   track outside a drag and values set from outside; while dragging they follow tightly
//!   (0.14 s `power3.out`, `engine.ts:205`).
//! - A key step nudges its thumb (scale 1.18 -> 1, 450 ms `CLICK`, `engine.ts:246`); a grabbed
//!   thumb grows to 1.22 (350 ms in / 500 ms out, `CLICK`, `engine.ts:192`).
//! - The value bubble pops in (opacity 0 -> 1, y 4 -> 0, 300 ms `POP`) and hides 0.35 s after the
//!   release (200 ms `power2.in`, `engine.ts:188-189`).
//! - Track 8 px (`surface-4`), fill `accent`, thumb 24 px (`surface-1`, 1 px `text` 8 % ring, soft
//!   shadow) with its accent centre dot (`inset: 30%`), in a 44 px (`2.75rem`) hit row.
//!
//! # Differences from the web
//!
//! The web `.mk-range-slider` value bubble uses `backdrop-filter: blur(16px)`; GPUI has no
//! per-element background blur, so the bubble follows `teoria-de-diseno.md` §6.2 (`glass_inverse`
//! at [`GLASS_INVERSE_ALPHA`](mk_theme::palette::GLASS_INVERSE_ALPHA) 0.86 with a 1 px `bg` 30 %
//! bevel border and [`elevation::shadow`]). Its entrance scale (.9 -> 1) is not applied (GPUI
//! cannot scale text); opacity and rise are. The keyboard focus shows the kit's focus ring
//! (`Theme::focus_ring`) instead of the web's 4 px accent halo.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, BoxShadow, Div, ElementId, Empty, Entity, FontWeight, IntoElement, MouseButton,
    Pixels, RenderOnce, Rgba, SharedString, Window, actions, canvas, div, point, prelude::*, px,
};
use mk_theme::palette::GLASS_INVERSE_ALPHA;
use mk_theme::{Theme, rgb};

use crate::focus;
use crate::motion::{self, DISABLED_OPACITY, RollingText, Tween, ease, elevation, gsap};

type FloatFn = dyn Fn(f32, &mut Window, &mut App) + 'static;
type RangeFn = dyn Fn(f32, f32, &mut Window, &mut App) + 'static;
type FormatFn = dyn Fn(f32) -> SharedString + 'static;

/// Thumb diameter (`--mk-range-thumb: 1.5rem`).
const KNOB: f32 = 24.0;
/// Track thickness (`--mk-range-height: 8px`).
const TRACK_H: f32 = 8.0;
/// Hit row height (`[data-mk-range-track] { height: 2.75rem }`).
const HEIGHT: f32 = 44.0;
/// The thumb's centre dot (`::after { inset: 30% }`).
const DOT: f32 = KNOB * 0.4;
const THUMB_GRAB_SCALE: f32 = 1.22;
const THUMB_GROW_IN: Duration = Duration::from_millis(350);
const THUMB_GROW_OUT: Duration = Duration::from_millis(500);
/// Key-step nudge (`scale: 1.18 -> 1`, `duration: 0.45, ease: EASE.click`, `engine.ts:246`).
const THUMB_NUDGE_SCALE: f32 = 1.18;
const THUMB_NUDGE: Duration = Duration::from_millis(450);
/// Glide to a value outside a drag (`duration: 0.5, ease: EASE.swatch`, `engine.ts:205`).
pub(crate) const GLIDE_DURATION: Duration = Duration::from_millis(500);
/// Follow the pointer while dragging (`duration: 0.14, ease: 'power3.out'`, `engine.ts:205`).
pub(crate) const DRAG_DURATION: Duration = Duration::from_millis(140);
const BUBBLE_POP_IN: Duration = Duration::from_millis(300);
const BUBBLE_POP_OUT: Duration = Duration::from_millis(200);
/// The bubble stays this long after the release (`delay: 0.35`, `engine.ts:189`).
const BUBBLE_HIDE_DELAY: Duration = Duration::from_millis(350);
/// The bubble's gap above the thumb (`bottom: calc(100% + 10px)`).
const BUBBLE_GAP: f32 = 10.0;
/// Origin notch width (`width: 2px`, `bidirectional-slider.css:55`).
const ORIGIN_NOTCH_W: f32 = 2.0;
/// Crossing the origin pops its notch: `fromTo(notch, { scale: 1.8 }, { scale: 1, duration: 0.5,
/// ease: 'elastic.out(1, 0.4)' })` (`bidirectional-slider/engine.ts:192,175`).
const ORIGIN_BUMP_SCALE: f32 = 1.8;
const ORIGIN_BUMP: Duration = Duration::from_millis(500);

/// Moves `shown` toward `target` (a `0..=1` fraction): tight while `dragging`, a `SWATCH` glide
/// otherwise. A no-op while the target is unchanged.
pub(crate) fn glide_to(shown: &mut Tween<f32>, target: f32, dragging: bool) {
    if dragging {
        shown.to(target, DRAG_DURATION, gsap::POWER3_OUT);
    } else {
        shown.to(target, GLIDE_DURATION, ease::SWATCH);
    }
}

/// The key-step nudge scale at `at` (`1.18 -> 1`, `CLICK`); `1.0` without a nudge.
pub(crate) fn nudge_scale_at(nudged_at: Option<Instant>, at: Instant) -> f32 {
    let Some(start) = nudged_at else { return 1.0 };
    let t = motion::progress(start, THUMB_NUDGE, at);
    if t >= 1.0 {
        return 1.0;
    }
    THUMB_NUDGE_SCALE + (1.0 - THUMB_NUDGE_SCALE) * ease::CLICK.solve(t)
}

/// Whether a move from `before` to `value` crosses the origin or lands on it
/// (`(before - origin) * (value - origin) < 0 || (before !== origin && value === origin)`,
/// `bidirectional-slider/engine.ts:192`). Pure, so it is unit tested.
pub(crate) fn origin_crossed(before: f32, value: f32, origin: f32) -> bool {
    (before - origin) * (value - origin) < 0.0 || (before != origin && value == origin)
}

/// The origin-notch bump at `at`: `scale 1.8 -> 1`, 0.5 s `elastic.out(1, 0.4)`
/// (`bidirectional-slider/engine.ts:175,192`). `1.0` without a bump.
pub(crate) fn origin_bump_scale_at(bumped_at: Option<Instant>, at: Instant) -> f32 {
    let Some(start) = bumped_at else { return 1.0 };
    let t = motion::progress(start, ORIGIN_BUMP, at);
    if t >= 1.0 {
        return 1.0;
    }
    ORIGIN_BUMP_SCALE + (1.0 - ORIGIN_BUMP_SCALE) * motion::elastic_out(1.0, 0.4).solve(t)
}

actions!(
    mk_slider,
    [
        /// One step down (`Left` / `Down`).
        SliderDecrease,
        /// One step up (`Right` / `Up`).
        SliderIncrease,
        /// A tenth of the range down (`PageDown`).
        SliderPageDown,
        /// A tenth of the range up (`PageUp`).
        SliderPageUp,
        /// The minimum (`Home`).
        SliderMin,
        /// The maximum (`End`).
        SliderMax,
    ]
);

/// Key context of a focused slider or range slider thumb.
pub(crate) const SLIDER_CONTEXT: &str = "MkSlider";

pub(crate) fn bind_slider_keys(cx: &mut App) {
    use gpui::KeyBinding;
    cx.bind_keys([
        KeyBinding::new("left", SliderDecrease, Some(SLIDER_CONTEXT)),
        KeyBinding::new("down", SliderDecrease, Some(SLIDER_CONTEXT)),
        KeyBinding::new("right", SliderIncrease, Some(SLIDER_CONTEXT)),
        KeyBinding::new("up", SliderIncrease, Some(SLIDER_CONTEXT)),
        KeyBinding::new("pagedown", SliderPageDown, Some(SLIDER_CONTEXT)),
        KeyBinding::new("pageup", SliderPageUp, Some(SLIDER_CONTEXT)),
        KeyBinding::new("home", SliderMin, Some(SLIDER_CONTEXT)),
        KeyBinding::new("end", SliderMax, Some(SLIDER_CONTEXT)),
    ]);
}

/// A keyboard move of `delta` units (`step` when set, else 5 % of the range per unit), clamped to
/// the range and rounded to `step`. Pure, so it is unit tested.
pub(crate) fn slider_key_value(
    value: f32,
    min: f32,
    max: f32,
    step: Option<f32>,
    delta: f32,
) -> f32 {
    let unit = step.filter(|s| *s > 0.0).unwrap_or((max - min) * 0.05);
    let mut v = (value + delta * unit).clamp(min, max);
    if let Some(step) = step.filter(|s| *s > 0.0) {
        v = (min + ((v - min) / step).round() * step).clamp(min, max);
    }
    v
}

/// Maps a pointer x inside `[left, left + width]` to a value of the range, with step rounding
/// and snapping to the default mark. Pure, so it is unit tested.
pub(crate) fn slider_value(
    x: f32,
    left: f32,
    width: f32,
    min: f32,
    max: f32,
    step: Option<f32>,
    default: Option<f32>,
) -> f32 {
    let t = if width > 0.0 {
        ((x - left) / width).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut v = min + t * (max - min);
    if let Some(step) = step.filter(|s| *s > 0.0) {
        v = (min + ((v - min) / step).round() * step).clamp(min, max);
    }
    if let Some(d) = default
        && (v - d).abs() <= (max - min) * 0.02
    {
        v = d;
    }
    v
}

/// Picks which thumb (`0` = start, `1` = end) of a [`RangeSlider`] is nearest to `target`.
/// Ties break toward the end thumb when `target > end`, otherwise the start thumb.
pub(crate) fn range_pick_thumb(target: f32, start: f32, end: f32) -> usize {
    let d_start = (target - start).abs();
    let d_end = (target - end).abs();
    if (d_start - d_end).abs() <= f32::EPSILON {
        if target > end { 1 } else { 0 }
    } else if d_start < d_end {
        0
    } else {
        1
    }
}

/// Clamps and step-rounds a move of `thumb` (`0` = start, `1` = end) to `raw`, keeping
/// `end - start >= min_gap` so the two thumbs never cross.
#[allow(clippy::too_many_arguments)]
pub(crate) fn range_clamp(
    thumb: usize,
    raw: f32,
    start: f32,
    end: f32,
    min: f32,
    max: f32,
    min_gap: f32,
    step: Option<f32>,
) -> (f32, f32) {
    let span = (max - min).max(0.0);
    let gap = min_gap.clamp(0.0, span);
    let s = start.clamp(min, max);
    let e = end.clamp(s, max);
    let mut v = raw.clamp(min, max);
    if let Some(step) = step.filter(|st| *st > 0.0) {
        v = (min + ((v - min) / step).round() * step).clamp(min, max);
    }
    if thumb == 0 {
        let upper = (e - gap).max(min);
        (v.clamp(min, upper), e)
    } else {
        let lower = (s + gap).min(max);
        (s, v.clamp(lower, max))
    }
}

fn default_format(v: f32, min: f32, max: f32, step: Option<f32>) -> SharedString {
    let decimals: i32 = match step.filter(|s| *s > 0.0) {
        Some(s) if s >= 1.0 && (s - s.round()).abs() < 1e-4 => 0,
        Some(s) if (s * 10.0 - (s * 10.0).round()).abs() < 1e-3 => 1,
        Some(_) => 2,
        None => {
            let span = (max - min).abs();
            let whole = (min - min.round()).abs() < 1e-4 && (max - max.round()).abs() < 1e-4;
            if whole && span >= 10.0 {
                0
            } else if span >= 5.0 {
                1
            } else {
                2
            }
        }
    };
    let factor = 10_f32.powi(decimals);
    let clean = if (v * factor).abs() < 0.5 { 0.0 } else { v };
    match decimals {
        0 => format!("{clean:.0}").into(),
        1 => format!("{clean:.1}").into(),
        _ => format!("{clean:.2}").into(),
    }
}

fn format_with(
    custom: Option<&Rc<FormatFn>>,
    v: f32,
    min: f32,
    max: f32,
    step: Option<f32>,
) -> SharedString {
    match custom {
        Some(f) => f(v),
        None => default_format(v, min, max, step),
    }
}

/// The value bubble: its [`RollingText`] and its pop (`0` hidden, `1` shown).
struct BubbleState {
    rolling: RollingText,
    /// The text colour the roller was styled with (restyled only when the theme changes).
    styled_with: Rgba,
    pop: Tween<f32>,
    shown: bool,
    hide_requested_at: Instant,
}

fn bubble_roller(text: &str, theme: &Theme) -> (RollingText, Rgba) {
    let color = rgb(theme.mk_roles().on_glass_inverse);
    let roller = RollingText::new(text)
        .font_family(theme.typography.ui_family)
        // `font-size: 0.8125rem; font-weight: 500` (`range-slider.css`).
        .text_size(px(13.0))
        .line_height(px(16.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color);
    (roller, color)
}

impl BubbleState {
    fn new(initial_text: &str, visible: bool, theme: &Theme) -> Self {
        let (rolling, styled_with) = bubble_roller(initial_text, theme);
        Self {
            rolling,
            styled_with,
            pop: Tween::new(if visible { 1.0 } else { 0.0 }),
            shown: visible,
            hide_requested_at: motion::now(),
        }
    }

    /// Shows (pop in now) or hides (0.35 s later) the bubble and returns `(rise px, element)`.
    fn sync_and_render(
        &mut self,
        text: &str,
        should_show: bool,
        theme: &Theme,
        window: &Window,
    ) -> Option<(f32, Div)> {
        let at = motion::now();
        if should_show {
            self.shown = true;
            self.pop.to(1.0, BUBBLE_POP_IN, ease::POP);
        } else {
            if self.shown {
                self.shown = false;
                self.hide_requested_at = at;
            }
            let start = self.hide_requested_at + BUBBLE_HIDE_DELAY;
            if self.pop.target() != 0.0 {
                if motion::reduced_motion() || at >= start {
                    self.pop.to_at(0.0, BUBBLE_POP_OUT, gsap::POWER2_IN, start);
                } else {
                    motion::request_frame(window);
                }
            }
        }
        let p = self.pop.tick(window);
        let alpha = p.clamp(0.0, 1.0);
        if alpha <= 0.0 && !should_show {
            self.rolling.jump_to(text);
            return None;
        }
        let color = rgb(theme.mk_roles().on_glass_inverse);
        if color != self.styled_with {
            let (roller, styled_with) = bubble_roller(self.rolling.text(), theme);
            self.rolling = roller;
            self.styled_with = styled_with;
        }
        self.rolling.set(text);
        if alpha <= 0.0 {
            return None;
        }
        let roles = theme.mk_roles();
        let mut bg = rgb(roles.glass_inverse);
        bg.a = GLASS_INVERSE_ALPHA;
        let border = Rgba {
            a: 0.30,
            ..theme.colors.bg
        };
        let y_offset = 4.0 * (1.0 - p);
        Some((
            y_offset,
            div()
                .flex_none()
                // `min-width: 2.5rem; padding: .25rem .6rem`.
                .min_w(px(40.0))
                .flex()
                .justify_center()
                .px(px(10.0))
                .py(px(4.0))
                .rounded_full()
                .bg(bg)
                .border_1()
                .border_color(border)
                .shadow(elevation::shadow(theme))
                .whitespace_nowrap()
                .opacity(alpha)
                .child(self.rolling.element(window)),
        ))
    }
}

fn bubble_anchor(center_x: f32, scale: f32, (y_offset, bubble): (f32, Div)) -> Div {
    let thumb_top = (HEIGHT - KNOB * scale) / 2.0;
    div()
        .absolute()
        .left(px(center_x))
        .bottom(px(HEIGHT - thumb_top + BUBBLE_GAP - y_offset))
        .w(px(0.0))
        .flex()
        .flex_row()
        .justify_center()
        .child(bubble)
}

/// The web thumb: `surface-1`, a 1 px `text` 8 % ring, `0 2px 8px` shadow at 22 %, and the
/// accent centre dot. No hover / press tint (the web has none).
fn thumb_visual(theme: &Theme, scale: f32) -> Div {
    let c = theme.colors;
    let roles = theme.mk_roles();
    let knob_d = KNOB * scale;
    let shadow = BoxShadow {
        color: Rgba {
            a: 0.22,
            ..rgb(roles.shadow_color)
        }
        .into(),
        offset: point(px(0.0), px(2.0)),
        blur_radius: px(8.0),
        spread_radius: px(0.0),
    };
    div()
        .size(px(knob_d))
        .rounded_full()
        .bg(rgb(roles.surface_1))
        .border_1()
        .border_color(Rgba { a: 0.08, ..c.text })
        .shadow(vec![shadow])
        .flex()
        .items_center()
        .justify_center()
        .child(div().size(px(DOT * scale)).rounded_full().bg(c.accent))
}

struct DragGhost;

impl gpui::Render for DragGhost {
    fn render(&mut self, _window: &mut Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// Payload of a slider drag; identifies which slider owns it.
struct SliderDrag(SharedString);

struct SliderState {
    pressed: bool,
    dragging: bool,
    thumb_scale: Tween<f32>,
    /// The fraction drawn now (it trails the value while gliding).
    shown: Tween<f32>,
    nudged_at: Option<Instant>,
    /// The value of the previous render, to detect an origin crossing.
    origin_prev: f32,
    /// The last origin crossing, which pops the notch.
    origin_bumped_at: Option<Instant>,
    bubble: BubbleState,
}

/// Horizontal slider with an optional `default_value` mark (restored on double click, snapped to
/// when dragged close) and an animated [`RollingText`] value bubble.
///
/// ```ignore
/// Slider::new("sidebar-alpha", &theme)
///     .range(0.0, 100.0)
///     .value(60.0)
///     .default_value(100.0)
///     .on_change(|v, _, cx| { /* store v */ })
/// ```
#[derive(IntoElement)]
pub struct Slider {
    id: SharedString,
    theme: Theme,
    min: f32,
    max: f32,
    value: f32,
    default: Option<f32>,
    origin: Option<f32>,
    step: Option<f32>,
    width: f32,
    focusable: bool,
    disabled: bool,
    bubble: bool,
    bubble_always: bool,
    format: Option<Rc<FormatFn>>,
    on_change: Option<Rc<FloatFn>>,
}

impl Slider {
    /// Creates a slider in `0.0..=1.0` with the value bubble enabled.
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            min: 0.0,
            max: 1.0,
            value: 0.0,
            default: None,
            origin: None,
            step: None,
            width: 200.0,
            focusable: true,
            disabled: false,
            bubble: true,
            bubble_always: false,
            format: None,
            on_change: None,
        }
    }

    /// Keyboard focus: tab stop, ring, and `Left` / `Right` (`Up` / `Down`), `PageUp` / `PageDown`,
    /// `Home` / `End`. On by default; a disabled slider or one without `on_change` is never focusable.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Disables the slider (0.38 opacity, ignores pointer, drag, and keyboard focus).
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn range(mut self, min: f32, max: f32) -> Self {
        self.min = min;
        self.max = max.max(min + f32::EPSILON);
        self
    }

    pub fn value(mut self, value: f32) -> Self {
        self.value = value;
        self
    }

    /// Marks the factory default on the track; double clicking restores it.
    pub fn default_value(mut self, default: f32) -> Self {
        self.default = Some(default);
        self
    }

    /// Grows the fill from `origin` toward the value instead of from the track's start (the web
    /// `bidirectional-slider`, `engine.ts:147-152`), and draws a notch at the origin that pops
    /// (0.5 s `elastic.out(1, 0.4)`) when crossing it. Additive: without it the fill runs from the
    /// start, as before.
    pub fn origin(mut self, origin: f32) -> Self {
        self.origin = Some(origin);
        self
    }

    /// Rounds emitted values to a multiple of `step`.
    pub fn step(mut self, step: f32) -> Self {
        self.step = Some(step);
        self
    }

    /// Track length in px (default 200).
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Shows the floating [`RollingText`] value bubble while pressing/dragging or focused (default `true`).
    pub fn bubble(mut self, show: bool) -> Self {
        self.bubble = show;
        self
    }

    /// Keeps the value bubble always visible (useful for galleries and screenshots; default `false`).
    pub fn bubble_always(mut self, always: bool) -> Self {
        self.bubble_always = always;
        self
    }

    /// Custom formatter for the value bubble (defaults to integer when `step >= 1.0` or whole range,
    /// otherwise 1-2 decimals).
    pub fn format(mut self, f: impl Fn(f32) -> SharedString + 'static) -> Self {
        self.format = Some(Rc::new(f));
        self
    }

    pub fn on_change(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    fn fraction(&self, v: f32) -> f32 {
        ((v - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
    }
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ring = self.theme.focus_ring();
        let t = self.fraction(self.value);
        let default_t = self.default.map(|d| self.fraction(d));
        let origin_t = self.origin.map(|o| self.fraction(o));
        let (min, max, step, default, width, disabled) = (
            self.min,
            self.max,
            self.step,
            self.default,
            self.width,
            self.disabled,
        );
        let id = self.id.clone();
        let drag_id = self.id.clone();
        let el_id = ElementId::from(self.id.clone());
        let focus = (!disabled && self.focusable && self.on_change.is_some())
            .then(|| focus::handle(window, cx, &el_id));
        let is_focused = focus.as_ref().is_some_and(|h| h.is_focused(window));

        let formatted = format_with(self.format.as_ref(), self.value, min, max, step);
        let state_key = ElementId::NamedChild(
            Box::new(el_id.clone()),
            SharedString::new_static("mk-slider-state"),
        );
        let initial_show = self.bubble && self.bubble_always;
        let theme = self.theme;
        let origin = self.origin;
        let state_entity = window.use_keyed_state(state_key, cx, |_, _| SliderState {
            pressed: false,
            dragging: false,
            thumb_scale: Tween::new(1.0),
            shown: Tween::new(t),
            nudged_at: None,
            origin_prev: self.value,
            origin_bumped_at: None,
            bubble: BubbleState::new(formatted.as_ref(), initial_show, &theme),
        });
        let has_drag = cx.has_active_drag();
        let at = motion::now();
        let (shown_t, thumb_scale, origin_bump, bubble_el) = state_entity.update(cx, |s, _| {
            if s.dragging && !has_drag {
                s.dragging = false;
                s.pressed = false;
            }
            let pressed = !disabled && (s.pressed || s.dragging);
            glide_to(&mut s.shown, t, pressed);
            let shown_t = s.shown.tick(window);
            let grabbed = pressed && !motion::reduced_motion();
            s.thumb_scale.to(
                if grabbed { THUMB_GRAB_SCALE } else { 1.0 },
                if grabbed {
                    THUMB_GROW_IN
                } else {
                    THUMB_GROW_OUT
                },
                ease::CLICK,
            );
            let nudge = nudge_scale_at(s.nudged_at, at);
            if nudge != 1.0 {
                motion::request_frame(window);
            }
            let thumb_scale = s.thumb_scale.tick(window) * nudge;
            let origin_bump = if let Some(origin) = origin {
                if !motion::reduced_motion() && origin_crossed(s.origin_prev, self.value, origin) {
                    s.origin_bumped_at = Some(at);
                }
                s.origin_prev = self.value;
                let scale = origin_bump_scale_at(s.origin_bumped_at, at);
                if scale != 1.0 {
                    motion::request_frame(window);
                }
                scale
            } else {
                1.0
            };
            let should_show =
                self.bubble && (self.bubble_always || pressed || (!disabled && is_focused));
            let bubble = if self.bubble {
                s.bubble
                    .sync_and_render(formatted.as_ref(), should_show, &self.theme, window)
            } else {
                None
            };
            (shown_t, thumb_scale, origin_bump, bubble)
        });

        let on_change = self.on_change;
        let value = self.value;
        let key = {
            let on_change = on_change.clone();
            let st = state_entity.clone();
            move |delta: f32, to: Option<f32>, window: &mut Window, cx: &mut App| {
                let next = to.unwrap_or_else(|| slider_key_value(value, min, max, step, delta));
                if next != value {
                    nudge(cx, &st, |s: &mut SliderState, at| s.nudged_at = Some(at));
                }
                if let Some(f) = &on_change {
                    f(next, window, cx);
                }
            }
        };
        let (k_dec, k_inc, k_pgd, k_pgu, k_min, k_max) = (
            key.clone(),
            key.clone(),
            key.clone(),
            key.clone(),
            key.clone(),
            key,
        );
        let set = {
            let on_change = on_change.clone();
            move |x: f32, left: f32, w: f32, window: &mut Window, cx: &mut App| {
                if let Some(f) = &on_change {
                    f(
                        slider_value(x, left, w, min, max, step, default),
                        window,
                        cx,
                    );
                }
            }
        };
        let set_move = set.clone();
        let set_down = set;
        let bounds_cell = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let down_bounds = bounds_cell.clone();
        let inner_w = (width - KNOB).max(0.0);
        let thumb_cx = KNOB / 2.0 + inner_w * shown_t;
        let origin_cx = origin_t.map(|ot| KNOB / 2.0 + inner_w * ot);
        // A single value's fill runs from the track's start (or the origin) to the thumb centre.
        let (fill_left, fill_w) = match origin_cx {
            Some(ox) => (thumb_cx.min(ox), (thumb_cx - ox).abs()),
            None => (0.0, if shown_t > 0.0 { thumb_cx } else { 0.0 }),
        };
        let track_top = (HEIGHT - TRACK_H) / 2.0;

        let st_down = state_entity.clone();
        let st_up = state_entity.clone();
        let st_up_out = state_entity.clone();
        let st_drag = state_entity;

        let el = div()
            .id(el_id.clone())
            .block_mouse_except_scroll()
            .w(px(width))
            .h(px(HEIGHT))
            .flex_none()
            .relative()
            .when(disabled, |d| d.opacity(DISABLED_OPACITY))
            .when(!disabled, |d| {
                d.cursor_pointer()
                    .key_context(SLIDER_CONTEXT)
                    .on_action(move |_: &SliderDecrease, w, cx| k_dec(-1.0, None, w, cx))
                    .on_action(move |_: &SliderIncrease, w, cx| k_inc(1.0, None, w, cx))
                    .on_action(move |_: &SliderPageDown, w, cx| k_pgd(-10.0, None, w, cx))
                    .on_action(move |_: &SliderPageUp, w, cx| k_pgu(10.0, None, w, cx))
                    .on_action(move |_: &SliderMin, w, cx| k_min(0.0, Some(min), w, cx))
                    .on_action(move |_: &SliderMax, w, cx| k_max(0.0, Some(max), w, cx))
            })
            .child(
                canvas(move |b, _, _| bounds_cell.set(b), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            // Track (`--mk-surface-4`).
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(track_top))
                    .h(px(TRACK_H))
                    .rounded_full()
                    .bg(rgb(self.theme.mk_roles().surface_4)),
            )
            // Filled span (`--mk-accent`).
            .when(fill_w > 0.0, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(fill_left))
                        .top(px(track_top))
                        .h(px(TRACK_H))
                        .w(px(fill_w))
                        .rounded_full()
                        .bg(c.accent),
                )
            })
            // Origin notch (`width: 2px`, `background: text 30 %`, pops on crossing).
            .when_some(origin_cx, |d, ox| {
                let w = ORIGIN_NOTCH_W * origin_bump;
                d.child(
                    div()
                        .absolute()
                        .left(px(ox - w / 2.0))
                        .top(px(track_top - 2.0))
                        .w(px(w))
                        .h(px(TRACK_H + 4.0))
                        .rounded(px(1.0))
                        .bg(Rgba { a: 0.30, ..c.text }),
                )
            })
            // Default mark.
            .when_some(default_t, |d, dt| {
                d.child(
                    div()
                        .absolute()
                        .left(px(KNOB / 2.0 + inner_w * dt - 1.0))
                        .top(px(track_top - 7.0))
                        .w(px(2.0))
                        .h(px(5.0))
                        .rounded(px(1.0))
                        .bg(c.outline),
                )
            })
            // Thumb.
            .child({
                let knob_d = KNOB * thumb_scale;
                thumb_visual(&self.theme, thumb_scale)
                    .absolute()
                    .left(px(thumb_cx - knob_d * 0.5))
                    .top(px((HEIGHT - knob_d) * 0.5))
            })
            // Value bubble.
            .when_some(bubble_el, |d, b| {
                d.child(bubble_anchor(thumb_cx, thumb_scale, b))
            })
            .when(!disabled, |d| {
                d.on_mouse_down(MouseButton::Left, move |e, window, cx| {
                    st_down.update(cx, |s, _| s.pressed = true);
                    window.refresh();
                    if e.click_count >= 2
                        && let Some(def) = default
                    {
                        if let Some(f) = &on_change {
                            f(def.clamp(min, max), window, cx);
                        }
                        return;
                    }
                    let b = down_bounds.get();
                    set_down(
                        f32::from(e.position.x) - KNOB / 2.0,
                        f32::from(b.left()),
                        f32::from(b.size.width) - KNOB,
                        window,
                        cx,
                    );
                })
                .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                    st_up.update(cx, |s, _| {
                        s.pressed = false;
                        s.dragging = false;
                    });
                    window.refresh();
                })
                .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                    st_up_out.update(cx, |s, _| {
                        s.pressed = false;
                        s.dragging = false;
                    });
                    window.refresh();
                })
                .on_drag(SliderDrag(drag_id), |_, _, _, cx| cx.new(|_| DragGhost))
                .on_drag_move::<SliderDrag>(move |ev, window, cx| {
                    if ev.drag(cx).0 == id {
                        st_drag.update(cx, |s, _| {
                            s.pressed = true;
                            s.dragging = true;
                        });
                        let b = ev.bounds;
                        set_move(
                            f32::from(ev.event.position.x) - KNOB / 2.0,
                            f32::from(b.left()),
                            f32::from(b.size.width) - KNOB,
                            window,
                            cx,
                        );
                    }
                })
            });
        let probe_id = el_id.to_string();
        let el = focus::wire(el, focus, &el_id, HEIGHT / 2.0, ring);
        crate::layout_probe::mark(el, crate::layout_probe::BoxKind::Widget, probe_id, false)
    }
}

/// Starts a key-step nudge through `set` (skipped under reduced motion).
fn nudge<S: 'static>(cx: &mut App, state: &Entity<S>, set: impl FnOnce(&mut S, Instant)) {
    if motion::reduced_motion() {
        return;
    }
    let at = motion::now();
    state.update(cx, |s, _| set(s, at));
}

/// Payload of a range slider drag; identifies which range slider owns it.
struct RangeSliderDrag(SharedString);

struct RangeSliderState {
    active_thumb: Option<usize>,
    dragging: bool,
    thumb_scales: [Tween<f32>; 2],
    /// The fractions drawn now (they trail the values while gliding).
    shown: [Tween<f32>; 2],
    nudged_at: [Option<Instant>; 2],
    bubbles: [BubbleState; 2],
}

/// Dual-thumb horizontal range slider (`start..=end`) with non-crossing clamping, per-thumb
/// keyboard stops (`<id>-0` and `<id>-1`), and [`RollingText`] value bubbles.
///
/// ```ignore
/// RangeSlider::new("price-range", &theme)
///     .range(0.0, 100.0)
///     .values(20.0, 75.0)
///     .min_gap(5.0)
///     .step(1.0)
///     .on_change(|start, end, _, cx| { /* store (start, end) */ })
/// ```
#[derive(IntoElement)]
pub struct RangeSlider {
    id: SharedString,
    theme: Theme,
    min: f32,
    max: f32,
    start: f32,
    end: f32,
    min_gap: f32,
    step: Option<f32>,
    width: f32,
    focusable: bool,
    disabled: bool,
    bubble: bool,
    bubble_always: bool,
    format: Option<Rc<FormatFn>>,
    on_change: Option<Rc<RangeFn>>,
}

impl RangeSlider {
    /// Creates a range slider spanning `0.0..=1.0` with value bubbles enabled.
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            min: 0.0,
            max: 1.0,
            start: 0.0,
            end: 1.0,
            min_gap: 0.0,
            step: None,
            width: 200.0,
            focusable: true,
            disabled: false,
            bubble: true,
            bubble_always: false,
            format: None,
            on_change: None,
        }
    }

    pub fn range(mut self, min: f32, max: f32) -> Self {
        self.min = min;
        self.max = max.max(min + f32::EPSILON);
        self
    }

    /// Sets the current `(start, end)` values.
    pub fn values(mut self, start: f32, end: f32) -> Self {
        self.start = start;
        self.end = end;
        self
    }

    /// Minimum distance enforced between `start` and `end` (default `0.0`).
    pub fn min_gap(mut self, gap: f32) -> Self {
        self.min_gap = gap.max(0.0);
        self
    }

    /// Rounds emitted values to a multiple of `step`.
    pub fn step(mut self, step: f32) -> Self {
        self.step = Some(step);
        self
    }

    /// Track length in px (default 200).
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Shows the floating [`RollingText`] value bubbles while pressing/dragging or focused (default `true`).
    pub fn bubble(mut self, show: bool) -> Self {
        self.bubble = show;
        self
    }

    /// Keeps both value bubbles always visible (useful for galleries and screenshots; default `false`).
    pub fn bubble_always(mut self, always: bool) -> Self {
        self.bubble_always = always;
        self
    }

    /// Custom formatter for both value bubbles.
    pub fn format(mut self, f: impl Fn(f32) -> SharedString + 'static) -> Self {
        self.format = Some(Rc::new(f));
        self
    }

    /// Disables both thumbs (`0.38` opacity, ignores pointer, drag, and keyboard focus).
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus: each thumb (`<id>-0` and `<id>-1`) is a tab stop with `MkSlider` keys.
    /// On by default; disabled range sliders or ones without `on_change` are never focusable.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn on_change(mut self, f: impl Fn(f32, f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    fn fraction(&self, v: f32) -> f32 {
        ((v - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
    }
}

impl RenderOnce for RangeSlider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ring = self.theme.focus_ring();
        let (min, max, min_gap, step, width, disabled) = (
            self.min,
            self.max,
            self.min_gap,
            self.step,
            self.width,
            self.disabled,
        );
        let start_val = self.start.clamp(min, max);
        let end_val = self.end.clamp(start_val, max);
        let ts = self.fraction(start_val);
        let te = self.fraction(end_val);
        let inner_w = (width - KNOB).max(0.0);
        let at = motion::now();

        let id = self.id.clone();
        let drag_id = self.id.clone();
        let root_id = ElementId::from(self.id.clone());
        let thumb0_id = ElementId::NamedInteger(self.id.clone(), 0);
        let thumb1_id = ElementId::NamedInteger(self.id.clone(), 1);
        let can_focus = !disabled && self.focusable && self.on_change.is_some();
        let focus0 = can_focus.then(|| focus::handle(window, cx, &thumb0_id));
        let focus1 = can_focus.then(|| focus::handle(window, cx, &thumb1_id));
        let focused0 = focus0.as_ref().is_some_and(|h| h.is_focused(window));
        let focused1 = focus1.as_ref().is_some_and(|h| h.is_focused(window));

        let fmt0 = format_with(self.format.as_ref(), start_val, min, max, step);
        let fmt1 = format_with(self.format.as_ref(), end_val, min, max, step);
        let state_key = ElementId::NamedChild(
            Box::new(root_id.clone()),
            SharedString::new_static("mk-range-slider-state"),
        );
        let initial_show = self.bubble && self.bubble_always;
        let theme = self.theme;
        let state_entity = window.use_keyed_state(state_key, cx, |_, _| RangeSliderState {
            active_thumb: None,
            dragging: false,
            thumb_scales: [Tween::new(1.0), Tween::new(1.0)],
            shown: [Tween::new(ts), Tween::new(te)],
            nudged_at: [None, None],
            bubbles: [
                BubbleState::new(fmt0.as_ref(), initial_show, &theme),
                BubbleState::new(fmt1.as_ref(), initial_show, &theme),
            ],
        });
        let has_drag = cx.has_active_drag();
        let (active_thumb, shown, thumb_scales, bubble0, bubble1) =
            state_entity.update(cx, |s, _| {
                if s.dragging && !has_drag {
                    s.dragging = false;
                    s.active_thumb = None;
                }
                let held = (!disabled).then_some(s.active_thumb).flatten();
                let mut shown = [0.0_f32; 2];
                for (i, (slot, target)) in s.shown.iter_mut().zip([ts, te]).enumerate() {
                    glide_to(slot, target, held == Some(i));
                    shown[i] = slot.tick(window);
                }
                let mut scales = [1.0_f32; 2];
                for (i, slot) in s.thumb_scales.iter_mut().enumerate() {
                    let grabbed =
                        !disabled && s.active_thumb == Some(i) && !motion::reduced_motion();
                    slot.to(
                        if grabbed { THUMB_GRAB_SCALE } else { 1.0 },
                        if grabbed {
                            THUMB_GROW_IN
                        } else {
                            THUMB_GROW_OUT
                        },
                        ease::CLICK,
                    );
                    let nudge = nudge_scale_at(s.nudged_at[i], at);
                    if nudge != 1.0 {
                        motion::request_frame(window);
                    }
                    scales[i] = slot.tick(window) * nudge;
                }
                if !self.bubble {
                    return (s.active_thumb, shown, scales, None, None);
                }
                let show0 =
                    self.bubble_always || (!disabled && (s.active_thumb == Some(0) || focused0));
                let show1 =
                    self.bubble_always || (!disabled && (s.active_thumb == Some(1) || focused1));
                let b0 = s.bubbles[0].sync_and_render(fmt0.as_ref(), show0, &self.theme, window);
                let b1 = s.bubbles[1].sync_and_render(fmt1.as_ref(), show1, &self.theme, window);
                (s.active_thumb, shown, scales, b0, b1)
            });
        let start_cx = KNOB / 2.0 + inner_w * shown[0];
        let end_cx = KNOB / 2.0 + inner_w * shown[1];

        let on_change = self.on_change;
        let emit_key = |thumb: usize| {
            let on_change = on_change.clone();
            let st = state_entity.clone();
            let cur = if thumb == 0 { start_val } else { end_val };
            move |delta: f32, to: Option<f32>, window: &mut Window, cx: &mut App| {
                let raw = to.unwrap_or_else(|| slider_key_value(cur, min, max, step, delta));
                let (ns, ne) = range_clamp(thumb, raw, start_val, end_val, min, max, min_gap, step);
                if (ns, ne) != (start_val, end_val) {
                    nudge(cx, &st, |s: &mut RangeSliderState, at| {
                        s.nudged_at[thumb] = Some(at);
                    });
                }
                if let Some(f) = &on_change {
                    f(ns, ne, window, cx);
                }
            }
        };

        let make_thumb = |thumb: usize,
                          thumb_id: ElementId,
                          focus_handle: Option<gpui::FocusHandle>,
                          center_x: f32,
                          scale: f32| {
            let k = emit_key(thumb);
            let (k_dec, k_inc, k_pgd, k_pgu, k_min, k_max) =
                (k.clone(), k.clone(), k.clone(), k.clone(), k.clone(), k);
            let knob_d = KNOB * scale;
            let inner =
                thumb_visual(&self.theme, scale)
                    .id(thumb_id.clone())
                    .when(!disabled, |d| {
                        d.key_context(SLIDER_CONTEXT)
                            .on_action(move |_: &SliderDecrease, w, cx| k_dec(-1.0, None, w, cx))
                            .on_action(move |_: &SliderIncrease, w, cx| k_inc(1.0, None, w, cx))
                            .on_action(move |_: &SliderPageDown, w, cx| k_pgd(-10.0, None, w, cx))
                            .on_action(move |_: &SliderPageUp, w, cx| k_pgu(10.0, None, w, cx))
                            .on_action(move |_: &SliderMin, w, cx| k_min(0.0, Some(min), w, cx))
                            .on_action(move |_: &SliderMax, w, cx| k_max(0.0, Some(max), w, cx))
                    });
            // `focus::wire` forces `.relative()`, so an outer wrapper carries `.absolute()`.
            div()
                .absolute()
                .left(px(center_x - knob_d * 0.5))
                .top(px((HEIGHT - knob_d) * 0.5))
                .size(px(knob_d))
                .child(focus::wire(
                    inner,
                    focus_handle,
                    &thumb_id,
                    knob_d / 2.0,
                    ring,
                ))
        };

        let t0 = make_thumb(0, thumb0_id, focus0, start_cx, thumb_scales[0]);
        let t1 = make_thumb(1, thumb1_id, focus1, end_cx, thumb_scales[1]);
        let raise_first = active_thumb == Some(0) || (focused0 && !focused1);
        let thumbs = if raise_first { [t1, t0] } else { [t0, t1] };

        let bounds_cell = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let down_bounds = bounds_cell.clone();
        let st_down = state_entity.clone();
        let st_up = state_entity.clone();
        let st_up_out = state_entity.clone();
        let st_drag = state_entity;
        let on_change_down = on_change.clone();
        let on_change_move = on_change;

        let root_sel = root_id.to_string();
        let probe_id = root_sel.clone();
        let el = div()
            .id(root_id)
            .debug_selector(move || root_sel)
            .block_mouse_except_scroll()
            .w(px(width))
            .h(px(HEIGHT))
            .flex_none()
            .relative()
            .when(disabled, |d| d.opacity(DISABLED_OPACITY))
            .when(!disabled, |d| d.cursor_pointer())
            .child(
                canvas(move |b, _, _| bounds_cell.set(b), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            // Track (`--mk-surface-4`).
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px((HEIGHT - TRACK_H) / 2.0))
                    .h(px(TRACK_H))
                    .rounded_full()
                    .bg(rgb(self.theme.mk_roles().surface_4)),
            )
            // Filled span between thumb centers (`--mk-accent`).
            .when(end_cx > start_cx, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(start_cx))
                        .top(px((HEIGHT - TRACK_H) / 2.0))
                        .h(px(TRACK_H))
                        .w(px(end_cx - start_cx))
                        .rounded_full()
                        .bg(c.accent),
                )
            })
            // Thumbs (keep active/focused thumb on top when coinciding).
            .children(thumbs)
            // Bubbles.
            .when_some(bubble0, |d, b| {
                d.child(bubble_anchor(start_cx, thumb_scales[0], b))
            })
            .when_some(bubble1, |d, b| {
                d.child(bubble_anchor(end_cx, thumb_scales[1], b))
            })
            .when(!disabled, |d| {
                d.on_mouse_down(MouseButton::Left, move |e, window, cx| {
                    let b = down_bounds.get();
                    let raw = slider_value(
                        f32::from(e.position.x) - KNOB / 2.0,
                        f32::from(b.left()),
                        f32::from(b.size.width) - KNOB,
                        min,
                        max,
                        step,
                        None,
                    );
                    let thumb = range_pick_thumb(raw, start_val, end_val);
                    st_down.update(cx, |s, _| s.active_thumb = Some(thumb));
                    window.refresh();
                    if let Some(f) = &on_change_down {
                        let (ns, ne) =
                            range_clamp(thumb, raw, start_val, end_val, min, max, min_gap, step);
                        f(ns, ne, window, cx);
                    }
                })
                .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                    st_up.update(cx, |s, _| {
                        s.active_thumb = None;
                        s.dragging = false;
                    });
                    window.refresh();
                })
                .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                    st_up_out.update(cx, |s, _| {
                        s.active_thumb = None;
                        s.dragging = false;
                    });
                    window.refresh();
                })
                .on_drag(RangeSliderDrag(drag_id), |_, _, _, cx| {
                    cx.new(|_| DragGhost)
                })
                .on_drag_move::<RangeSliderDrag>(move |ev, window, cx| {
                    if ev.drag(cx).0 == id {
                        let b = ev.bounds;
                        let raw = slider_value(
                            f32::from(ev.event.position.x) - KNOB / 2.0,
                            f32::from(b.left()),
                            f32::from(b.size.width) - KNOB,
                            min,
                            max,
                            step,
                            None,
                        );
                        let thumb = st_drag.update(cx, |s, _| {
                            let thumb = s
                                .active_thumb
                                .unwrap_or_else(|| range_pick_thumb(raw, start_val, end_val));
                            s.active_thumb = Some(thumb);
                            s.dragging = true;
                            thumb
                        });
                        if let Some(f) = &on_change_move {
                            let (ns, ne) = range_clamp(
                                thumb, raw, start_val, end_val, min, max, min_gap, step,
                            );
                            f(ns, ne, window, cx);
                        }
                    }
                })
            });
        crate::layout_probe::mark(el, crate::layout_probe::BoxKind::Widget, probe_id, false)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gpui::{Context, Modifiers, MouseButton, MouseDownEvent, Render, TestAppContext, point};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing as mtest;
    use crate::testing;

    #[test]
    fn slider_maps_pointer_to_range() {
        let v = |x| slider_value(x, 100.0, 200.0, 0.0, 10.0, None, None);
        assert_eq!(v(100.0), 0.0);
        assert_eq!(v(300.0), 10.0);
        assert_eq!(v(200.0), 5.0);
        assert_eq!(v(0.0), 0.0, "clamped left");
        assert_eq!(v(999.0), 10.0, "clamped right");
    }

    #[test]
    fn slider_keys_step_clamp_and_round() {
        // Free slider: 5 % of the range per key press.
        assert_eq!(slider_key_value(50.0, 0.0, 100.0, None, 1.0), 55.0);
        assert_eq!(
            slider_key_value(50.0, 0.0, 100.0, None, -10.0),
            0.0,
            "page down clamps"
        );
        assert_eq!(
            slider_key_value(98.0, 0.0, 100.0, None, 1.0),
            100.0,
            "clamps at the end"
        );
        // Stepped slider: exactly one step, on the grid.
        assert_eq!(slider_key_value(20.0, 0.0, 100.0, Some(10.0), 1.0), 30.0);
        assert_eq!(slider_key_value(23.0, 0.0, 100.0, Some(10.0), -1.0), 10.0);
    }

    #[test]
    fn slider_steps_and_snaps_to_default() {
        let stepped = slider_value(137.0, 100.0, 200.0, 0.0, 100.0, Some(10.0), None);
        assert_eq!(stepped, 20.0);
        // 61.0 is within 2 % of the default 60 -> snaps.
        let snapped = slider_value(
            100.0 + 200.0 * 0.61,
            100.0,
            200.0,
            0.0,
            100.0,
            None,
            Some(60.0),
        );
        assert_eq!(snapped, 60.0);
        let free = slider_value(
            100.0 + 200.0 * 0.70,
            100.0,
            200.0,
            0.0,
            100.0,
            None,
            Some(60.0),
        );
        assert!((free - 70.0).abs() < 1e-3);
    }

    #[test]
    fn range_pick_thumb_chooses_nearest_and_breaks_ties() {
        assert_eq!(range_pick_thumb(10.0, 20.0, 80.0), 0);
        assert_eq!(range_pick_thumb(40.0, 20.0, 80.0), 0);
        assert_eq!(range_pick_thumb(60.0, 20.0, 80.0), 1);
        assert_eq!(range_pick_thumb(90.0, 20.0, 80.0), 1);
        assert_eq!(
            range_pick_thumb(50.0, 20.0, 80.0),
            0,
            "midpoint picks start"
        );
        // Overlapping thumbs: clicking right picks end, clicking left picks start.
        assert_eq!(range_pick_thumb(70.0, 50.0, 50.0), 1);
        assert_eq!(range_pick_thumb(30.0, 50.0, 50.0), 0);
    }

    #[test]
    fn range_clamp_prevents_crossing_and_respects_min_gap_and_step() {
        // Without min_gap: thumbs clamp at each other.
        assert_eq!(
            range_clamp(0, 80.0, 20.0, 60.0, 0.0, 100.0, 0.0, None),
            (60.0, 60.0)
        );
        assert_eq!(
            range_clamp(1, 10.0, 20.0, 60.0, 0.0, 100.0, 0.0, None),
            (20.0, 20.0)
        );
        // With min_gap = 15 and step = 5.
        assert_eq!(
            range_clamp(0, 52.0, 20.0, 60.0, 0.0, 100.0, 15.0, Some(5.0)),
            (45.0, 60.0)
        );
        assert_eq!(
            range_clamp(1, 28.0, 20.0, 60.0, 0.0, 100.0, 15.0, Some(5.0)),
            (20.0, 35.0)
        );
        // Bounds clamping.
        assert_eq!(
            range_clamp(0, -10.0, 20.0, 60.0, 0.0, 100.0, 10.0, None),
            (0.0, 60.0)
        );
        assert_eq!(
            range_clamp(1, 150.0, 20.0, 60.0, 0.0, 100.0, 10.0, None),
            (20.0, 100.0)
        );
    }

    #[test]
    fn default_formatter_adapts_precision() {
        assert_eq!(default_format(60.0, 0.0, 100.0, Some(1.0)), "60");
        assert_eq!(default_format(42.0, 0.0, 100.0, None), "42");
        assert_eq!(default_format(2.5, 0.0, 10.0, Some(0.5)), "2.5");
        assert_eq!(default_format(0.3, 0.0, 1.0, None), "0.30");
        assert_eq!(default_format(-0.001, -10.0, 10.0, Some(1.0)), "0");
    }

    #[test]
    fn origin_crossed_detects_crossing_and_arrival() {
        assert!(!origin_crossed(10.0, 20.0, 0.0), "same side");
        assert!(origin_crossed(-5.0, 5.0, 0.0), "crosses upward");
        assert!(origin_crossed(5.0, -5.0, 0.0), "crosses downward");
        assert!(origin_crossed(10.0, 0.0, 0.0), "arrives at origin");
        assert!(
            !origin_crossed(0.0, 10.0, 0.0),
            "leaving origin does not pop"
        );
        assert!(!origin_crossed(0.0, 0.0, 0.0));
        // Origin not at zero.
        assert!(origin_crossed(40.0, 60.0, 50.0));
    }

    #[test]
    fn origin_bump_starts_above_one_and_settles() {
        let at = Instant::now();
        assert_eq!(origin_bump_scale_at(None, at), 1.0);
        let s = origin_bump_scale_at(Some(at), at);
        assert!((s - ORIGIN_BUMP_SCALE).abs() < 1e-4, "starts at 1.8");
        let s = origin_bump_scale_at(Some(at), at + ORIGIN_BUMP);
        assert_eq!(s, 1.0, "settles at 1 after 0.5 s");
    }

    type BuildFn = Box<dyn Fn(&mut Window, &mut Context<Host>) -> AnyElement>;
    use gpui::AnyElement;

    struct Host {
        build: BuildFn,
    }

    impl Render for Host {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(400.0))
                .p(px(24.0))
                .child((self.build)(window, cx))
        }
    }

    fn open_host(
        cx: &mut TestAppContext,
        build: impl Fn(&mut Window, &mut Context<Host>) -> AnyElement + 'static,
    ) -> (gpui::Entity<Host>, &mut gpui::VisualTestContext) {
        testing::open_window(cx, |_, _| Host {
            build: Box::new(build),
        })
    }

    #[gpui::test]
    fn slider_double_click_restores_default_and_settles_to_idle(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let v = Rc::new(Cell::new(20.0f32));
        let vv = v.clone();
        let (_h, vcx) = open_host(cx, move |_, _| {
            let v2 = vv.clone();
            Slider::new("sl-dbl", &t)
                .range(0.0, 100.0)
                .value(vv.get())
                .default_value(60.0)
                .step(1.0)
                .on_change(move |x, w, _| {
                    v2.set(x);
                    w.refresh();
                })
                .into_any_element()
        });
        // First paint at rest: 0 frames requested.
        mtest::assert_idle(vcx);

        let b = testing::bounds_of(vcx, "sl-dbl").expect("slider bounds");
        vcx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: point(b.left() + px(20.0), b.center().y),
            modifiers: Modifiers::none(),
            click_count: 2,
            first_mouse: false,
        });
        vcx.run_until_parked();
        assert_eq!(v.get(), 60.0, "double click restores default_value");

        // Release mouse and let bubble fade settle -> 0 frames at rest.
        vcx.simulate_mouse_up(
            point(b.left() + px(20.0), b.center().y),
            MouseButton::Left,
            Modifiers::none(),
        );
        vcx.run_until_parked();
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn slider_disabled_ignores_keyboard_and_pointer(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let v = Rc::new(Cell::new(40.0f32));
        let vv = v.clone();
        let (_h, vcx) = open_host(cx, move |_, _| {
            let v2 = vv.clone();
            Slider::new("sl-off", &t)
                .range(0.0, 100.0)
                .value(vv.get())
                .disabled(true)
                .on_change(move |x, w, _| {
                    v2.set(x);
                    w.refresh();
                })
                .into_any_element()
        });
        mtest::assert_idle(vcx);
        testing::press(vcx, "tab right");
        assert_eq!(v.get(), 40.0, "disabled slider is not focusable");
        testing::click_id(vcx, "sl-off");
        assert_eq!(v.get(), 40.0, "disabled slider ignores pointer");
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn slider_bubble_and_rolling_text_settle_and_respect_reduced_motion(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let v = Rc::new(Cell::new(50.0f32));
        let vv = v.clone();
        let (_h, vcx) = open_host(cx, move |_, _| {
            let v2 = vv.clone();
            Slider::new("sl-bub", &t)
                .range(0.0, 100.0)
                .step(5.0)
                .value(vv.get())
                .on_change(move |x, w, _| {
                    v2.set(x);
                    w.refresh();
                })
                .into_any_element()
        });
        mtest::assert_idle(vcx);

        // Tab focuses the slider, showing the bubble and rolling on arrow keys.
        testing::press(vcx, "tab right");
        assert_eq!(v.get(), 55.0);
        mtest::settle(vcx);
        mtest::assert_idle(vcx);

        // Under reduced motion, updates settle immediately with 0 extra frames.
        let _reduced = mtest::reduced_motion_override(true);
        testing::press(vcx, "right");
        assert_eq!(v.get(), 60.0);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn slider_with_origin_keys_glide_and_settle_idle(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let v = Rc::new(Cell::new(-40.0f32));
        let vv = v.clone();
        let (_h, vcx) = open_host(cx, move |_, _| {
            let v2 = vv.clone();
            Slider::new("sl-origin", &t)
                .range(-100.0, 100.0)
                .value(vv.get())
                .origin(0.0)
                .step(10.0)
                .on_change(move |x, w, _| {
                    v2.set(x);
                    w.refresh();
                })
                .into_any_element()
        });
        mtest::assert_idle(vcx);

        // Tab focuses; four steps from -40 reach the origin (pop) and then +10.
        testing::press(vcx, "tab right");
        assert_eq!(v.get(), -30.0);
        testing::press(vcx, "right right right right");
        assert_eq!(v.get(), 10.0, "crossed the origin");
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn range_slider_keys_on_both_thumbs_never_cross_and_settle(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let pair = Rc::new(Cell::new((40.0f32, 60.0f32)));
        let pp = pair.clone();
        let (_h, vcx) = open_host(cx, move |_, _| {
            let p2 = pp.clone();
            let (s, e) = pp.get();
            RangeSlider::new("rs-keys", &t)
                .range(0.0, 100.0)
                .values(s, e)
                .min_gap(10.0)
                .step(5.0)
                .on_change(move |ns, ne, w, _| {
                    p2.set((ns, ne));
                    w.refresh();
                })
                .into_any_element()
        });
        mtest::assert_idle(vcx);

        // First Tab stop = start thumb (<id>-0). End clamps at end - min_gap = 50.
        testing::press(vcx, "tab right");
        assert_eq!(pair.get(), (45.0, 60.0));
        testing::press(vcx, "end");
        assert_eq!(pair.get(), (50.0, 60.0), "start thumb respects min_gap");

        // Second Tab stop = end thumb (<id>-1). Home clamps at start + min_gap = 60.
        testing::press(vcx, "tab right");
        assert_eq!(pair.get(), (50.0, 65.0));
        testing::press(vcx, "home");
        assert_eq!(pair.get(), (50.0, 60.0), "end thumb respects min_gap");

        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn range_slider_disabled_and_layout_audit(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let pair = Rc::new(Cell::new((25.0f32, 75.0f32)));
        let pp = pair.clone();
        let (_h, vcx) = testing::open_window(cx, move |_, _| Host {
            build: Box::new(move |_, _| {
                let p2 = pp.clone();
                let (s, e) = pp.get();
                let root = div()
                    .w(px(340.0))
                    .p(px(24.0))
                    .pt(px(40.0))
                    .flex()
                    .flex_col()
                    .gap(px(28.0))
                    .child(
                        Slider::new("sl-audit", &t)
                            .range(0.0, 100.0)
                            .value(50.0)
                            .step(1.0)
                            .width(240.0)
                            .bubble(true)
                            .bubble_always(true)
                            .format(|v| format!("{v:.0}%").into()),
                    )
                    .child(
                        RangeSlider::new("rs-audit", &t)
                            .range(0.0, 100.0)
                            .values(s, e)
                            .step(5.0)
                            .width(240.0)
                            .bubble(true)
                            .bubble_always(true)
                            .format(|v| format!("{v:.0} €").into())
                            .on_change(move |ns, ne, w, _| {
                                p2.set((ns, ne));
                                w.refresh();
                            }),
                    )
                    .child(
                        RangeSlider::new("rs-off", &t)
                            .range(0.0, 100.0)
                            .values(20.0, 80.0)
                            .disabled(true)
                            .focusable(false)
                            .bubble(false)
                            .width(240.0)
                            .on_change(move |_, _, _, _| {}),
                    );
                mark(root, BoxKind::Region, "root", false).into_any_element()
            }),
        });

        let frame = measure(vcx, 420.0, 320.0);
        let mut bad = Vec::new();
        let at = |what: &str| what.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "layout audit failed: {bad:?}");
        mtest::assert_idle(vcx);

        // Disabled range slider ignores click on rs-off.
        testing::click_id(vcx, "rs-off");
        assert_eq!(pair.get(), (25.0, 75.0));

        // Pointer click near the start thumb moves start; click near end moves end.
        let b = testing::bounds_of(vcx, "rs-audit").expect("rs-audit bounds");
        let left_click = point(
            b.left() + px(KNOB / 2.0 + (240.0 - KNOB) * 0.10),
            b.center().y,
        );
        testing::click_at(vcx, left_click);
        vcx.run_until_parked();
        assert_eq!(pair.get(), (10.0, 75.0));

        let right_click = point(
            b.left() + px(KNOB / 2.0 + (240.0 - KNOB) * 0.90),
            b.center().y,
        );
        testing::click_at(vcx, right_click);
        vcx.run_until_parked();
        assert_eq!(pair.get(), (10.0, 90.0));

        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn slider_grab_grows_thumb_and_pops_bubble_then_settles_idle(cx: &mut TestAppContext) {
        let _r = mtest::reduced_motion_override(false);
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let v = Rc::new(Cell::new(50.0f32));
        let vv = v;
        let (_h, vcx) = open_host(cx, move |_, _| {
            let v2 = vv.clone();
            Slider::new("sl-grab", &t)
                .range(0.0, 100.0)
                .value(vv.get())
                .step(1.0)
                .on_change(move |x, w, _| {
                    v2.set(x);
                    w.refresh();
                })
                .into_any_element()
        });
        mtest::assert_idle(vcx);

        let b = testing::bounds_of(vcx, "sl-grab").expect("slider bounds");
        let pos = b.center();
        vcx.simulate_mouse_down(pos, MouseButton::Left, Modifiers::none());
        let probe = mtest::FrameProbe::start();
        mtest::render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "grabbing thumb requests frames for CLICK growth and POP bubble"
        );

        vcx.simulate_mouse_up(pos, MouseButton::Left, Modifiers::none());
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[test]
    fn web_metrics_and_curves() {
        // `range-slider.css`: thumb 1.5rem, track 8px, row 2.75rem, dot inset 30 %.
        assert_eq!((KNOB, TRACK_H, HEIGHT), (24.0, 8.0, 44.0));
        assert!((DOT - 9.6).abs() < 1e-4);
        // `engine.ts:205`: glide 0.5 s, drag 0.14 s.
        assert_eq!(GLIDE_DURATION, Duration::from_millis(500));
        assert_eq!(DRAG_DURATION, Duration::from_millis(140));
    }

    #[test]
    fn key_nudge_starts_at_118_and_returns_to_1_in_450_ms() {
        let _r = mtest::reduced_motion_override(false);
        let t0 = motion::now();
        assert_eq!(nudge_scale_at(None, t0), 1.0);
        assert!((nudge_scale_at(Some(t0), t0) - 1.18).abs() < 1e-4);
        assert_eq!(nudge_scale_at(Some(t0), t0 + THUMB_NUDGE), 1.0);
    }

    #[test]
    fn glide_is_tight_while_dragging_and_swatch_otherwise() {
        let _r = mtest::reduced_motion_override(false);
        let _clock = mtest::freeze_clock();
        let t0 = motion::now();
        let mut shown = Tween::new(0.0_f32);
        glide_to(&mut shown, 1.0, true);
        assert!(!shown.is_running_at(t0 + DRAG_DURATION));
        let mut shown = Tween::new(0.0_f32);
        glide_to(&mut shown, 1.0, false);
        assert!(shown.is_running_at(t0 + DRAG_DURATION));
        assert!(!shown.is_running_at(t0 + GLIDE_DURATION));
    }

    #[gpui::test]
    fn key_step_glides_the_thumb_then_settles_idle(cx: &mut TestAppContext) {
        let _r = mtest::reduced_motion_override(false);
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let v = Rc::new(Cell::new(20.0f32));
        let vv = v.clone();
        let (_h, vcx) = open_host(cx, move |_, _| {
            let v2 = vv.clone();
            Slider::new("sl-glide", &t)
                .range(0.0, 100.0)
                .value(vv.get())
                .step(10.0)
                .on_change(move |x, w, _| {
                    v2.set(x);
                    w.refresh();
                })
                .into_any_element()
        });
        mtest::assert_idle(vcx);
        testing::press(vcx, "tab right");
        assert_eq!(v.get(), 30.0);
        let probe = mtest::FrameProbe::start();
        mtest::render_frame(vcx);
        assert!(probe.requested() > 0, "the thumb glides and nudges");
        // Blur so the bubble hides, then everything settles.
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }
}
