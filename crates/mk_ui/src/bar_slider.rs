//! `BarSlider`: a level control drawn as a bar waveform with a cursor that follows the value. The
//! web `equalizer-slider` (`components/equalizer-slider/engine.ts`, `equalizer-slider.css`, and the
//! shared `shared.ts` renderer).
//!
//! - 76 px `surface-2` track (radius 24) with 12…72 decorative bars inset 14 px / 16 px and 3 px
//!   apart (`equalizer-slider.css:5,18-19`). Bars left of the value are `text`, the rest
//!   `outline-soft` (`:19-20`); each bar that flips state bounces `scaleY .72 -> 1` in 0.35 s
//!   `SWATCH` (`engine.ts:24-29`, approximated as a height change).
//! - The cursor is a 4 px `text` bar inset 16 px (`:9,21`): 54 px at rest, 62 on track hover, 66
//!   while held, all eased 0.35 s `SWATCH` (`:21-23`).
//! - Presets, keys and `set_value` glide the drawn ratio over 0.5 s `SWATCH` and roll the output
//!   number (0.3 s); dragging follows the pointer at once (`shared.ts:90-98`). The header shows the
//!   label and a `surface-2` pill with the value; `ends` shows the formatted min / max (`:3,11,17`).
//!
//! # Differences from the web
//!
//! `press(thumb)` on pointerdown (`shared.ts:127`) and the release `scale 1.12 -> 1` (`:132`) are
//! `transform` animations GPUI cannot apply to a `div`; the held/hover cursor-height easing stands in
//! for the grab feedback. The bars' `background .16s` colour transition (`equalizer-slider.css:19`)
//! is instant. Everything else (geometry, colours, the 0.5 s glide, the rolling number, the disabled
//! 0.4 and the error outline) matches the web.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ElementId, Empty, FontWeight, IntoElement, MouseButton, Pixels, RenderOnce, Rgba,
    SharedString, Window, canvas, div, prelude::*, px,
};
use mk_theme::{Theme, rgb};

use crate::focus::{self, FocusNext, FocusPrev};
use crate::motion::{self, DISABLED_OPACITY, RollingText, Tween, ease};
use crate::slider::{
    SLIDER_CONTEXT, SliderDecrease, SliderIncrease, SliderMax, SliderMin, SliderPageDown,
    SliderPageUp, slider_key_value, slider_value,
};

type FloatFn = dyn Fn(f32, &mut Window, &mut App) + 'static;
type FormatFn = dyn Fn(f32) -> SharedString + 'static;

/// Track height (`[data-mk-equalizer-track] { height: 76px }`).
pub(crate) const TRACK_H: f32 = 76.0;
/// Track corner radius (`border-radius: 24px`).
const TRACK_RADIUS: f32 = 24.0;
/// Wave inset (`inset: 14px 16px`) and cursor inset (`left: calc(16px + …)`).
const WAVE_V: f32 = 14.0;
const WAVE_H: f32 = 16.0;
/// Wave gap (`gap: 3px`).
const BAR_GAP: f32 = 3.0;
/// Default / min / max bar count (`bars` default 40, 12…72) (`engine.ts:17`).
pub(crate) const DEFAULT_BARS: usize = 40;
const MIN_BARS: usize = 12;
const MAX_BARS: usize = 72;
/// Cursor heights at rest / hover / held (`:21-23`).
const THUMB_REST: f32 = 54.0;
const THUMB_HOVER: f32 = 62.0;
const THUMB_HELD: f32 = 66.0;
/// Cursor grow (`transition: height .35s swatch`).
pub(crate) const CURSOR_GROW: Duration = Duration::from_millis(350);
/// Drawn-ratio glide (`duration: 0.5, ease: EASE.swatch`, `shared.ts:97`).
pub(crate) const GLIDE: Duration = Duration::from_millis(500);
/// The number roll (`rollDigits(output, text, dir, 0.3)`) (`shared.ts:90`).
pub(crate) const ROLL: Duration = Duration::from_millis(300);
/// Bar bounce (`fromTo(scaleY .72 -> 1, 0.35s swatch)`) (`engine.ts:28`).
pub(crate) const BAR_BOUNCE: Duration = Duration::from_millis(350);
const BAR_BOUNCE_FROM: f32 = 0.72;

/// Default bar height for index `i` when no `waveform` is supplied
/// (`0.25 + 0.75 * abs(sin(i*1.73) * cos(i*0.41))`, `engine.ts:21`). Pure, so it is unit tested.
pub(crate) fn default_bar_height(i: usize) -> f32 {
    let i = i as f32;
    0.25 + 0.75 * (i * 1.73).sin().mul_add((i * 0.41).cos(), 0.0).abs()
}

/// The default red-to-soft format (`(n) => \`${n} %\``, `engine.ts:14`).
fn default_format(value: f32) -> SharedString {
    if (value - value.round()).abs() < 1e-4 {
        format!("{value:.0} %").into()
    } else {
        format!("{value:.1} %").into()
    }
}

fn snap(value: f32, min: f32, max: f32, step: f32) -> f32 {
    (min + ((value - min) / step).round() * step).clamp(min, max)
}

/// The bar's current bounce scale (`0.72 -> 1`), plus whether it is still running.
pub(crate) fn bar_scale_at(bumped_at: Option<Instant>, at: Instant) -> (f32, bool) {
    let Some(start) = bumped_at else {
        return (1.0, false);
    };
    let t = motion::progress(start, BAR_BOUNCE, at);
    if t >= 1.0 {
        (1.0, false)
    } else {
        let e = ease::SWATCH.solve(t);
        (BAR_BOUNCE_FROM + (1.0 - BAR_BOUNCE_FROM) * e, true)
    }
}

struct DragGhost;

impl gpui::Render for DragGhost {
    fn render(&mut self, _window: &mut Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// Payload of a bar-slider drag; identifies which slider owns it.
struct BarSliderDrag(SharedString);

#[derive(Clone, Copy, Default)]
struct BarState {
    on: bool,
    bumped_at: Option<Instant>,
}

struct State {
    pressed: bool,
    dragging: bool,
    hovered: bool,
    /// The drawn fraction now (it trails the value while gliding).
    shown: Tween<f32>,
    /// The cursor height.
    thumb_h: Tween<f32>,
    bars: Vec<BarState>,
    prev_value: f32,
    roller: RollingText,
    styled_with: Rgba,
}

fn make_roller(text: &str, theme: &Theme) -> (RollingText, Rgba) {
    let color = theme.colors.text;
    let roller = RollingText::new(text)
        .font_family(theme.typography.ui_family)
        .text_size(px(13.0))
        .line_height(px(16.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .duration(ROLL);
    (roller, color)
}

/// A level control as a bar waveform. The caller owns the value and re-renders from
/// [`BarSlider::on_input`].
///
/// ```ignore
/// BarSlider::new("volume", &theme)
///     .range(0.0, 100.0)
///     .value(60.0)
///     .bars(40)
///     .label("Volumen principal")
///     .on_input(|v, _, cx| { /* store v */ })
/// ```
#[derive(IntoElement)]
pub struct BarSlider {
    id: SharedString,
    theme: Theme,
    min: f32,
    max: f32,
    value: f32,
    step: f32,
    width: Option<f32>,
    bars: usize,
    waveform: Option<Vec<f32>>,
    label: SharedString,
    format: Option<Rc<FormatFn>>,
    focusable: bool,
    disabled: bool,
    error: Option<SharedString>,
    on_input: Option<Rc<FloatFn>>,
}

impl BarSlider {
    /// Creates a `0..=100` bar slider valued at 60, labelled `Volumen`, with 40 bars.
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            min: 0.0,
            max: 100.0,
            value: 60.0,
            step: 1.0,
            width: None,
            bars: DEFAULT_BARS,
            waveform: None,
            label: "Volumen".into(),
            format: None,
            focusable: true,
            disabled: false,
            error: None,
            on_input: None,
        }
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

    /// Rounds emitted values to a multiple of `step` (default 1).
    pub fn step(mut self, step: f32) -> Self {
        if step > 0.0 {
            self.step = step;
        }
        self
    }

    /// Fixed width in px; without it the control fills its parent (`width: 100%`).
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Number of decorative bars (clamped to 12…72, default 40).
    pub fn bars(mut self, bars: usize) -> Self {
        self.bars = bars.clamp(MIN_BARS, MAX_BARS);
        self
    }

    /// Static waveform heights (`0…1`); without it the generated wave is used. This control does
    /// not analyse audio.
    pub fn waveform(mut self, heights: impl IntoIterator<Item = f32>) -> Self {
        self.waveform = Some(heights.into_iter().collect());
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    /// Custom formatter for the output and the ends (default `${n} %`).
    pub fn format(mut self, f: impl Fn(f32) -> SharedString + 'static) -> Self {
        self.format = Some(Rc::new(f));
        self
    }

    /// An error message drawn below the track and a 1 px error outline on it (`:12,16`).
    pub fn error(mut self, error: impl Into<SharedString>) -> Self {
        self.error = Some(error.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn on_input(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_input = Some(Rc::new(f));
        self
    }

    fn format_value(&self, value: f32) -> SharedString {
        match &self.format {
            Some(f) => f(value),
            None => default_format(value),
        }
    }

    fn bar_height(&self, i: usize, count: usize) -> f32 {
        match &self.waveform {
            Some(w) if !w.is_empty() => {
                let supplied = w[i % w.len()];
                if supplied.is_finite() {
                    supplied.clamp(0.1, 1.0)
                } else {
                    default_bar_height(i)
                }
            }
            _ => default_bar_height(i % count.max(1)),
        }
    }
}

impl RenderOnce for BarSlider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ring = self.theme.focus_ring();
        let (min, max, step, disabled) = (self.min, self.max, self.step, self.disabled);
        let count = self.bars.clamp(MIN_BARS, MAX_BARS);
        let t = ((self.value.clamp(min, max) - min) / (max - min)).clamp(0.0, 1.0);

        let el_id = ElementId::from(self.id.clone());
        let drag_id = self.id.clone();
        let drag_key = self.id.clone();
        let root_sel = self.id.to_string();
        let track_sel = format!("{}-track", self.id);
        let focus = (!disabled && self.focusable && self.on_input.is_some())
            .then(|| focus::handle(window, cx, &el_id));
        let text = self.format_value(self.value);
        let min_text = self.format_value(min);
        let max_text = self.format_value(max);

        let theme = self.theme;
        let state_key = ElementId::NamedChild(
            Box::new(el_id.clone()),
            SharedString::new_static("mk-bar-slider-state"),
        );
        let state_entity = window.use_keyed_state(state_key, cx, |_, _| {
            let (roller, styled_with) = make_roller(text.as_ref(), &theme);
            State {
                pressed: false,
                dragging: false,
                hovered: false,
                shown: Tween::new(t),
                thumb_h: Tween::new(THUMB_REST),
                bars: Vec::new(),
                prev_value: self.value,
                roller,
                styled_with,
            }
        });

        let has_drag = cx.has_active_drag();
        let at = motion::now();
        let reduced = motion::reduced_motion();
        let (shown_t, thumb_h, scales, output) = state_entity.update(cx, |s, _| {
            if s.dragging && !has_drag {
                s.dragging = false;
                s.pressed = false;
            }
            let held = !disabled && (s.pressed || s.dragging);
            let changed = s.prev_value != self.value;
            s.prev_value = self.value;
            if held {
                s.shown.set(t);
            } else {
                s.shown.to(t, GLIDE, ease::SWATCH);
            }
            let shown_t = s.shown.tick(window);
            let gliding = s.shown.is_running_at(at);

            let target_h = if held {
                THUMB_HELD
            } else if s.hovered {
                THUMB_HOVER
            } else {
                THUMB_REST
            };
            s.thumb_h.to(target_h, CURSOR_GROW, ease::SWATCH);
            let thumb_h = s.thumb_h.tick(window);

            if s.bars.len() != count {
                s.bars = vec![BarState::default(); count];
            }
            let animate_bars = !reduced && (changed || gliding);
            let mut scales = Vec::with_capacity(count);
            for (i, bar) in s.bars.iter_mut().enumerate() {
                let on = i as f32 / (count.max(2) - 1) as f32 <= shown_t;
                if bar.on != on {
                    bar.on = on;
                    if animate_bars {
                        bar.bumped_at = Some(at);
                    }
                }
                let (scale, running) = bar_scale_at(bar.bumped_at, at);
                if scale == 1.0 {
                    bar.bumped_at = None;
                }
                if running {
                    motion::request_frame(window);
                }
                scales.push(scale);
            }

            // Number roll: key / preset / API changes roll; dragging (held) jumps at once.
            let animate_out = !held && !reduced && changed;
            if text.as_ref() != s.roller.text() {
                if animate_out {
                    s.roller.set(text.as_ref());
                } else {
                    s.roller.jump_to(text.as_ref());
                }
            }
            if c.text != s.styled_with {
                let (roller, styled_with) = make_roller(s.roller.text(), &theme);
                s.roller = roller;
                s.styled_with = styled_with;
            }
            let output = s.roller.element(window);
            (shown_t, thumb_h, scales, output)
        });

        let on_input = self.on_input.clone();
        let value = self.value;
        let emit = {
            let on_input = on_input.clone();
            move |next: f32, window: &mut Window, cx: &mut App| {
                if let Some(f) = &on_input {
                    f(snap(next, min, max, step), window, cx);
                }
            }
        };
        let key = {
            let emit = emit.clone();
            let to_change = on_input.clone();
            move |delta: f32, to: Option<f32>, window: &mut Window, cx: &mut App| {
                let next =
                    to.unwrap_or_else(|| slider_key_value(value, min, max, Some(step), delta));
                if next != value {
                    if to.is_some() {
                        if let Some(f) = &to_change {
                            f(next, window, cx);
                        }
                    } else {
                        emit(next, window, cx);
                    }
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

        let bounds_cell = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let down_bounds = bounds_cell.clone();
        let set_at = {
            let emit = emit.clone();
            move |x: f32, left: f32, w: f32, window: &mut Window, cx: &mut App| {
                let raw = slider_value(x, left, w, min, max, Some(step), None);
                emit(raw, window, cx);
            }
        };
        let set_move = set_at.clone();
        let set_down = set_at;

        let st_down = state_entity.clone();
        let st_up = state_entity.clone();
        let st_up_out = state_entity.clone();
        let st_drag = state_entity.clone();
        let st_hover = state_entity;

        // The bar waveform (inset 14 px / 16 px, 3 px apart).
        let bars = (0..count)
            .map(|i| {
                let on = i as f32 / (count.max(2) - 1) as f32 <= shown_t;
                let h = (self.bar_height(i, count) * scales[i]).clamp(0.04, 1.0);
                div()
                    .flex_1()
                    .min_w(px(1.0))
                    .h(gpui::relative(h))
                    .rounded_full()
                    .bg(if on { c.text } else { c.outline_soft })
            })
            .collect::<Vec<_>>();

        let track = {
            let ring_id = el_id.to_string();
            let focus_for_ring = focus.clone();
            let focus_for_wire = focus;
            let mut d = div()
                .id(ElementId::NamedChild(
                    Box::new(el_id.clone()),
                    SharedString::new_static("mk-bar-track"),
                ))
                .debug_selector(move || track_sel)
                .block_mouse_except_scroll()
                .w_full()
                .h(px(TRACK_H))
                .relative()
                .rounded(px(TRACK_RADIUS))
                .bg(rgb(theme.mk_roles().surface_2))
                .when(disabled, |d| d.opacity(DISABLED_OPACITY))
                .when(!disabled, |d| d.cursor_pointer())
                .when(self.error.is_some(), |d| d.border_1().border_color(c.error));
            if let Some(h) = focus_for_wire {
                d = d
                    .track_focus(&h)
                    .on_action(|_: &FocusNext, window, _| window.focus_next())
                    .on_action(|_: &FocusPrev, window, _| window.focus_prev())
                    .key_context(SLIDER_CONTEXT)
                    .on_action(move |_: &SliderDecrease, w, cx| k_dec(-1.0, None, w, cx))
                    .on_action(move |_: &SliderIncrease, w, cx| k_inc(1.0, None, w, cx))
                    .on_action(move |_: &SliderPageDown, w, cx| k_pgd(-10.0, None, w, cx))
                    .on_action(move |_: &SliderPageUp, w, cx| k_pgu(10.0, None, w, cx))
                    .on_action(move |_: &SliderMin, w, cx| k_min(0.0, Some(min), w, cx))
                    .on_action(move |_: &SliderMax, w, cx| k_max(0.0, Some(max), w, cx));
            }
            d.child(
                canvas(move |b, _, _| bounds_cell.set(b), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            // The wave.
            .child(
                div()
                    .absolute()
                    .top(px(WAVE_V))
                    .bottom(px(WAVE_V))
                    .left(px(WAVE_H))
                    .right(px(WAVE_H))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(BAR_GAP))
                    .children(bars),
            )
            // The cursor, inside the 16 px rails so `relative(ratio)` matches
            // `left: calc(16px + (100% - 32px) * ratio)`.
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(WAVE_H))
                    .right(px(WAVE_H))
                    .child(
                        div()
                            .absolute()
                            .left(gpui::relative(shown_t))
                            .ml(px(-2.0))
                            .top(px((TRACK_H - thumb_h) / 2.0))
                            .w(px(4.0))
                            .h(px(thumb_h))
                            .rounded(px(64.0))
                            .bg(c.text),
                    ),
            )
            .when_some(focus_for_ring, |d, h| {
                d.child(focus::ring_element(h, ring_id.clone(), TRACK_RADIUS, ring))
            })
            .when(!disabled, |d| {
                d.on_mouse_down(MouseButton::Left, move |e, window, cx| {
                    st_down.update(cx, |s, _| {
                        s.pressed = true;
                    });
                    window.refresh();
                    let b = down_bounds.get();
                    set_down(
                        f32::from(e.position.x),
                        f32::from(b.left()) + WAVE_H,
                        (f32::from(b.size.width) - 2.0 * WAVE_H).max(1.0),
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
                .on_hover(move |hovered, window, cx| {
                    st_hover.update(cx, |s, _| s.hovered = *hovered);
                    window.refresh();
                })
                .on_drag(BarSliderDrag(drag_id), |_, _, _, cx| cx.new(|_| DragGhost))
                .on_drag_move::<BarSliderDrag>(move |ev, window, cx| {
                    if ev.drag(cx).0 == drag_key {
                        st_drag.update(cx, |s, _| {
                            s.pressed = true;
                            s.dragging = true;
                        });
                        let b = ev.bounds;
                        set_move(
                            f32::from(ev.event.position.x),
                            f32::from(b.left()) + WAVE_H,
                            (f32::from(b.size.width) - 2.0 * WAVE_H).max(1.0),
                            window,
                            cx,
                        );
                    }
                })
            })
        };

        let role = theme.mk_roles();
        let output_pill = div()
            .flex_none()
            .px(px(12.0))
            .py(px(6.0))
            .rounded_full()
            .bg(rgb(role.surface_2))
            .text_size(px(13.0))
            .whitespace_nowrap()
            .child(output);

        let ends = div()
            .flex()
            .flex_row()
            .justify_between()
            .mt(px(-6.0))
            .text_size(px(12.0))
            .text_color(c.muted)
            .whitespace_nowrap()
            .child(min_text)
            .child(max_text);

        let body = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(16.0))
                    .child(div().text_size(px(14.0)).child(self.label.clone()))
                    .child(output_pill),
            )
            .child(track)
            .child(ends);

        let mut root = div()
            .id(el_id)
            .debug_selector(move || root_sel)
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .font_family(theme.typography.ui_family)
            .font_weight(FontWeight::MEDIUM)
            .text_color(c.text)
            .when_some(self.width, |d, w| d.w(px(w)))
            .when(self.width.is_none(), |d| d.w_full())
            .child(body);
        if let Some(error) = self.error {
            root = root.child(
                div()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(c.error)
                    .child(error),
            );
        }
        crate::layout_probe::mark(
            root,
            crate::layout_probe::BoxKind::Widget,
            self.id.to_string(),
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Instant;

    use gpui::{
        AnyElement, Context, Modifiers, MouseButton, MouseDownEvent, Render, TestAppContext, point,
    };

    use super::*;
    use crate::motion::testing as mtest;
    use crate::testing;

    #[test]
    fn generated_wave_is_within_the_bar_range() {
        // `i = 0` gives exactly 0.25; the rest stays in 0.25..=1.
        assert!((default_bar_height(0) - 0.25).abs() < 1e-4);
        for i in 0..200 {
            let h = default_bar_height(i);
            assert!((0.25..=1.0).contains(&h), "bar {i} = {h}");
        }
    }

    #[test]
    fn bar_bounce_eases_from_72_percent_to_full() {
        let at = Instant::now();
        assert_eq!(bar_scale_at(None, at), (1.0, false));
        let (s, running) = bar_scale_at(Some(at), at);
        assert!(running && (s - BAR_BOUNCE_FROM).abs() < 1e-4);
        assert_eq!(bar_scale_at(Some(at), at + BAR_BOUNCE), (1.0, false));
    }

    #[test]
    fn default_format_shows_percent() {
        assert_eq!(default_format(60.0), "60 %");
        assert_eq!(default_format(2.5), "2.5 %");
    }

    #[test]
    fn snap_rounds_to_the_step_grid() {
        assert_eq!(snap(63.0, 0.0, 100.0, 10.0), 60.0);
        assert_eq!(snap(-5.0, 0.0, 100.0, 10.0), 0.0);
        assert_eq!(snap(999.0, 0.0, 100.0, 10.0), 100.0);
    }

    #[gpui::test]
    fn bar_passes_layout_audit(cx: &mut TestAppContext) {
        use crate::layout_audit::{audit_scene, check_texts, measure};
        use crate::layout_probe::{self, BoxKind};

        struct Harness;
        impl Render for Harness {
            fn render(
                &mut self,
                _window: &mut Window,
                _cx: &mut gpui::Context<Self>,
            ) -> impl IntoElement {
                let t = Theme::dark();
                let root = div().w_full().p(px(16.0)).bg(t.colors.bg).child(
                    div()
                        .w(px(480.0))
                        .max_w_full()
                        .flex()
                        .flex_col()
                        .gap(px(24.0))
                        .child(BarSlider::new("bar-audit", &t).label("Volumen principal"))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .pr(px(12.0))
                                        .text_size(px(12.0))
                                        .child("Vista previa de nivel · sin reproducción"),
                                )
                                .child(div().flex_none().text_size(px(12.0)).child("Poner a cero")),
                        ),
                );
                layout_probe::mark(root, BoxKind::Region, "root", false)
            }
        }

        let (_, vcx) = testing::open_window(cx, |_, _| Harness);
        for width in [520.0_f32, 900.0] {
            let frame = measure(vcx, width, 320.0);
            let mut bad = Vec::new();
            let at = |msg: &str| format!("width {width}: {msg}");
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "root", &[], &mut bad);
            assert!(bad.is_empty(), "layout audit failed: {bad:#?}");
        }
    }

    type BuildFn = Box<dyn Fn(&mut Window, &mut Context<Host>) -> AnyElement>;

    struct Host {
        build: BuildFn,
    }

    impl Render for Host {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(420.0))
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
    fn bar_keys_step_and_settle_idle(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let v = Rc::new(Cell::new(60.0f32));
        let vv = v.clone();
        let (_h, vcx) = open_host(cx, move |_, _| {
            let v2 = vv.clone();
            BarSlider::new("bar-keys", &t)
                .range(0.0, 100.0)
                .step(10.0)
                .value(vv.get())
                .width(360.0)
                .bars(24)
                .on_input(move |x, w, _| {
                    v2.set(x);
                    w.refresh();
                })
                .into_any_element()
        });
        mtest::assert_idle(vcx);
        testing::press(vcx, "tab");
        testing::press(vcx, "right");
        assert_eq!(v.get(), 70.0);
        testing::press(vcx, "left");
        assert_eq!(v.get(), 60.0);
        testing::press(vcx, "home");
        assert_eq!(v.get(), 0.0);
        testing::press(vcx, "end");
        assert_eq!(v.get(), 100.0);
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn bar_disabled_ignores_keys_and_pointer(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let v = Rc::new(Cell::new(40.0f32));
        let vv = v.clone();
        let (_h, vcx) = open_host(cx, move |_, _| {
            let v2 = vv.clone();
            BarSlider::new("bar-off", &t)
                .value(vv.get())
                .width(360.0)
                .disabled(true)
                .on_input(move |x, w, _| {
                    v2.set(x);
                    w.refresh();
                })
                .into_any_element()
        });
        mtest::assert_idle(vcx);
        testing::press(vcx, "tab right");
        assert_eq!(v.get(), 40.0);
        let b = testing::bounds_of(vcx, "bar-off-track").expect("track bounds");
        vcx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: b.center(),
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        });
        vcx.run_until_parked();
        assert_eq!(v.get(), 40.0);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn bar_pointer_moves_value_and_settles(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let v = Rc::new(Cell::new(10.0f32));
        let vv = v.clone();
        let (_h, vcx) = open_host(cx, move |_, _| {
            let v2 = vv.clone();
            BarSlider::new("bar-ptr", &t)
                .step(1.0)
                .value(vv.get())
                .width(360.0)
                .bars(24)
                .on_input(move |x, w, _| {
                    v2.set(x);
                    w.refresh();
                })
                .into_any_element()
        });
        mtest::assert_idle(vcx);
        let b = testing::bounds_of(vcx, "bar-ptr-track").expect("track bounds");
        // Click at 90 % of the usable track (16 px inset on each side).
        let inner = f32::from(b.size.width) - 2.0 * WAVE_H;
        let x = b.left() + px(WAVE_H + inner * 0.9);
        vcx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: point(x, b.center().y),
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        });
        vcx.run_until_parked();
        assert!((v.get() - 90.0).abs() <= 1.0, "value {}", v.get());
        vcx.simulate_mouse_up(point(x, b.center().y), MouseButton::Left, Modifiers::none());
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn bar_reduced_motion_settles_at_once(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let _r = mtest::reduced_motion_override(true);
        let t = Theme::dark();
        let v = Rc::new(Cell::new(50.0f32));
        let vv = v.clone();
        let (_h, vcx) = open_host(cx, move |_, _| {
            let v2 = vv.clone();
            BarSlider::new("bar-reduced", &t)
                .step(10.0)
                .value(vv.get())
                .width(360.0)
                .on_input(move |x, w, _| {
                    v2.set(x);
                    w.refresh();
                })
                .into_any_element()
        });
        mtest::assert_idle(vcx);
        testing::press(vcx, "tab right");
        assert_eq!(v.get(), 60.0);
        mtest::assert_idle(vcx);
    }
}
