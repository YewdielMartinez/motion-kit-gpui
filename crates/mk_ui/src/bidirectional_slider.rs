//! `BidirectionalSlider`: a value either side of an origin (−100…100 around 0 by default), for
//! volume, balance, exposure or a correction. The web `bidirectional-slider`
//! (`components/bidirectional-slider/engine.ts`, `bidirectional-slider.css`).
//!
//! - The fill grows from the origin towards the thumb: `more` (the accent) on one side, `less` (45 %
//!   accent over `surface-2`) on the other (`engine.ts:145-153`, `bidirectional-slider.css:39-49`).
//! - Crossing the origin pops its notch (scale 1.8 -> 1, 0.5 s `elastic.out(1, 0.4)`); arriving at an
//!   end bumps that end's icon (1.25 -> 1, same curve) (`engine.ts:173-176,192-194`).
//! - Keys, the − / + buttons and `set_value` glide on the swatch curve in 0.45 s; dragging follows
//!   the pointer at once (`engine.ts:186`).
//! - The thumb grows to `scale(1.5, 1.2)` while held (`bidirectional-slider.css:70-75`) and the
//!   bubble (signed value) shows while held or focused (`:77-100`).
//! - A native 12 px-radius, 44 px track with the − / + buttons at its ends (`:18-24,117-146`),
//!   wrapping (−100, 100, origin 0, step 1) and the signed `+24` / `−12` formatter (`engine.ts:67-73`).
//!
//! # Differences from the web
//!
//! GPUI has no general `transform`, so the held thumb scale becomes an animated size (width ×1.5,
//! height ×1.2, both eased 0.35 s `SWATCH`) and the icon bumps scale the painted canvas around its
//! centre (`docs/teoria-de-diseno.md` §8.3). The rubber-band stretch of the track while dragging
//! past an end (`engine.ts:229-242`) is a `transform: scaleX`, which GPUI cannot apply to a `div`, so
//! it is omitted; the value still clamps and the rest of the gesture is unchanged. The − / + buttons
//! step once per press (the web also repeats while held, which needs a timer the stateless component
//! does not own). The bubble uses `glass_inverse` at [`GLASS_INVERSE_ALPHA`] with a 1 px `bg` 30 %
//! bevel and [`elevation::shadow`] (no `backdrop-filter` in GPUI).

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, BorderStyle, Bounds, Corners, Div, ElementId, Empty, FontWeight, Hsla, IntoElement,
    MouseButton, PathBuilder, Pixels, RenderOnce, Rgba, SharedString, Window, canvas, div, point,
    prelude::*, px, quad, size, transparent_black,
};
use mk_theme::palette::GLASS_INVERSE_ALPHA;
use mk_theme::{Theme, rgb};

use crate::focus;
use crate::motion::{self, DISABLED_OPACITY, Tween, ease, elevation, gsap, lerp};
use crate::slider::{
    SLIDER_CONTEXT, SliderDecrease, SliderIncrease, SliderMax, SliderMin, SliderPageDown,
    SliderPageUp, origin_crossed, slider_key_value, slider_value,
};

type FloatFn = dyn Fn(f32, &mut Window, &mut App) + 'static;
type FormatFn = dyn Fn(f32) -> SharedString + 'static;

/// Track height (`--mk-bislider-height: 2.75rem`).
pub(crate) const HEIGHT: f32 = 44.0;
/// Track and button corner radius (`border-radius: 12px`, `bidirectional-slider.css:21,124`).
const RADIUS: f32 = 12.0;
/// Root gap (`gap: 0.375rem`).
const GAP: f32 = 6.0;
/// End-button icon box (`svg { width: 1.25rem }`).
const ICON: f32 = 20.0;
/// Fill / thumb glide (`duration: 0.45, ease: EASE.swatch`, `engine.ts:186`).
pub(crate) const GLIDE: Duration = Duration::from_millis(450);
/// Thumb `transition: transform 0.35s swatch` (`bidirectional-slider.css:70`).
pub(crate) const THUMB_GROW: Duration = Duration::from_millis(350);
/// Held thumb `transform: scale(1.5, 1.2)` (`bidirectional-slider.css:73-75`).
const THUMB_HELD_X: f32 = 1.5;
const THUMB_HELD_Y: f32 = 1.2;
/// Bubble in (`transform 0.3s swatch`) and out (`opacity 0.15s`) (`bidirectional-slider.css:92-95`).
const BUBBLE_IN: Duration = Duration::from_millis(300);
const BUBBLE_OUT: Duration = Duration::from_millis(150);
/// Bubble gap above the track (`bottom: calc(100% + 0.5rem)`).
const BUBBLE_GAP: f32 = 8.0;
/// Icon bump `fromTo(scale 1.25 -> 1, 0.5 s elastic.out(1, .4))` (`engine.ts:173-176`).
const BUMP: Duration = Duration::from_millis(500);
const ICON_BUMP_SCALE: f32 = 1.25;
const NOTCH_BUMP_SCALE: f32 = 1.8;
/// Notch width (`width: 2px`).
const NOTCH_W: f32 = 2.0;

/// Corner radii (left, right) of the fill, in px. The web clips the fill with
/// `[data-mk-bislider-clip] { overflow: hidden; border-radius: inherit }`
/// (`bidirectional-slider.css:31-45`), so an end of the fill that meets a track end is rounded to
/// the track radius while the free end stays square. GPUI only clips rectangles, so the radii are
/// applied to the painted quad. Pure, so it is unit tested.
pub(crate) fn fill_end_radii(fill_left: f32, fill_w: f32, track_w: f32) -> (f32, f32) {
    let left = if fill_left <= 0.5 { RADIUS } else { 0.0 };
    let right = if fill_left + fill_w >= track_w - 0.5 {
        RADIUS
    } else {
        0.0
    };
    (left, right)
}

/// Which icons sit at the track's ends (`engine.ts:49-55,82`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BidirectionalIcons {
    /// `−` and `+` (the default).
    #[default]
    Signs,
    /// A speaker with one wave (less) / two waves (more).
    Volume,
    /// No end buttons.
    None,
}

/// Number of decimals implied by `step`, so the bubble and the sign formatter match the web's
/// `String(step).split('.')[1]` (`engine.ts:65`).
pub(crate) fn decimals_for(step: f32) -> i32 {
    if (step - step.round()).abs() < 1e-4 {
        0
    } else if (step * 10.0 - (step * 10.0).round()).abs() < 1e-3 {
        1
    } else {
        2
    }
}

/// The signed value text relative to `origin` (`+24`, `−12`, `0`) (`engine.ts:67-73`). Negative uses
/// the typographic minus `−` (U+2212), as the web does.
pub(crate) fn signed_text(value: f32, origin: f32, decimals: i32) -> SharedString {
    let delta = value - origin;
    let factor = 10_f32.powi(decimals);
    let magnitude = (delta.abs() * factor).round() / factor;
    let body = match decimals {
        0 => format!("{magnitude:.0}"),
        1 => format!("{magnitude:.1}"),
        _ => format!("{magnitude:.2}"),
    };
    if delta > 1e-6 {
        format!("+{body}").into()
    } else if delta < -1e-6 {
        format!("−{body}").into()
    } else {
        body.into()
    }
}

/// The bump scale at `at` for something that starts at `from` and settles at 1 (`elastic.out(1, .4)`,
/// 0.5 s). Pure, so it is unit tested.
pub(crate) fn bump_scale_at(bumped_at: Option<Instant>, at: Instant, from: f32) -> f32 {
    let Some(start) = bumped_at else { return 1.0 };
    let t = motion::progress(start, BUMP, at);
    if t >= 1.0 {
        return 1.0;
    }
    from + (1.0 - from) * motion::elastic_out(1.0, 0.4).solve(t)
}

fn snap(value: f32, min: f32, max: f32, step: f32) -> f32 {
    let n = (min + ((value - min) / step).round() * step).clamp(min, max);
    let decimals = decimals_for(step);
    let factor = 10_f32.powi(decimals);
    (n * factor).round() / factor
}

struct DragGhost;

impl gpui::Render for DragGhost {
    fn render(&mut self, _window: &mut Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// Payload of a bidirectional-slider drag; identifies which slider owns it.
struct BidirectionalDrag(SharedString);

struct State {
    pressed: bool,
    dragging: bool,
    /// The fraction drawn now (it trails the value while gliding).
    shown: Tween<f32>,
    /// Thumb grow, 0 at rest and 1 when held.
    thumb: Tween<f32>,
    /// Bubble show, 0..=1.
    bubble: Tween<f32>,
    bubble_shown: bool,
    /// The value of the previous render, to detect origin crossings and end arrivals.
    prev: f32,
    notch_bumped_at: Option<Instant>,
    less_bumped_at: Option<Instant>,
    more_bumped_at: Option<Instant>,
}

/// A value either side of an origin. The fill grows from the origin towards the thumb; the −/+ end
/// buttons step it, a double click glides back to the origin, and a bubble shows the signed value
/// while it is held or focused.
///
/// ```ignore
/// BidirectionalSlider::new("balance", &theme)
///     .range(-100.0, 100.0)
///     .origin(0.0)
///     .value(0.0)
///     .icons(BidirectionalIcons::Signs)
///     .format(|v| format!("{v:+.0}").into())
///     .on_change(|v, _, cx| { /* store v */ })
/// ```
#[derive(IntoElement)]
pub struct BidirectionalSlider {
    id: SharedString,
    theme: Theme,
    min: f32,
    max: f32,
    origin: f32,
    value: f32,
    step: f32,
    width: f32,
    icons: BidirectionalIcons,
    focusable: bool,
    disabled: bool,
    bubble_always: bool,
    format: Option<Rc<FormatFn>>,
    on_change: Option<Rc<FloatFn>>,
}

impl BidirectionalSlider {
    /// Creates a slider spanning `−100.0..=100.0` around an origin of `0.0`.
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            min: -100.0,
            max: 100.0,
            origin: 0.0,
            value: 0.0,
            step: 1.0,
            width: 320.0,
            icons: BidirectionalIcons::Signs,
            focusable: true,
            disabled: false,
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

    /// Where the fill starts (`origin` is clamped inside the range, `engine.ts:63`).
    pub fn origin(mut self, origin: f32) -> Self {
        self.origin = origin;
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

    /// Total width in px, end buttons included (default 320, the web `max-width: 26rem`).
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// The end icons (default [`BidirectionalIcons::Signs`]).
    pub fn icons(mut self, icons: BidirectionalIcons) -> Self {
        self.icons = icons;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keeps the value bubble always visible (galleries and screenshots; default `false`).
    pub fn bubble_always(mut self, always: bool) -> Self {
        self.bubble_always = always;
        self
    }

    /// Keyboard focus (tab stop + ring); on by default.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Custom formatter for the bubble (defaults to the signed value relative to the origin).
    pub fn format(mut self, f: impl Fn(f32) -> SharedString + 'static) -> Self {
        self.format = Some(Rc::new(f));
        self
    }

    pub fn on_change(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    fn fraction(min: f32, max: f32, v: f32) -> f32 {
        ((v - min) / (max - min)).clamp(0.0, 1.0)
    }
}

impl RenderOnce for BidirectionalSlider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let roles = self.theme.mk_roles();
        let ring = self.theme.focus_ring();
        let min = self.min;
        let max = self.max;
        let step = self.step;
        let origin = self.origin.clamp(min, max);
        let disabled = self.disabled;
        let width = self.width;
        let icons = self.icons;
        let origin_t = Self::fraction(min, max, origin);
        let t = Self::fraction(min, max, self.value);
        let decimals = decimals_for(step);

        let has_buttons = icons != BidirectionalIcons::None;
        let track_w = if has_buttons {
            (width - 2.0 * HEIGHT - 2.0 * GAP).max(1.0)
        } else {
            width
        };

        let drag_id = self.id.clone();
        let el_id = ElementId::from(self.id.clone());
        let focus = (!disabled && self.focusable && self.on_change.is_some())
            .then(|| focus::handle(window, cx, &el_id));
        let is_focused = focus.as_ref().is_some_and(|h| h.is_focused(window));

        let text = match &self.format {
            Some(f) => f(self.value),
            None => signed_text(self.value, origin, decimals),
        };

        let state_key = ElementId::NamedChild(
            Box::new(el_id.clone()),
            SharedString::new_static("mk-bidirectional-state"),
        );
        let initial_pop = self.bubble_always;
        let state_entity = window.use_keyed_state(state_key, cx, |_, _| State {
            pressed: false,
            dragging: false,
            shown: Tween::new(t),
            thumb: Tween::new(0.0),
            bubble: Tween::new(if initial_pop { 1.0 } else { 0.0 }),
            bubble_shown: initial_pop,
            prev: self.value,
            notch_bumped_at: None,
            less_bumped_at: None,
            more_bumped_at: None,
        });

        let has_drag = cx.has_active_drag();
        let at = motion::now();
        let reduced = motion::reduced_motion();
        let bubble_always = self.bubble_always;
        let (shown_t, thumb_v, pop, notch_bump, less_bump, more_bump) =
            state_entity.update(cx, |s, _| {
                if s.dragging && !has_drag {
                    s.dragging = false;
                    s.pressed = false;
                }
                let held = !disabled && (s.pressed || s.dragging);
                // A held thumb follows the pointer; keys, buttons and external values glide.
                if held {
                    s.shown.set(t);
                } else {
                    s.shown.to(t, GLIDE, ease::SWATCH);
                }
                let shown_t = s.shown.tick(window);

                s.thumb
                    .to(if held { 1.0 } else { 0.0 }, THUMB_GROW, ease::SWATCH);
                let thumb_v = s.thumb.tick(window);

                // Crossing the origin pops the notch; arriving at an end bumps that icon.
                if !reduced && s.prev != self.value {
                    if origin_crossed(s.prev, self.value, origin) {
                        s.notch_bumped_at = Some(at);
                    }
                    if self.value == max {
                        s.more_bumped_at = Some(at);
                    }
                    if self.value == min {
                        s.less_bumped_at = Some(at);
                    }
                    s.prev = self.value;
                }
                let bump = |slot: Option<Instant>, from: f32| {
                    let v = bump_scale_at(slot, at, from);
                    if v != 1.0 {
                        motion::request_frame(window);
                    }
                    v
                };
                let notch_bump = bump(s.notch_bumped_at, NOTCH_BUMP_SCALE);
                let less_bump = bump(s.less_bumped_at, ICON_BUMP_SCALE);
                let more_bump = bump(s.more_bumped_at, ICON_BUMP_SCALE);

                let show = bubble_always || held || (!disabled && is_focused);
                if show {
                    s.bubble_shown = true;
                    s.bubble.to(1.0, BUBBLE_IN, ease::SWATCH);
                } else if s.bubble_shown {
                    s.bubble_shown = false;
                    if reduced {
                        s.bubble.set(0.0);
                    } else {
                        s.bubble.to(0.0, BUBBLE_OUT, gsap::POWER1_OUT);
                    }
                }
                let pop = s.bubble.tick(window);
                (shown_t, thumb_v, pop, notch_bump, less_bump, more_bump)
            });

        // Geometry (thumb centres and the fill span, in px inside the track).
        let value_cx = track_w * shown_t;
        let origin_cx = track_w * origin_t;
        let fill_left = value_cx.min(origin_cx);
        let fill_w = (value_cx - origin_cx).abs();
        let fill_color = if shown_t > origin_t {
            c.accent
        } else if shown_t < origin_t {
            lerp(c.accent, rgb(roles.surface_2), 0.55)
        } else {
            c.accent
        };
        let (fill_rl, fill_rr) = fill_end_radii(fill_left, fill_w, track_w);

        // Thumb size (the held scale, as a size change).
        let (sx, sy) = (
            1.0 + (THUMB_HELD_X - 1.0) * thumb_v,
            1.0 + (THUMB_HELD_Y - 1.0) * thumb_v,
        );
        let thumb_w = 4.0 * sx;
        let thumb_h = HEIGHT * 0.6 * sy;
        let thumb_top = (HEIGHT - thumb_h) / 2.0;

        let on_change = self.on_change;
        let value = self.value;
        let emit: Rc<FloatFn> = {
            let on_change = on_change.clone();
            Rc::new(move |next: f32, window: &mut Window, cx: &mut App| {
                if let Some(f) = &on_change {
                    f(snap(next, min, max, step), window, cx);
                }
            })
        };
        let key = {
            let to_change = on_change.clone();
            move |delta: f32, to: Option<f32>, window: &mut Window, cx: &mut App| {
                let next =
                    to.unwrap_or_else(|| slider_key_value(value, min, max, Some(step), delta));
                if next != value
                    && let Some(f) = &to_change
                {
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

        // End button (a painted stroke icon).
        let make_button = |which: bool, bump: f32| -> Div {
            let emit = emit.clone();
            let mut b = div()
                .flex_none()
                .size(px(HEIGHT))
                .rounded(px(RADIUS))
                .flex()
                .items_center()
                .justify_center()
                .text_color(c.text);
            if !disabled {
                b = b
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(roles.surface_2)))
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        emit(value + if which { step } else { -step }, window, cx);
                    });
            }
            b.child(end_icon_canvas(icons, which, c.text, bump))
        };

        let pop_alpha = pop.clamp(0.0, 1.0);
        let rise = 4.0 * (1.0 - pop_alpha);
        let bubble = (pop_alpha > 0.0).then(|| {
            let mut bg = rgb(roles.glass_inverse);
            bg.a = GLASS_INVERSE_ALPHA;
            let border = Rgba { a: 0.30, ..c.bg };
            div()
                .absolute()
                .left(px(value_cx))
                .bottom(px(HEIGHT + BUBBLE_GAP - rise))
                .w(px(0.0))
                .flex()
                .flex_row()
                .justify_center()
                .child(
                    div()
                        .flex_none()
                        .px(px(9.0))
                        .py(px(3.0))
                        .rounded_full()
                        .bg(bg)
                        .border_1()
                        .border_color(border)
                        .shadow(elevation::shadow(&self.theme))
                        .font_family(self.theme.typography.ui_family)
                        .text_size(px(12.0))
                        .line_height(px(14.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(roles.on_glass_inverse))
                        .whitespace_nowrap()
                        .opacity(pop_alpha)
                        .child(text.clone()),
                )
        });

        let track =
            {
                let svc = self.id.clone();
                let emit_dbl = emit.clone();
                div()
                    .id(ElementId::NamedChild(
                        Box::new(el_id.clone()),
                        SharedString::new_static("mk-bidirectional-track"),
                    ))
                    .block_mouse_except_scroll()
                    .flex_1()
                    .h(px(HEIGHT))
                    .relative()
                    .rounded(px(RADIUS))
                    .bg(rgb(roles.surface_2))
                    .when(!disabled, |d| d.cursor_pointer())
                    .child(
                        canvas(move |b, _, _| bounds_cell.set(b), |_, (), _, _| {})
                            .absolute()
                            .size_full(),
                    )
                    // The fill is a rounded quad: its free end stays square, the end that reaches
                    // the track's edge takes the track radius (`bidirectional-slider.css:31-45`).
                    .child(
                        canvas(
                            move |_, _, _| (),
                            move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
                                if fill_w <= 0.0 {
                                    return;
                                }
                                let quad_bounds = Bounds::new(
                                    point(bounds.left() + px(fill_left), bounds.top()),
                                    size(px(fill_w), bounds.size.height),
                                );
                                let radii = Corners {
                                    top_left: px(fill_rl),
                                    top_right: px(fill_rr),
                                    bottom_right: px(fill_rr),
                                    bottom_left: px(fill_rl),
                                };
                                let color: Hsla = fill_color.into();
                                window.paint_quad(quad(
                                    quad_bounds,
                                    radii,
                                    color,
                                    px(0.0),
                                    transparent_black(),
                                    BorderStyle::default(),
                                ));
                            },
                        )
                        .absolute()
                        .size_full(),
                    )
                    // Origin notch (`width: 2px; background: text 30 %`).
                    .child({
                        let w = NOTCH_W * notch_bump;
                        div()
                            .absolute()
                            .left(px(origin_cx - w / 2.0))
                            .top(px(HEIGHT * 0.3))
                            .bottom(px(HEIGHT * 0.3))
                            .w(px(w))
                            .rounded(px(2.0))
                            .bg(Rgba { a: 0.30, ..c.text })
                    })
                    // Thumb.
                    .child(
                        div()
                            .absolute()
                            .left(px(value_cx - thumb_w / 2.0))
                            .top(px(thumb_top))
                            .w(px(thumb_w))
                            .h(px(thumb_h))
                            .rounded(px(4.0))
                            .bg(c.text),
                    )
                    .when_some(bubble, |d, b| d.child(b))
                    .when(!disabled, |d| {
                        d.on_mouse_down(MouseButton::Left, move |e, window, cx| {
                            st_down.update(cx, |s, _| {
                                s.pressed = true;
                            });
                            window.refresh();
                            if e.click_count >= 2 {
                                emit_dbl(origin, window, cx);
                                return;
                            }
                            let b = down_bounds.get();
                            set_down(
                                f32::from(e.position.x),
                                f32::from(b.left()),
                                f32::from(b.size.width),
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
                        .on_drag(BidirectionalDrag(svc), |_, _, _, cx| cx.new(|_| DragGhost))
                        .on_drag_move::<BidirectionalDrag>(move |ev, window, cx| {
                            if ev.drag(cx).0 == drag_id {
                                st_drag.update(cx, |s, _| {
                                    s.pressed = true;
                                    s.dragging = true;
                                });
                                let b = ev.bounds;
                                set_move(
                                    f32::from(ev.event.position.x),
                                    f32::from(b.left()),
                                    f32::from(b.size.width),
                                    window,
                                    cx,
                                );
                            }
                        })
                    })
            };

        let mut row: Vec<gpui::AnyElement> = Vec::new();
        if has_buttons {
            row.push(make_button(false, less_bump).into_any_element());
        }
        row.push(track.into_any_element());
        if has_buttons {
            row.push(make_button(true, more_bump).into_any_element());
        }

        let el = div()
            .id(el_id.clone())
            .flex_none()
            .w(px(width))
            .h(px(HEIGHT))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(GAP))
            .when(disabled, |d| d.opacity(DISABLED_OPACITY))
            .children(row)
            .when(!disabled && focus.is_some(), |d| {
                d.key_context(SLIDER_CONTEXT)
                    .on_action(move |_: &SliderDecrease, w, cx| k_dec(-1.0, None, w, cx))
                    .on_action(move |_: &SliderIncrease, w, cx| k_inc(1.0, None, w, cx))
                    .on_action(move |_: &SliderPageDown, w, cx| k_pgd(-10.0, None, w, cx))
                    .on_action(move |_: &SliderPageUp, w, cx| k_pgu(10.0, None, w, cx))
                    .on_action(move |_: &SliderMin, w, cx| k_min(0.0, Some(min), w, cx))
                    .on_action(move |_: &SliderMax, w, cx| k_max(0.0, Some(max), w, cx))
            });
        let probe_id = el_id.to_string();
        let el = focus::wire(el, focus, &el_id, RADIUS, ring);
        crate::layout_probe::mark(el, crate::layout_probe::BoxKind::Widget, probe_id, false)
    }
}

/// A 20 px box painting the end icon (a `−`/`+` sign, or a speaker with one/two waves), scaled by
/// `bump` around its centre. The web draws these as 24-unit SVGs (`engine.ts:49-55`); the geometry
/// is reproduced here on a `canvas` because GPUI has no `stroke-width` SVG tweak for an arbitrary
/// asset.
fn end_icon_canvas(
    icons: BidirectionalIcons,
    more: bool,
    color: Rgba,
    bump: f32,
) -> impl IntoElement {
    canvas(
        move |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let s = f32::from(bounds.size.width) / 24.0;
            let cx = f32::from(bounds.left()) + 12.0 * s;
            let cy = f32::from(bounds.top()) + 12.0 * s;
            let p = |x: f32, y: f32| {
                point(
                    px(cx + (x - 12.0) * s * bump),
                    px(cy + (y - 12.0) * s * bump),
                )
            };
            let w = px(2.0 * s * bump);
            let mut builder = PathBuilder::stroke(w);
            match icons {
                BidirectionalIcons::None => {}
                BidirectionalIcons::Signs => {
                    builder.move_to(p(6.0, 12.0));
                    builder.line_to(p(18.0, 12.0));
                    if more {
                        builder.move_to(p(12.0, 6.0));
                        builder.line_to(p(12.0, 18.0));
                    }
                }
                BidirectionalIcons::Volume => {
                    // Speaker: `M4 9.5v5h3.5L12 18.5v-13L7.5 9.5z`.
                    builder.move_to(p(4.0, 9.5));
                    builder.line_to(p(4.0, 14.5));
                    builder.line_to(p(7.5, 14.5));
                    builder.line_to(p(12.0, 18.5));
                    builder.line_to(p(12.0, 5.5));
                    builder.close();
                    // One wave (less), a second one (more).
                    builder.move_to(p(15.5, 9.5));
                    builder.arc_to(
                        point(px(3.5 * s * bump), px(3.5 * s * bump)),
                        px(0.0),
                        false,
                        true,
                        p(15.5, 14.5),
                    );
                    if more {
                        builder.move_to(p(18.0, 7.0));
                        builder.arc_to(
                            point(px(7.0 * s * bump), px(7.0 * s * bump)),
                            px(0.0),
                            false,
                            true,
                            p(18.0, 17.0),
                        );
                    }
                }
            }
            let color: Hsla = color.into();
            if let Ok(path) = builder.build() {
                window.paint_path(path, color);
            }
        },
    )
    .flex_none()
    .size(px(ICON))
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
    fn signed_text_is_relative_to_the_origin() {
        assert_eq!(signed_text(24.0, 0.0, 0), "+24");
        assert_eq!(signed_text(-12.0, 0.0, 0), "−12");
        assert_eq!(signed_text(0.0, 0.0, 0), "0");
        assert_eq!(signed_text(1.25, 0.0, 2), "+1.25");
        // The origin moved: the sign is measured from it.
        assert_eq!(signed_text(60.0, 50.0, 0), "+10");
        assert_eq!(signed_text(50.0, 50.0, 0), "0");
    }

    #[test]
    fn decimals_follow_the_step() {
        assert_eq!(decimals_for(1.0), 0);
        assert_eq!(decimals_for(5.0), 0);
        assert_eq!(decimals_for(0.5), 1);
        assert_eq!(decimals_for(0.25), 2);
    }

    #[test]
    fn bump_starts_above_one_and_settles() {
        let at = Instant::now();
        assert_eq!(bump_scale_at(None, at, ICON_BUMP_SCALE), 1.0);
        let s = bump_scale_at(Some(at), at, ICON_BUMP_SCALE);
        assert!((s - ICON_BUMP_SCALE).abs() < 1e-4);
        assert_eq!(bump_scale_at(Some(at), at + BUMP, ICON_BUMP_SCALE), 1.0);
    }

    #[test]
    fn snap_rounds_to_the_step_grid() {
        assert_eq!(snap(13.0, -100.0, 100.0, 10.0), 10.0);
        assert_eq!(snap(-13.0, -100.0, 100.0, 10.0), -10.0);
        assert_eq!(snap(999.0, -100.0, 100.0, 10.0), 100.0);
        assert_eq!(snap(0.26, 0.0, 1.0, 0.25), 0.25);
    }

    #[test]
    fn fill_rounds_only_where_it_meets_an_end() {
        // Touching the left edge: the left corners take the track radius.
        let (l, r) = fill_end_radii(0.0, 120.0, 300.0);
        assert_eq!((l, r), (RADIUS, 0.0));
        // Touching the right edge: the right corners.
        let (l, r) = fill_end_radii(180.0, 120.0, 300.0);
        assert_eq!((l, r), (0.0, RADIUS));
        // Spanning the whole track: both ends.
        let (l, r) = fill_end_radii(0.0, 300.0, 300.0);
        assert_eq!((l, r), (RADIUS, RADIUS));
        // Inside the track: two square ends.
        let (l, r) = fill_end_radii(0.0, 0.0, 300.0);
        assert_eq!((l, r), (RADIUS, 0.0));
        let (l, r) = fill_end_radii(100.0, 80.0, 300.0);
        assert_eq!((l, r), (0.0, 0.0));
    }

    #[gpui::test]
    fn bidir_passes_layout_audit_and_hides_the_bubble_at_rest(cx: &mut TestAppContext) {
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
                        .w(px(340.0))
                        .max_w_full()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .justify_between()
                                .child(div().text_size(px(11.0)).child("Balance"))
                                .child(div().text_size(px(13.0)).child("0 %")),
                        )
                        .child(
                            BidirectionalSlider::new("bs-audit", &t)
                                .range(-100.0, 100.0)
                                .value(0.0)
                                .width(340.0)
                                .on_change(|_, _, _| {}),
                        ),
                );
                layout_probe::mark(root, BoxKind::Region, "root", false)
            }
        }

        let (_, vcx) = testing::open_window(cx, |_, _| Harness);
        for width in [360.0_f32, 720.0] {
            let frame = measure(vcx, width, 260.0);
            let mut bad = Vec::new();
            let at = |msg: &str| format!("width {width}: {msg}");
            // At rest the bubble is not mounted, so the only texts are the label row.
            assert!(
                !frame.texts.iter().any(|t| t.text.trim() == "0"),
                "the value bubble must not paint at rest"
            );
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
    fn bidir_keys_step_and_settle_idle(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let v = Rc::new(Cell::new(0.0f32));
        let vv = v.clone();
        let (_h, vcx) = open_host(cx, move |_, _| {
            let v2 = vv.clone();
            BidirectionalSlider::new("bs-keys", &t)
                .range(-100.0, 100.0)
                .origin(0.0)
                .step(10.0)
                .value(vv.get())
                .icons(BidirectionalIcons::Signs)
                .on_change(move |x, w, _| {
                    v2.set(x);
                    w.refresh();
                })
                .into_any_element()
        });
        mtest::assert_idle(vcx);
        testing::press(vcx, "tab");
        testing::press(vcx, "right");
        assert_eq!(v.get(), 10.0);
        testing::press(vcx, "left");
        assert_eq!(v.get(), 0.0);
        testing::press(vcx, "home");
        assert_eq!(v.get(), -100.0);
        testing::press(vcx, "end");
        assert_eq!(v.get(), 100.0);
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn bidir_disabled_ignores_keys_and_pointer(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let v = Rc::new(Cell::new(20.0f32));
        let vv = v.clone();
        let (_h, vcx) = open_host(cx, move |_, _| {
            let v2 = vv.clone();
            BidirectionalSlider::new("bs-off", &t)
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
        assert_eq!(v.get(), 20.0);
        testing::click_id(vcx, "bs-off");
        assert_eq!(v.get(), 20.0);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn bidir_reduced_motion_settles_at_once(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let _r = mtest::reduced_motion_override(true);
        let t = Theme::dark();
        let v = Rc::new(Cell::new(0.0f32));
        let vv = v.clone();
        let (_h, vcx) = open_host(cx, move |_, _| {
            let v2 = vv.clone();
            BidirectionalSlider::new("bs-reduced", &t)
                .step(10.0)
                .value(vv.get())
                .on_change(move |x, w, _| {
                    v2.set(x);
                    w.refresh();
                })
                .into_any_element()
        });
        mtest::assert_idle(vcx);
        testing::press(vcx, "tab right");
        assert_eq!(v.get(), 10.0);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn bidir_pointer_moves_value_and_double_click_resets(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let v = Rc::new(Cell::new(50.0f32));
        let vv = v.clone();
        let (_h, vcx) = open_host(cx, move |_, _| {
            let v2 = vv.clone();
            BidirectionalSlider::new("bs-ptr", &t)
                .width(320.0)
                .step(10.0)
                .value(vv.get())
                .bubble_always(true)
                .on_change(move |x, w, _| {
                    v2.set(x);
                    w.refresh();
                })
                .into_any_element()
        });
        mtest::assert_idle(vcx);
        let b = testing::bounds_of(vcx, "bs-ptr").expect("bounds");
        // Click near the right end of the track (after the left button and gap).
        let track_w = f32::from(b.size.width) - 2.0 * HEIGHT - 2.0 * GAP;
        let x = b.left() + px(HEIGHT + GAP + track_w * 0.95);
        vcx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: point(x, b.center().y),
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        });
        vcx.run_until_parked();
        assert!(v.get() > 70.0, "clicked near the right end: {}", v.get());
        vcx.simulate_mouse_up(point(x, b.center().y), MouseButton::Left, Modifiers::none());
        mtest::settle(vcx);
        assert_idle_reset(vcx, &v);
    }

    fn assert_idle_reset(vcx: &mut gpui::VisualTestContext, v: &Rc<Cell<f32>>) {
        mtest::assert_idle(vcx);
        // Double click anywhere returns to the origin (0).
        let b = testing::bounds_of(vcx, "bs-ptr").expect("bounds");
        let x = b.left() + px(HEIGHT + GAP + 20.0);
        vcx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: point(x, b.center().y),
            modifiers: Modifiers::none(),
            click_count: 2,
            first_mouse: false,
        });
        vcx.run_until_parked();
        assert_eq!(v.get(), 0.0);
        vcx.simulate_mouse_up(point(x, b.center().y), MouseButton::Left, Modifiers::none());
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }
}
