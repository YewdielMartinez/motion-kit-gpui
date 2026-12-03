//! `Slider` and `RangeSlider`: horizontal continuous or stepped range inputs.
//!
//! # Differences from the web
//!
//! The web `.mk-range-slider` value bubble uses `backdrop-filter: blur(16px)`; GPUI has no
//! per-element background blur, so the bubble follows `teoria-de-diseno.md` §6.2 (`glass_inverse`
//! at [`GLASS_INVERSE_ALPHA`](mk_theme::palette::GLASS_INVERSE_ALPHA) 0.86 with a 1 px `bg` 30 %
//! bevel border and [`elevation::shadow`]). The control height is desktop-dense (`24 px` with an
//! `18 px` thumb and `6 px` track) instead of the web's `44 px` touch target.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Bounds, Div, ElementId, Empty, FontWeight, IntoElement, MouseButton, Pixels, RenderOnce,
    Rgba, SharedString, Window, actions, canvas, div, prelude::*, px,
};
use mk_theme::palette::GLASS_INVERSE_ALPHA;
use mk_theme::{Theme, rgb};

use crate::focus;
use crate::motion::{
    self, DISABLED_OPACITY, Interaction, RollingText, Tween, ease, elevation, state_layer,
};

type FloatFn = dyn Fn(f32, &mut Window, &mut App) + 'static;
type RangeFn = dyn Fn(f32, f32, &mut Window, &mut App) + 'static;
type FormatFn = dyn Fn(f32) -> SharedString + 'static;

const KNOB: f32 = 18.0;
const TRACK_H: f32 = 6.0;
const HEIGHT: f32 = 24.0;
const DOT: f32 = 6.0;
const THUMB_GRAB_SCALE: f32 = 1.22;
const THUMB_GROW_IN: Duration = Duration::from_millis(350);
const THUMB_GROW_OUT: Duration = Duration::from_millis(500);
const BUBBLE_POP_IN: Duration = Duration::from_millis(300);
const BUBBLE_POP_OUT: Duration = Duration::from_millis(200);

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

struct BubbleState {
    rolling: RollingText,
    pop: Tween<f32>,
}

impl BubbleState {
    fn new(initial_text: &str, visible: bool) -> Self {
        Self {
            rolling: RollingText::new(initial_text),
            pop: Tween::new(if visible { 1.0 } else { 0.0 }),
        }
    }

    fn sync_and_render(
        &mut self,
        text: &str,
        should_show: bool,
        theme: &Theme,
        window: &Window,
    ) -> Option<(f32, Div)> {
        if should_show {
            self.pop.to(1.0, BUBBLE_POP_IN, ease::POP);
        } else {
            self.pop.to(0.0, BUBBLE_POP_OUT, ease::CLOSE);
        }
        let p = self.pop.tick(window);
        let alpha = p.clamp(0.0, 1.0);
        if alpha <= 0.0 && !should_show {
            self.rolling.jump_to(text);
            return None;
        }
        let roles = theme.mk_roles();
        let ty = theme.typography;
        let old = std::mem::replace(&mut self.rolling, RollingText::new(""));
        self.rolling = old
            .font_family(ty.ui_family)
            .text_size(px(ty.ui_size_sm))
            .line_height(px(16.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(roles.on_glass_inverse));
        self.rolling.set(text);
        if alpha <= 0.0 {
            return None;
        }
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

fn bubble_anchor(center_x: f32, (y_offset, bubble): (f32, Div)) -> Div {
    div()
        .absolute()
        .left(px(center_x))
        .bottom(px(HEIGHT + 4.0 - y_offset))
        .w(px(0.0))
        .flex()
        .flex_row()
        .justify_center()
        .child(bubble)
}

fn thumb_visual(theme: &Theme, disabled: bool, pressed: bool, scale: f32) -> Div {
    let c = theme.colors;
    let ring = theme.focus_ring();
    let base = c.surface_0;
    let rest_bg = if pressed && !disabled {
        state_layer(c.text, base, Interaction::Press)
    } else {
        base
    };
    let hover_bg = state_layer(c.text, base, Interaction::Hover);
    let knob_d = (KNOB * scale).max(KNOB * 0.8);
    let dot_d = (DOT * scale).max(DOT * 0.8);
    div()
        .size(px(knob_d))
        .rounded_full()
        .bg(rest_bg)
        .border_1()
        .border_color(c.outline_soft)
        .shadow(elevation::shadow_soft(theme))
        .flex()
        .items_center()
        .justify_center()
        .when(!disabled && !pressed, |d| d.hover(move |s| s.bg(hover_bg)))
        .child(div().size(px(dot_d)).rounded_full().bg(ring))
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
        let state_entity = window.use_keyed_state(state_key, cx, |_, _| SliderState {
            pressed: false,
            dragging: false,
            thumb_scale: Tween::new(1.0),
            bubble: BubbleState::new(formatted.as_ref(), initial_show),
        });
        let has_drag = cx.has_active_drag();
        let (is_pressed, thumb_scale, bubble_el) = state_entity.update(cx, |s, _| {
            if s.dragging && !has_drag {
                s.dragging = false;
                s.pressed = false;
            }
            let pressed = !disabled && (s.pressed || s.dragging);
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
            let thumb_scale = s.thumb_scale.tick(window);
            let should_show =
                self.bubble && (self.bubble_always || pressed || (!disabled && is_focused));
            let bubble = if self.bubble {
                s.bubble
                    .sync_and_render(formatted.as_ref(), should_show, &self.theme, window)
            } else {
                None
            };
            (pressed, thumb_scale, bubble)
        });

        let on_change = self.on_change;
        let value = self.value;
        let key = {
            let on_change = on_change.clone();
            move |delta: f32, to: Option<f32>, window: &mut Window, cx: &mut App| {
                if let Some(f) = &on_change {
                    f(
                        to.unwrap_or_else(|| slider_key_value(value, min, max, step, delta)),
                        window,
                        cx,
                    );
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
        let thumb_left = inner_w * t;
        let thumb_cx = KNOB / 2.0 + thumb_left;
        let fill_w = if t > 0.0 { thumb_cx } else { 0.0 };

        let st_down = state_entity.clone();
        let st_up = state_entity.clone();
        let st_up_out = state_entity.clone();
        let st_drag = state_entity;

        let el = div()
            .id(el_id.clone())
            .occlude()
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
            // Track.
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px((HEIGHT - TRACK_H) / 2.0))
                    .h(px(TRACK_H))
                    .rounded_full()
                    .bg(c.surface_3),
            )
            // Filled span.
            .when(fill_w > 0.0, |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px((HEIGHT - TRACK_H) / 2.0))
                        .h(px(TRACK_H))
                        .w(px(fill_w))
                        .rounded_full()
                        .bg(ring),
                )
            })
            // Default mark.
            .when_some(default_t, |d, dt| {
                d.child(
                    div()
                        .absolute()
                        .left(px(KNOB / 2.0 + inner_w * dt - 1.0))
                        .top(px(2.0))
                        .w(px(2.0))
                        .h(px(5.0))
                        .rounded(px(1.0))
                        .bg(c.outline),
                )
            })
            // Thumb.
            .child({
                let knob_d = (KNOB * thumb_scale).max(KNOB * 0.8);
                thumb_visual(&self.theme, disabled, is_pressed, thumb_scale)
                    .absolute()
                    .left(px(thumb_cx - knob_d * 0.5))
                    .top(px((HEIGHT - knob_d) * 0.5))
            })
            // Value bubble.
            .when_some(bubble_el, |d, b| d.child(bubble_anchor(thumb_cx, b)))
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

/// Payload of a range slider drag; identifies which range slider owns it.
struct RangeSliderDrag(SharedString);

struct RangeSliderState {
    active_thumb: Option<usize>,
    dragging: bool,
    thumb_scales: [Tween<f32>; 2],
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
        let start_left = inner_w * ts;
        let end_left = inner_w * te;
        let start_cx = KNOB / 2.0 + start_left;
        let end_cx = KNOB / 2.0 + end_left;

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
        let state_entity = window.use_keyed_state(state_key, cx, |_, _| RangeSliderState {
            active_thumb: None,
            dragging: false,
            thumb_scales: [Tween::new(1.0), Tween::new(1.0)],
            bubbles: [
                BubbleState::new(fmt0.as_ref(), initial_show),
                BubbleState::new(fmt1.as_ref(), initial_show),
            ],
        });
        let has_drag = cx.has_active_drag();
        let (active_thumb, thumb_scales, bubble0, bubble1) = state_entity.update(cx, |s, _| {
            if s.dragging && !has_drag {
                s.dragging = false;
                s.active_thumb = None;
            }
            let mut scales = [1.0_f32; 2];
            for (i, slot) in s.thumb_scales.iter_mut().enumerate() {
                let grabbed = !disabled && s.active_thumb == Some(i) && !motion::reduced_motion();
                slot.to(
                    if grabbed { THUMB_GRAB_SCALE } else { 1.0 },
                    if grabbed {
                        THUMB_GROW_IN
                    } else {
                        THUMB_GROW_OUT
                    },
                    ease::CLICK,
                );
                scales[i] = slot.tick(window);
            }
            if !self.bubble {
                return (s.active_thumb, scales, None, None);
            }
            let show0 =
                self.bubble_always || (!disabled && (s.active_thumb == Some(0) || focused0));
            let show1 =
                self.bubble_always || (!disabled && (s.active_thumb == Some(1) || focused1));
            let b0 = s.bubbles[0].sync_and_render(fmt0.as_ref(), show0, &self.theme, window);
            let b1 = s.bubbles[1].sync_and_render(fmt1.as_ref(), show1, &self.theme, window);
            (s.active_thumb, scales, b0, b1)
        });

        let on_change = self.on_change;
        let emit_key = |thumb: usize| {
            let on_change = on_change.clone();
            let cur = if thumb == 0 { start_val } else { end_val };
            move |delta: f32, to: Option<f32>, window: &mut Window, cx: &mut App| {
                if let Some(f) = &on_change {
                    let raw = to.unwrap_or_else(|| slider_key_value(cur, min, max, step, delta));
                    let (ns, ne) =
                        range_clamp(thumb, raw, start_val, end_val, min, max, min_gap, step);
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
            let knob_d = (KNOB * scale).max(KNOB * 0.8);
            let inner = thumb_visual(&self.theme, disabled, active_thumb == Some(thumb), scale)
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
            .occlude()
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
            // Track.
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px((HEIGHT - TRACK_H) / 2.0))
                    .h(px(TRACK_H))
                    .rounded_full()
                    .bg(c.surface_3),
            )
            // Filled span between thumb centers.
            .when(end_cx > start_cx, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(start_cx))
                        .top(px((HEIGHT - TRACK_H) / 2.0))
                        .h(px(TRACK_H))
                        .w(px(end_cx - start_cx))
                        .rounded_full()
                        .bg(ring),
                )
            })
            // Thumbs (keep active/focused thumb on top when coinciding).
            .children(thumbs)
            // Bubbles.
            .when_some(bubble0, |d, b| d.child(bubble_anchor(start_cx, b)))
            .when_some(bubble1, |d, b| d.child(bubble_anchor(end_cx, b)))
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
}
