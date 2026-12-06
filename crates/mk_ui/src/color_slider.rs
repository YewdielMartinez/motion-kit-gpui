//! `ColorSlider`: single-channel color slider with multi-stop gradient track, checkerboard alpha
//! backdrop, animated thumb (`350 ms` `SWATCH` on keyboard/external changes, `0.0` lag on pointer
//! drag), floating magnifying loupe on grab, and optional [`RollingText`] readout.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, BorderStyle, Bounds, Corners, Div, Edges, ElementId, Empty, FontWeight, IntoElement,
    KeyDownEvent, MouseButton, Pixels, RenderOnce, Rgba, SharedString, Window, canvas, div, fill,
    linear_color_stop, linear_gradient, point, prelude::*, px, quad, size, transparent_black,
};
use mk_theme::Theme;

use crate::color_math::{
    Hsva, hsla_to_rgba, hsva_to_rgba, paint_checkerboard, rgba_to_hsla_preserving,
    rgba_to_hsva_preserving, same_color_8bit, wrap_hue,
};
use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{DISABLED_OPACITY, RollingText, Tween, ease, elevation, lerp, reduced_motion};

type RgbaFn = dyn Fn(Rgba, &mut Window, &mut App) + 'static;
type HsvaFn = dyn Fn(Hsva, &mut Window, &mut App) + 'static;

const TRACK_H: f32 = 24.0;
const TRACK_R: f32 = TRACK_H * 0.5;
const THUMB_D: f32 = 24.0;
const THUMB_GRAB_SCALE: f32 = 1.2;
const LOUPE_D: f32 = 42.0;
const LOUPE_GAP: f32 = 10.0;
const GLIDE_DUR: Duration = Duration::from_millis(350);
const GRAB_DUR: Duration = Duration::from_millis(250);
const LOUPE_POP_DUR: Duration = Duration::from_millis(300);
const LOUPE_FADE_DUR: Duration = Duration::from_millis(200);

/// Color channel edited by a [`ColorSlider`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ColorChannel {
    /// Hue angle (`0°..360°`).
    #[default]
    Hue,
    /// HSV saturation (`0..100 %`).
    Saturation,
    /// HSV brightness / value (`0..100 %`).
    Value,
    /// HSL lightness (`0..100 %`).
    Lightness,
    /// Red channel (`0..255`).
    Red,
    /// Green channel (`0..255`).
    Green,
    /// Blue channel (`0..255`).
    Blue,
    /// Opacity (`0..100 %`).
    Alpha,
}

impl ColorChannel {
    /// Display name in Spanish (`Tono`, `Saturación`, ...).
    pub fn label(self) -> &'static str {
        match self {
            Self::Hue => "Tono",
            Self::Saturation => "Saturación",
            Self::Value => "Brillo",
            Self::Lightness => "Luminosidad",
            Self::Red => "Rojo",
            Self::Green => "Verde",
            Self::Blue => "Azul",
            Self::Alpha => "Opacidad",
        }
    }

    /// Natural numeric domain `(min, max)` of the channel.
    pub fn range(self) -> (f32, f32) {
        match self {
            Self::Hue => (0.0, 360.0),
            Self::Saturation | Self::Value | Self::Lightness => (0.0, 100.0),
            Self::Red | Self::Green | Self::Blue => (0.0, 255.0),
            Self::Alpha => (0.0, 1.0),
        }
    }

    /// Normalized `0.0..=1.0` fraction of this channel for `(hsva, rgba)`.
    pub fn fraction(self, hsva: Hsva, rgba: Rgba) -> f32 {
        match self {
            Self::Hue => (hsva.h / 360.0).clamp(0.0, 1.0),
            Self::Saturation => hsva.s.clamp(0.0, 1.0),
            Self::Value => hsva.v.clamp(0.0, 1.0),
            Self::Lightness => rgba_to_hsla_preserving(rgba, hsva.h).l.clamp(0.0, 1.0),
            Self::Red => rgba.r.clamp(0.0, 1.0),
            Self::Green => rgba.g.clamp(0.0, 1.0),
            Self::Blue => rgba.b.clamp(0.0, 1.0),
            Self::Alpha => hsva.a.clamp(0.0, 1.0),
        }
    }

    /// Applies normalized fraction `t` (`0.0..=1.0`) to `(hsva, rgba)` and returns the updated pair.
    pub fn with_fraction(self, hsva: Hsva, rgba: Rgba, t: f32) -> (Hsva, Rgba) {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Hue => {
                // Keep 360.0 distinguishable from 0.0 in Hsva so dragging to the far right stays at 1.0.
                let h = if t >= 1.0 { 360.0 } else { t * 360.0 };
                let next_hsva = Hsva { h, ..hsva };
                let next_rgba = hsva_to_rgba(Hsva {
                    h: wrap_hue(h),
                    ..hsva
                });
                (next_hsva, next_rgba)
            }
            Self::Saturation => {
                let next_hsva = Hsva { s: t, ..hsva };
                (next_hsva, hsva_to_rgba(next_hsva))
            }
            Self::Value => {
                let next_hsva = Hsva { v: t, ..hsva };
                (next_hsva, hsva_to_rgba(next_hsva))
            }
            Self::Lightness => {
                let mut hsl = rgba_to_hsla_preserving(rgba, hsva.h);
                hsl.l = t;
                let next_rgba = hsla_to_rgba(hsl);
                let mut next_hsva = rgba_to_hsva_preserving(next_rgba, hsva.h, hsva.s);
                next_hsva.h = hsva.h;
                (next_hsva, next_rgba)
            }
            Self::Red => {
                let next_rgba = Rgba { r: t, ..rgba };
                (
                    rgba_to_hsva_preserving(next_rgba, hsva.h, hsva.s),
                    next_rgba,
                )
            }
            Self::Green => {
                let next_rgba = Rgba { g: t, ..rgba };
                (
                    rgba_to_hsva_preserving(next_rgba, hsva.h, hsva.s),
                    next_rgba,
                )
            }
            Self::Blue => {
                let next_rgba = Rgba { b: t, ..rgba };
                (
                    rgba_to_hsva_preserving(next_rgba, hsva.h, hsva.s),
                    next_rgba,
                )
            }
            Self::Alpha => {
                let next_hsva = Hsva { a: t, ..hsva };
                let next_rgba = Rgba { a: t, ..rgba };
                (next_hsva, next_rgba)
            }
        }
    }

    /// Formats normalized fraction `t` (`0.0..=1.0`) for the numeric readout.
    pub fn format_fraction(self, t: f32) -> String {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Hue => format!("{:.0}°", (t * 360.0).round()),
            Self::Saturation | Self::Value | Self::Lightness | Self::Alpha => {
                format!("{:.0} %", (t * 100.0).round())
            }
            Self::Red | Self::Green | Self::Blue => format!("{:.0}", (t * 255.0).round()),
        }
    }
}

/// Maps pointer `x` on a track starting at `left` with usable inner span `inner_w` to `0.0..=1.0`.
pub(crate) fn slider_fraction_from_x(x: f32, left: f32, width: f32, step_frac: Option<f32>) -> f32 {
    let usable = (width - THUMB_D).max(1.0);
    let raw = ((x - left - THUMB_D * 0.5) / usable).clamp(0.0, 1.0);
    snap_fraction(raw, step_frac)
}

/// Steps normalized fraction `t` by `delta` (`±0.01` normal, `±0.10` with Shift), clamped to `0..=1`.
pub(crate) fn step_fraction(t: f32, delta: f32, step_frac: Option<f32>) -> f32 {
    snap_fraction((t + delta).clamp(0.0, 1.0), step_frac)
}

fn snap_fraction(t: f32, step_frac: Option<f32>) -> f32 {
    let t = t.clamp(0.0, 1.0);
    match step_frac.filter(|s| *s > 0.0 && *s < 1.0) {
        Some(s) => ((t / s).round() * s).clamp(0.0, 1.0),
        None => t,
    }
}

struct DragGhost;

impl gpui::Render for DragGhost {
    fn render(&mut self, _window: &mut Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        Empty
    }
}

struct ColorSliderDrag(SharedString);

struct ColorSliderState {
    pos: Tween<f32>,
    grab: Tween<f32>,
    loupe_scale: Tween<f32>,
    loupe_alpha: Tween<f32>,
    pressed: bool,
    dragging: bool,
    drag_updated: bool,
    hsva: Hsva,
    last_rgba: Rgba,
    last_explicit_hsva: Option<Hsva>,
    rolling: RollingText,
    initialized: bool,
}

impl ColorSliderState {
    fn new(
        initial_t: f32,
        hsva: Hsva,
        rgba: Rgba,
        explicit_hsva: Option<Hsva>,
        text: &str,
    ) -> Self {
        let mut rolling = RollingText::new(text);
        rolling.jump_to(text);
        Self {
            pos: Tween::new(initial_t),
            grab: Tween::new(0.0),
            loupe_scale: Tween::new(0.6),
            loupe_alpha: Tween::new(0.0),
            pressed: false,
            dragging: false,
            drag_updated: false,
            hsva,
            last_rgba: rgba,
            last_explicit_hsva: explicit_hsva,
            rolling,
            initialized: true,
        }
    }
}

/// Horizontal slider for a single [`ColorChannel`].
///
/// ```ignore
/// ColorSlider::new("hue", &theme)
///     .channel(ColorChannel::Hue)
///     .color(color)
///     .show_value(true)
///     .on_change(|next, _, cx| { /* store next */ })
/// ```
#[derive(IntoElement)]
pub struct ColorSlider {
    id: SharedString,
    theme: Theme,
    channel: ColorChannel,
    color: Rgba,
    explicit_hsva: Option<Hsva>,
    width: f32,
    step: Option<f32>,
    show_value: bool,
    disabled: bool,
    focusable: bool,
    on_change: Option<Rc<RgbaFn>>,
    on_change_hsva: Option<Rc<HsvaFn>>,
}

impl ColorSlider {
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            channel: ColorChannel::Hue,
            color: Rgba {
                r: 1.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            explicit_hsva: None,
            width: 220.0,
            step: None,
            show_value: false,
            disabled: false,
            focusable: true,
            on_change: None,
            on_change_hsva: None,
        }
    }

    pub fn channel(mut self, channel: ColorChannel) -> Self {
        self.channel = channel;
        self
    }

    pub fn color(mut self, color: Rgba) -> Self {
        self.color = color;
        self
    }

    /// Sets the color in [`Hsva`] directly so hue/saturation remain exact on greys and black.
    pub fn hsva(mut self, hsva: Hsva) -> Self {
        self.explicit_hsva = Some(hsva);
        self.color = hsva_to_rgba(hsva);
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(THUMB_D * 2.0);
        self
    }

    /// Step in the channel's natural domain (`0..360` for Hue, `0..100` for S/V/L, `0..255` for RGB, `0..1` for Alpha).
    pub fn step(mut self, step: f32) -> Self {
        self.step = Some(step);
        self
    }

    pub fn show_value(mut self, show: bool) -> Self {
        self.show_value = show;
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

    pub fn on_change(mut self, f: impl Fn(Rgba, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn on_change_hsva(mut self, f: impl Fn(Hsva, &mut Window, &mut App) + 'static) -> Self {
        self.on_change_hsva = Some(Rc::new(f));
        self
    }

    fn step_fraction(&self) -> Option<f32> {
        let step = self.step.filter(|s| *s > 0.0)?;
        let (min, max) = self.channel.range();
        let span = (max - min).max(f32::EPSILON);
        Some((step / span).clamp(0.0, 1.0))
    }
}

fn paint_track(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    channel: ColorChannel,
    hsva: Hsva,
    rgba: Rgba,
) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let left = f32::from(bounds.left());
    let top = f32::from(bounds.top());
    let r = TRACK_R.min(h * 0.5);

    let paint_segments = |window: &mut Window, stops: &[Rgba]| {
        let segs = stops.len().saturating_sub(1);
        if segs == 0 {
            return;
        }
        for i in 0..segs {
            let x0 = left + (w * i as f32 / segs as f32).round();
            let x1 = left + (w * (i + 1) as f32 / segs as f32).round();
            let sw = (x1 - x0).max(1.0);
            let corners = Corners {
                top_left: px(if i == 0 { r } else { 0.0 }),
                bottom_left: px(if i == 0 { r } else { 0.0 }),
                top_right: px(if i + 1 == segs { r } else { 0.0 }),
                bottom_right: px(if i + 1 == segs { r } else { 0.0 }),
            };
            window.paint_quad(quad(
                Bounds::new(point(px(x0), px(top)), size(px(sw), px(h))),
                corners,
                linear_gradient(
                    90.0,
                    linear_color_stop(stops[i], 0.0),
                    linear_color_stop(stops[i + 1], 1.0),
                ),
                Edges::all(px(0.0)),
                transparent_black(),
                BorderStyle::Solid,
            ));
        }
    };

    match channel {
        ColorChannel::Hue => {
            let stops: Vec<Rgba> = [0.0, 60.0, 120.0, 180.0, 240.0, 300.0, 360.0]
                .into_iter()
                .map(|deg| hsva_to_rgba(Hsva::new(deg, 1.0, 1.0, 1.0)))
                .collect();
            paint_segments(window, &stops);
        }
        ColorChannel::Alpha => {
            paint_checkerboard(window, bounds, r, 6.0);
            let opaque = Rgba { a: 1.0, ..rgba };
            let clear = Rgba { a: 0.0, ..rgba };
            window.paint_quad(quad(
                bounds,
                Corners::all(px(r)),
                linear_gradient(
                    90.0,
                    linear_color_stop(clear, 0.0),
                    linear_color_stop(opaque, 1.0),
                ),
                Edges::all(px(0.0)),
                transparent_black(),
                BorderStyle::Solid,
            ));
        }
        ColorChannel::Lightness => {
            let opaque_hsva = Hsva { a: 1.0, ..hsva };
            let opaque_rgba = Rgba { a: 1.0, ..rgba };
            let c0 = ColorChannel::Lightness
                .with_fraction(opaque_hsva, opaque_rgba, 0.0)
                .1;
            let c1 = ColorChannel::Lightness
                .with_fraction(opaque_hsva, opaque_rgba, 0.5)
                .1;
            let c2 = ColorChannel::Lightness
                .with_fraction(opaque_hsva, opaque_rgba, 1.0)
                .1;
            paint_segments(window, &[c0, c1, c2]);
        }
        _ => {
            let opaque_hsva = Hsva { a: 1.0, ..hsva };
            let opaque_rgba = Rgba { a: 1.0, ..rgba };
            let c0 = channel.with_fraction(opaque_hsva, opaque_rgba, 0.0).1;
            let c1 = channel.with_fraction(opaque_hsva, opaque_rgba, 1.0).1;
            window.paint_quad(quad(
                bounds,
                Corners::all(px(r)),
                linear_gradient(90.0, linear_color_stop(c0, 0.0), linear_color_stop(c1, 1.0)),
                Edges::all(px(0.0)),
                transparent_black(),
                BorderStyle::Solid,
            ));
        }
    }

    // Subtle 1 px inner rim matching web `inset 0 0 0 1px rgb(0 0 0 / 0.08)`.
    window.paint_quad(quad(
        bounds,
        Corners::all(px(r)),
        transparent_black(),
        Edges::all(px(1.0)),
        Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.10,
        },
        BorderStyle::Solid,
    ));
}

pub(crate) fn swatch_circle(color: Rgba, diameter: f32, border_w: f32, theme: &Theme) -> Div {
    let radius = diameter * 0.5;
    let white = Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    let outer_rim = Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.16,
    };
    div()
        .size(px(diameter))
        .rounded_full()
        .shadow(elevation::shadow_soft(theme))
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| {
                    let w = f32::from(bounds.size.width);
                    let h = f32::from(bounds.size.height);
                    if w <= 0.0 || h <= 0.0 {
                        return;
                    }
                    let inner_bounds = bounds.inset(px(border_w));
                    let inner_r = ((radius - border_w).max(0.0)).min(w * 0.5);
                    if color.a < 0.999 {
                        paint_checkerboard(window, inner_bounds, inner_r, 5.0);
                    }
                    window.paint_quad(fill(inner_bounds, color).corner_radii(px(inner_r)));
                    window.paint_quad(quad(
                        bounds,
                        Corners::all(px(radius)),
                        transparent_black(),
                        Edges::all(px(border_w)),
                        white,
                        BorderStyle::Solid,
                    ));
                    window.paint_quad(quad(
                        bounds,
                        Corners::all(px(radius)),
                        transparent_black(),
                        Edges::all(px(1.0)),
                        outer_rim,
                        BorderStyle::Solid,
                    ));
                },
            )
            .size_full(),
        )
}

impl RenderOnce for ColorSlider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let ring = self.theme.focus_ring();
        let channel = self.channel;
        let width = self.width;
        let disabled = self.disabled;
        let step_frac = self.step_fraction();
        let id = self.id.clone();
        let drag_id = self.id.clone();
        let el_id = ElementId::from(self.id);
        let focus = (!disabled
            && self.focusable
            && (self.on_change.is_some() || self.on_change_hsva.is_some()))
        .then(|| focus::handle(window, cx, &el_id));

        let state_key = ElementId::NamedChild(
            Box::new(el_id.clone()),
            SharedString::new_static("mk-color-slider-state"),
        );
        let init_hsva = self
            .explicit_hsva
            .unwrap_or_else(|| rgba_to_hsva_preserving(self.color, 0.0, 0.0));
        let init_t = channel.fraction(init_hsva, self.color);
        let init_text = channel.format_fraction(init_t);
        let state_entity = window.use_keyed_state(state_key, cx, |_, _| {
            ColorSliderState::new(
                init_t,
                init_hsva,
                self.color,
                self.explicit_hsva,
                &init_text,
            )
        });

        let has_drag = cx.has_active_drag();
        let prop_rgba = self.color;
        let prop_hsva = self.explicit_hsva;
        let show_value = self.show_value;

        let (shown_t, grab_k, loupe_scale, loupe_alpha, cur_hsva, cur_rgba, rolling_el) =
            state_entity.update(cx, |s, _| {
                if s.dragging && !has_drag {
                    s.dragging = false;
                    s.pressed = false;
                }
                if !s.initialized {
                    *s = ColorSliderState::new(init_t, init_hsva, prop_rgba, prop_hsva, &init_text);
                }

                // Sync external color / explicit hsva changes.
                let external_changed =
                    prop_hsva != s.last_explicit_hsva || !same_color_8bit(prop_rgba, s.last_rgba);
                if external_changed {
                    s.last_rgba = prop_rgba;
                    s.last_explicit_hsva = prop_hsva;
                    s.hsva = prop_hsva
                        .unwrap_or_else(|| rgba_to_hsva_preserving(prop_rgba, s.hsva.h, s.hsva.s));
                    let next_t = channel.fraction(s.hsva, prop_rgba);
                    if s.drag_updated {
                        s.pos.set(next_t);
                    } else {
                        s.pos.to(next_t, GLIDE_DUR, ease::SWATCH);
                    }
                }
                let was_drag = s.drag_updated;
                s.drag_updated = false;

                let grabbing = !disabled && (s.pressed || s.dragging);
                s.grab
                    .to(if grabbing { 1.0 } else { 0.0 }, GRAB_DUR, ease::CLICK);
                if grabbing {
                    if s.loupe_alpha.target() == 0.0 {
                        if reduced_motion() {
                            s.loupe_scale.set(1.0);
                        } else {
                            s.loupe_scale.set(0.6);
                        }
                    }
                    s.loupe_scale.to(1.0, LOUPE_POP_DUR, ease::POP);
                    s.loupe_alpha.to(1.0, LOUPE_POP_DUR, ease::FLOW);
                } else {
                    s.loupe_scale.to(0.8, LOUPE_FADE_DUR, ease::FLOW);
                    s.loupe_alpha.to(0.0, LOUPE_FADE_DUR, ease::FLOW);
                }

                let t_now = s.pos.tick(window);
                let grab_k = s.grab.tick(window);
                let l_alpha = s.loupe_alpha.tick(window).clamp(0.0, 1.0);
                let l_scale = if l_alpha > 0.0 {
                    s.loupe_scale.tick(window).max(0.2)
                } else {
                    0.6
                };

                let rolling_el = if show_value {
                    let text = channel.format_fraction(channel.fraction(s.hsva, s.last_rgba));
                    let old = std::mem::replace(&mut s.rolling, RollingText::new(""));
                    s.rolling = old
                        .font_family(ty.ui_family)
                        .text_size(px(ty.ui_size_sm))
                        .line_height(px(16.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.muted);
                    if was_drag || s.dragging {
                        s.rolling.jump_to(&text);
                    } else {
                        s.rolling.set(&text);
                    }
                    Some(s.rolling.element(window))
                } else {
                    None
                };

                (
                    t_now,
                    grab_k,
                    l_scale,
                    l_alpha,
                    s.hsva,
                    s.last_rgba,
                    rolling_el,
                )
            });

        let thumb_d = lerp(THUMB_D, THUMB_D * THUMB_GRAB_SCALE, grab_k);
        let usable = (width - THUMB_D).max(0.0);
        let thumb_cx = THUMB_D * 0.5 + usable * shown_t;
        let thumb_left = thumb_cx - thumb_d * 0.5;
        let thumb_top = TRACK_H * 0.5 - thumb_d * 0.5;

        let bounds_cell = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let down_bounds = bounds_cell.clone();

        let on_change = self.on_change;
        let on_change_hsva = self.on_change_hsva;
        let emit = {
            let state_entity = state_entity.clone();
            move |next_t: f32, is_drag: bool, window: &mut Window, cx: &mut App| {
                let (next_hsva, next_rgba) = state_entity.update(cx, |s, _| {
                    let (nh, nr) = channel.with_fraction(s.hsva, s.last_rgba, next_t);
                    s.hsva = nh;
                    s.last_rgba = nr;
                    s.drag_updated = is_drag;
                    if is_drag {
                        s.pos.set(next_t);
                    } else {
                        s.pos.to(next_t, GLIDE_DUR, ease::SWATCH);
                    }
                    (nh, nr)
                });
                if let Some(cb) = &on_change {
                    cb(next_rgba, window, cx);
                }
                if let Some(cb) = &on_change_hsva {
                    cb(next_hsva, window, cx);
                }
                window.refresh();
            }
        };
        let emit_down = emit.clone();
        let emit_drag = emit.clone();
        let emit_key = emit;

        let st_down = state_entity.clone();
        let st_up = state_entity.clone();
        let st_up_out = state_entity.clone();
        let st_drag = state_entity.clone();

        let loupe_el = (loupe_alpha > 0.0).then(|| {
            let ld = LOUPE_D * loupe_scale;
            let anchor_bottom = TRACK_H + LOUPE_GAP;
            div()
                .absolute()
                .left(px(thumb_cx))
                .bottom(px(anchor_bottom))
                .w(px(0.0))
                .flex()
                .flex_row()
                .justify_center()
                .child(
                    swatch_circle(cur_rgba, ld, 3.0, &self.theme)
                        .flex_none()
                        .opacity(loupe_alpha),
                )
        });

        let track_el = div()
            .id(el_id.clone())
            .block_mouse_except_scroll()
            .w(px(width))
            .h(px(TRACK_H))
            .flex_none()
            .relative()
            .rounded_full()
            .when(disabled && !show_value, |d| d.opacity(DISABLED_OPACITY))
            .when(!disabled, |d| {
                d.cursor_pointer()
                    .on_key_down(move |ev: &KeyDownEvent, window, cx| {
                        let m = ev.keystroke.modifiers;
                        if m.control || m.alt || m.platform || m.function {
                            return;
                        }
                        let mult = if m.shift { 10.0 } else { 1.0 };
                        let cur_t =
                            state_entity.update(cx, |s, _| channel.fraction(s.hsva, s.last_rgba));
                        let next_t = match ev.keystroke.key.as_str() {
                            "left" | "down" => Some(step_fraction(cur_t, -0.01 * mult, step_frac)),
                            "right" | "up" => Some(step_fraction(cur_t, 0.01 * mult, step_frac)),
                            "pagedown" => Some(step_fraction(cur_t, -0.10, step_frac)),
                            "pageup" => Some(step_fraction(cur_t, 0.10, step_frac)),
                            "home" => Some(0.0),
                            "end" => Some(1.0),
                            _ => None,
                        };
                        if let Some(nt) = next_t {
                            cx.stop_propagation();
                            emit_key(nt, false, window, cx);
                        }
                    })
            })
            .child(
                canvas(
                    move |b, _, _| bounds_cell.set(b),
                    move |b, (), window, _| {
                        paint_track(window, b, channel, cur_hsva, cur_rgba);
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(
                swatch_circle(cur_rgba, thumb_d, 3.0, &self.theme)
                    .absolute()
                    .left(px(thumb_left))
                    .top(px(thumb_top)),
            )
            .when_some(loupe_el, |d, l| d.child(l))
            .when(!disabled, |d| {
                d.on_mouse_down(MouseButton::Left, move |e, window, cx| {
                    st_down.update(cx, |s, _| s.pressed = true);
                    let b = down_bounds.get();
                    let next_t = slider_fraction_from_x(
                        f32::from(e.position.x),
                        f32::from(b.left()),
                        f32::from(b.size.width),
                        step_frac,
                    );
                    emit_down(next_t, false, window, cx);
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
                .on_drag(ColorSliderDrag(drag_id), |_, _, _, cx| {
                    cx.new(|_| DragGhost)
                })
                .on_drag_move::<ColorSliderDrag>(move |ev, window, cx| {
                    if ev.drag(cx).0 == id {
                        st_drag.update(cx, |s, _| {
                            s.pressed = true;
                            s.dragging = true;
                        });
                        let b = ev.bounds;
                        let next_t = slider_fraction_from_x(
                            f32::from(ev.event.position.x),
                            f32::from(b.left()),
                            f32::from(b.size.width),
                            step_frac,
                        );
                        emit_drag(next_t, true, window, cx);
                    }
                })
            });

        let probe_id = el_id.to_string();
        let track_wired = focus::wire(track_el, focus, &el_id, TRACK_R, ring);
        let track_marked = mark(track_wired, BoxKind::Widget, probe_id, false);

        if let Some(rolling) = rolling_el {
            div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .when(disabled, |d| d.opacity(DISABLED_OPACITY))
                .child(track_marked)
                .child(
                    div()
                        .min_w(px(46.0))
                        .flex()
                        .flex_row()
                        .justify_end()
                        .whitespace_nowrap()
                        .child(rolling),
                )
                .into_any_element()
        } else {
            track_marked.into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{AnyElement, Context, Render, TestAppContext, div, px};
    use mk_theme::{Theme, rgb};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing as mtest;
    use crate::testing;

    #[test]
    fn channel_fraction_and_step_clamp() {
        let hsva = Hsva::new(180.0, 0.5, 0.8, 0.4);
        let rgba = hsva_to_rgba(hsva);
        assert!((ColorChannel::Hue.fraction(hsva, rgba) - 0.5).abs() < 1e-3);
        assert!((ColorChannel::Saturation.fraction(hsva, rgba) - 0.5).abs() < 1e-3);
        assert!((ColorChannel::Value.fraction(hsva, rgba) - 0.8).abs() < 1e-3);
        assert!((ColorChannel::Alpha.fraction(hsva, rgba) - 0.4).abs() < 1e-3);

        assert_eq!(step_fraction(0.95, 0.10, None), 1.0);
        assert_eq!(step_fraction(0.05, -0.10, None), 0.0);
        assert!((step_fraction(0.50, 0.01, None) - 0.51).abs() < 1e-6);
    }

    type BuildHostFn = Box<dyn Fn(&mut Window, &mut Context<Host>) -> AnyElement>;

    struct Host {
        build: BuildHostFn,
    }

    impl Render for Host {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(420.0))
                .p(px(24.0))
                .pt(px(56.0))
                .child((self.build)(window, cx))
        }
    }

    #[gpui::test]
    fn color_slider_keys_settle_and_respect_reduced_motion(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let color = Rc::new(Cell::new(Hsva::new(180.0, 1.0, 1.0, 1.0)));
        let cc = color.clone();
        let (_h, vcx) = testing::open_window(cx, move |_, _| Host {
            build: Box::new(move |_, _| {
                let c2 = cc.clone();
                ColorSlider::new("cs-keys", &t)
                    .channel(ColorChannel::Hue)
                    .hsva(c2.get())
                    .show_value(true)
                    .on_change_hsva(move |next, w, _| {
                        c2.set(next);
                        w.refresh();
                    })
                    .into_any_element()
            }),
        });
        mtest::assert_idle(vcx);

        // Tab focuses the slider; Right steps +1 % (+3.6°); Shift+Right steps +10 % (+36°).
        testing::press(vcx, "tab right");
        assert!((color.get().h - 183.6).abs() < 0.2, "got {}", color.get().h);
        testing::press(vcx, "shift-right");
        assert!((color.get().h - 219.6).abs() < 0.5, "got {}", color.get().h);
        testing::press(vcx, "home");
        assert!((color.get().h - 0.0).abs() < 0.1);
        testing::press(vcx, "end");
        assert!((color.get().h - 360.0).abs() < 0.1);

        mtest::settle(vcx);
        mtest::assert_idle(vcx);

        // Under reduced motion, updates stay idle immediately.
        let _reduced = mtest::reduced_motion_override(true);
        testing::press(vcx, "left");
        assert!(color.get().h < 358.0);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn color_slider_disabled_and_layout_audit(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let hits = Rc::new(Cell::new(0usize));
        let h2 = hits.clone();
        let (_h, vcx) = testing::open_window(cx, move |_, _| Host {
            build: Box::new(move |_, _| {
                let h3 = h2.clone();
                let root = div()
                    .w(px(360.0))
                    .p(px(24.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        ColorSlider::new("cs-hue", &t)
                            .channel(ColorChannel::Hue)
                            .color(rgb(0xFF8800))
                            .show_value(true)
                            .width(220.0),
                    )
                    .child(
                        ColorSlider::new("cs-alpha", &t)
                            .channel(ColorChannel::Alpha)
                            .color(Rgba {
                                r: 0.0,
                                g: 0.67,
                                b: 1.0,
                                a: 0.5,
                            })
                            .show_value(true)
                            .width(220.0),
                    )
                    .child(
                        ColorSlider::new("cs-off", &t)
                            .channel(ColorChannel::Saturation)
                            .color(rgb(0x00AAFF))
                            .disabled(true)
                            .width(220.0)
                            .on_change(move |_, _, _| {
                                h3.set(h3.get() + 1);
                            }),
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

        testing::press(vcx, "tab right");
        testing::click_id(vcx, "cs-off");
        assert_eq!(hits.get(), 0);
        mtest::assert_idle(vcx);
    }
}
