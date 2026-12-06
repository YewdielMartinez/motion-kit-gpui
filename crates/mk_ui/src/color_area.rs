//! `ColorArea`: 2D saturation (`0..1` X) × brightness (`1..0` Y) canvas at the current hue.
//!
//! Pressing glides the thumb (`350 ms` `SWATCH`) and dragging tracks the pointer with `0.0` lag.
//! Grabbing grows the thumb and pops a floating loupe (flipping below near the top edge so
//! clipping containers never cut it).

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, BorderStyle, Bounds, Corners, CursorStyle, Edges, ElementId, Empty, IntoElement,
    KeyDownEvent, MouseButton, Pixels, RenderOnce, Rgba, SharedString, Window, canvas, div,
    linear_color_stop, linear_gradient, prelude::*, px, quad, transparent_black,
};
use mk_theme::{Radius, Theme};

use crate::color_math::{Hsva, hsva_to_rgba, rgba_to_hsva_preserving, same_color_8bit, wrap_hue};
use crate::color_slider::swatch_circle;
use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{DISABLED_OPACITY, Tween, ease, lerp, reduced_motion};

type RgbaFn = dyn Fn(Rgba, &mut Window, &mut App) + 'static;
type HsvaFn = dyn Fn(Hsva, &mut Window, &mut App) + 'static;

const AREA_RADIUS: f32 = Radius::SM; // 12 px
const THUMB_D: f32 = 24.0;
const THUMB_GRAB_SCALE: f32 = 1.25;
const LOUPE_D: f32 = 42.0;
const LOUPE_GAP: f32 = 10.0;
/// Room (px) the loupe needs above the thumb center before flipping below.
const LOUPE_ROOM: f32 = 70.0;

const GLIDE_DUR: Duration = Duration::from_millis(350);
const GRAB_DUR: Duration = Duration::from_millis(250);
const LOUPE_POP_DUR: Duration = Duration::from_millis(300);
const LOUPE_FADE_DUR: Duration = Duration::from_millis(180);

/// Maps pointer `(px, py)` in `bounds` to normalized `(s, v)` in `0.0..=1.0`.
pub(crate) fn area_sv_from_point(
    px_x: f32,
    px_y: f32,
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    step: f32,
) -> (f32, f32) {
    let s_raw = if width > 0.0 {
        ((px_x - left) / width).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let v_raw = if height > 0.0 {
        (1.0 - (px_y - top) / height).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (snap01(s_raw, step), snap01(v_raw, step))
}

/// Returns `true` when the thumb center is too close to the top edge and the loupe must flip below.
pub(crate) fn loupe_below(thumb_y: f32) -> bool {
    thumb_y < LOUPE_ROOM
}

fn snap01(v: f32, step: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if step > 0.0 && step < 1.0 {
        ((v / step).round() * step).clamp(0.0, 1.0)
    } else {
        v
    }
}

struct DragGhost;

impl gpui::Render for DragGhost {
    fn render(&mut self, _window: &mut Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        Empty
    }
}

struct ColorAreaDrag(SharedString);

struct ColorAreaState {
    pos_x: Tween<f32>,
    pos_y: Tween<f32>,
    grab: Tween<f32>,
    loupe_scale: Tween<f32>,
    loupe_alpha: Tween<f32>,
    pressed: bool,
    dragging: bool,
    drag_updated: bool,
    hsva: Hsva,
    last_rgba: Rgba,
    last_explicit_hsva: Option<Hsva>,
    last_hue_override: Option<f32>,
    initialized: bool,
}

impl ColorAreaState {
    fn new(hsva: Hsva, rgba: Rgba, explicit_hsva: Option<Hsva>, hue_override: Option<f32>) -> Self {
        Self {
            pos_x: Tween::new(hsva.s.clamp(0.0, 1.0)),
            pos_y: Tween::new((1.0 - hsva.v).clamp(0.0, 1.0)),
            grab: Tween::new(0.0),
            loupe_scale: Tween::new(0.6),
            loupe_alpha: Tween::new(0.0),
            pressed: false,
            dragging: false,
            drag_updated: false,
            hsva,
            last_rgba: rgba,
            last_explicit_hsva: explicit_hsva,
            last_hue_override: hue_override,
            initialized: true,
        }
    }
}

/// 2D saturation (`0..1` X) × brightness (`1..0` Y) color area at the current hue.
///
/// ```ignore
/// ColorArea::new("picker-area", &theme)
///     .hsva(color)
///     .on_change_hsva(|next, _, cx| { /* store next */ })
/// ```
#[derive(IntoElement)]
pub struct ColorArea {
    id: SharedString,
    theme: Theme,
    color: Rgba,
    explicit_hsva: Option<Hsva>,
    hue_override: Option<f32>,
    width: f32,
    height: f32,
    step: f32,
    disabled: bool,
    focusable: bool,
    on_change: Option<Rc<RgbaFn>>,
    on_change_hsva: Option<Rc<HsvaFn>>,
}

impl ColorArea {
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            color: Rgba {
                r: 1.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            explicit_hsva: None,
            hue_override: None,
            width: 240.0,
            height: 176.0,
            step: 0.01,
            disabled: false,
            focusable: true,
            on_change: None,
            on_change_hsva: None,
        }
    }

    pub fn color(mut self, color: Rgba) -> Self {
        self.color = color;
        self
    }

    /// Sets the color in [`Hsva`] directly so hue and saturation stay exact on greys and black.
    pub fn hsva(mut self, hsva: Hsva) -> Self {
        self.explicit_hsva = Some(hsva);
        self.color = hsva_to_rgba(hsva);
        self
    }

    /// Overrides the displayed hue (`0..360`) even when the color is grey or black.
    pub fn hue(mut self, hue: f32) -> Self {
        self.hue_override = Some(wrap_hue(hue));
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(64.0);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(64.0);
        self
    }

    /// Keyboard / pointer quantization step in `0..1` (default `0.01` = 1 %).
    pub fn step(mut self, step: f32) -> Self {
        self.step = step.clamp(0.001, 0.5);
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
}

fn paint_area(window: &mut Window, bounds: Bounds<Pixels>, hue: f32) {
    let white = Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    let pure_hue = hsva_to_rgba(Hsva::new(hue, 1.0, 1.0, 1.0));
    let clear_black = Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };
    let black = Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };

    // Base horizontal saturation gradient: white (left) -> pure hue (right).
    window.paint_quad(quad(
        bounds,
        Corners::all(px(AREA_RADIUS)),
        linear_gradient(
            90.0,
            linear_color_stop(white, 0.0),
            linear_color_stop(pure_hue, 1.0),
        ),
        Edges::all(px(0.0)),
        transparent_black(),
        BorderStyle::Solid,
    ));

    // Vertical brightness overlay: transparent (top) -> black (bottom) + 1 px inner rim.
    window.paint_quad(quad(
        bounds,
        Corners::all(px(AREA_RADIUS)),
        linear_gradient(
            180.0,
            linear_color_stop(clear_black, 0.0),
            linear_color_stop(black, 1.0),
        ),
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

impl RenderOnce for ColorArea {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ring = self.theme.focus_ring();
        let width = self.width;
        let height = self.height;
        let step = self.step;
        let disabled = self.disabled;
        let id = self.id.clone();
        let drag_id = self.id.clone();
        let el_id = ElementId::from(self.id);
        let focus = (!disabled
            && self.focusable
            && (self.on_change.is_some() || self.on_change_hsva.is_some()))
        .then(|| focus::handle(window, cx, &el_id));

        let mut init_hsva = self.explicit_hsva.unwrap_or_else(|| {
            rgba_to_hsva_preserving(self.color, self.hue_override.unwrap_or(0.0), 0.0)
        });
        if let Some(h) = self.hue_override {
            init_hsva.h = h;
        }

        let state_key = ElementId::NamedChild(
            Box::new(el_id.clone()),
            SharedString::new_static("mk-color-area-state"),
        );
        let state_entity = window.use_keyed_state(state_key, cx, |_, _| {
            ColorAreaState::new(init_hsva, self.color, self.explicit_hsva, self.hue_override)
        });

        let has_drag = cx.has_active_drag();
        let prop_rgba = self.color;
        let prop_hsva = self.explicit_hsva;
        let prop_hue = self.hue_override;

        let (shown_x, shown_y, grab_k, loupe_scale, loupe_alpha, cur_hsva, cur_rgba) = state_entity
            .update(cx, |s, _| {
                if s.dragging && !has_drag {
                    s.dragging = false;
                    s.pressed = false;
                }
                if !s.initialized {
                    *s = ColorAreaState::new(init_hsva, prop_rgba, prop_hsva, prop_hue);
                }

                let external_changed = prop_hsva != s.last_explicit_hsva
                    || prop_hue != s.last_hue_override
                    || !same_color_8bit(prop_rgba, s.last_rgba);
                if external_changed {
                    s.last_rgba = prop_rgba;
                    s.last_explicit_hsva = prop_hsva;
                    s.last_hue_override = prop_hue;
                    let mut next_hsva = prop_hsva.unwrap_or_else(|| {
                        rgba_to_hsva_preserving(prop_rgba, prop_hue.unwrap_or(s.hsva.h), s.hsva.s)
                    });
                    if let Some(h) = prop_hue {
                        next_hsva.h = h;
                    }
                    s.hsva = next_hsva;
                    let nx = next_hsva.s.clamp(0.0, 1.0);
                    let ny = (1.0 - next_hsva.v).clamp(0.0, 1.0);
                    if s.drag_updated {
                        s.pos_x.set(nx);
                        s.pos_y.set(ny);
                    } else {
                        s.pos_x.to(nx, GLIDE_DUR, ease::SWATCH);
                        s.pos_y.to(ny, GLIDE_DUR, ease::SWATCH);
                    }
                }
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

                let x = s.pos_x.tick(window);
                let y = s.pos_y.tick(window);
                let grab_k = s.grab.tick(window);
                let l_alpha = s.loupe_alpha.tick(window).clamp(0.0, 1.0);
                let l_scale = if l_alpha > 0.0 {
                    s.loupe_scale.tick(window).max(0.2)
                } else {
                    0.6
                };
                (x, y, grab_k, l_scale, l_alpha, s.hsva, s.last_rgba)
            });

        let thumb_d = lerp(THUMB_D, THUMB_D * THUMB_GRAB_SCALE, grab_k);
        let thumb_x = shown_x * width;
        let thumb_y = shown_y * height;

        let bounds_cell = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let down_bounds = bounds_cell.clone();

        let on_change = self.on_change;
        let on_change_hsva = self.on_change_hsva;
        let emit = {
            let state_entity = state_entity.clone();
            move |next_s: f32, next_v: f32, is_drag: bool, window: &mut Window, cx: &mut App| {
                let (next_hsva, next_rgba) = state_entity.update(cx, |s, _| {
                    let nh = Hsva {
                        h: s.hsva.h,
                        s: next_s.clamp(0.0, 1.0),
                        v: next_v.clamp(0.0, 1.0),
                        a: s.hsva.a,
                    };
                    let nr = hsva_to_rgba(nh);
                    s.hsva = nh;
                    s.last_rgba = nr;
                    s.drag_updated = is_drag;
                    let nx = nh.s;
                    let ny = 1.0 - nh.v;
                    if is_drag {
                        s.pos_x.set(nx);
                        s.pos_y.set(ny);
                    } else {
                        s.pos_x.to(nx, GLIDE_DUR, ease::SWATCH);
                        s.pos_y.to(ny, GLIDE_DUR, ease::SWATCH);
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
            let below = loupe_below(thumb_y);
            let loupe_top = if below {
                thumb_y + thumb_d * 0.5 + LOUPE_GAP
            } else {
                thumb_y - thumb_d * 0.5 - LOUPE_GAP - ld
            };
            div()
                .absolute()
                .left(px(thumb_x))
                .top(px(loupe_top))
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

        let area_el = div()
            .id(el_id.clone())
            .block_mouse_except_scroll()
            .w(px(width))
            .h(px(height))
            .flex_none()
            .relative()
            .rounded(px(AREA_RADIUS))
            .when(disabled, |d| d.opacity(DISABLED_OPACITY))
            .when(!disabled, |d| {
                d.cursor(CursorStyle::Crosshair).on_key_down(
                    move |ev: &KeyDownEvent, window, cx| {
                        let m = ev.keystroke.modifiers;
                        if m.control || m.alt || m.platform || m.function {
                            return;
                        }
                        let mult = if m.shift { 10.0 } else { 1.0 };
                        let cur = state_entity.read(cx).hsva;
                        let delta = step * mult;
                        let next: Option<(f32, f32)> = match ev.keystroke.key.as_str() {
                            "left" => Some((snap01(cur.s - delta, step), cur.v)),
                            "right" => Some((snap01(cur.s + delta, step), cur.v)),
                            "up" => Some((cur.s, snap01(cur.v + delta, step))),
                            "down" => Some((cur.s, snap01(cur.v - delta, step))),
                            "pageup" => Some((cur.s, snap01(cur.v + step * 10.0, step))),
                            "pagedown" => Some((cur.s, snap01(cur.v - step * 10.0, step))),
                            "home" => Some((0.0, cur.v)),
                            "end" => Some((1.0, cur.v)),
                            _ => None,
                        };
                        if let Some((ns, nv)) = next {
                            cx.stop_propagation();
                            emit_key(ns, nv, false, window, cx);
                        }
                    },
                )
            })
            .child(
                canvas(
                    move |b, _, _| bounds_cell.set(b),
                    move |b, (), window, _| {
                        paint_area(window, b, cur_hsva.h);
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(
                swatch_circle(cur_rgba, thumb_d, 3.0, &self.theme)
                    .absolute()
                    .left(px(thumb_x - thumb_d * 0.5))
                    .top(px(thumb_y - thumb_d * 0.5)),
            )
            .when_some(loupe_el, |d, l| d.child(l))
            .when(!disabled, |d| {
                d.on_mouse_down(MouseButton::Left, move |e, window, cx| {
                    st_down.update(cx, |s, _| s.pressed = true);
                    let b = down_bounds.get();
                    let (ns, nv) = area_sv_from_point(
                        f32::from(e.position.x),
                        f32::from(e.position.y),
                        f32::from(b.left()),
                        f32::from(b.top()),
                        f32::from(b.size.width),
                        f32::from(b.size.height),
                        step,
                    );
                    emit_down(ns, nv, false, window, cx);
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
                .on_drag(ColorAreaDrag(drag_id), |_, _, _, cx| cx.new(|_| DragGhost))
                .on_drag_move::<ColorAreaDrag>(move |ev, window, cx| {
                    if ev.drag(cx).0 == id {
                        st_drag.update(cx, |s, _| {
                            s.pressed = true;
                            s.dragging = true;
                        });
                        let b = ev.bounds;
                        let (ns, nv) = area_sv_from_point(
                            f32::from(ev.event.position.x),
                            f32::from(ev.event.position.y),
                            f32::from(b.left()),
                            f32::from(b.top()),
                            f32::from(b.size.width),
                            f32::from(b.size.height),
                            step,
                        );
                        emit_drag(ns, nv, true, window, cx);
                    }
                })
            });

        let probe_id = el_id.to_string();
        let wired = focus::wire(area_el, focus, &el_id, AREA_RADIUS, ring);
        mark(wired, BoxKind::Widget, probe_id, false)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{AnyElement, Context, Render, TestAppContext, div, px};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing as mtest;
    use crate::testing;

    #[test]
    fn area_point_and_loupe_flip_math() {
        let (s, v) = area_sv_from_point(120.0, 44.0, 0.0, 0.0, 240.0, 176.0, 0.01);
        assert!((s - 0.50).abs() < 1e-3);
        assert!((v - 0.75).abs() < 1e-3);
        assert!(loupe_below(12.0));
        assert!(!loupe_below(100.0));
    }

    type BuildHostFn = Box<dyn Fn(&mut Window, &mut Context<Host>) -> AnyElement>;

    struct Host {
        build: BuildHostFn,
    }

    impl Render for Host {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(400.0))
                .p(px(32.0))
                .pt(px(64.0))
                .child((self.build)(window, cx))
        }
    }

    #[gpui::test]
    fn color_area_keyboard_and_pointer_settle_to_idle(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let color = Rc::new(Cell::new(Hsva::new(200.0, 0.5, 0.5, 1.0)));
        let cc = color.clone();
        let (_h, vcx) = testing::open_window(cx, move |_, _| Host {
            build: Box::new(move |_, _| {
                let c2 = cc.clone();
                ColorArea::new("ca-keys", &t)
                    .hsva(c2.get())
                    .on_change_hsva(move |next, w, _| {
                        c2.set(next);
                        w.refresh();
                    })
                    .into_any_element()
            }),
        });
        mtest::assert_idle(vcx);

        testing::press(vcx, "tab right up");
        assert!((color.get().s - 0.51).abs() < 1e-3);
        assert!((color.get().v - 0.51).abs() < 1e-3);

        testing::press(vcx, "shift-right shift-down");
        assert!((color.get().s - 0.61).abs() < 1e-3);
        assert!((color.get().v - 0.41).abs() < 1e-3);

        testing::press(vcx, "home");
        assert!((color.get().s - 0.0).abs() < 1e-3);
        testing::press(vcx, "end");
        assert!((color.get().s - 1.0).abs() < 1e-3);

        mtest::settle(vcx);
        mtest::assert_idle(vcx);

        let _reduced = mtest::reduced_motion_override(true);
        testing::press(vcx, "left");
        assert!((color.get().s - 0.99).abs() < 1e-3);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn color_area_disabled_and_layout_audit(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let hits = Rc::new(Cell::new(0usize));
        let h2 = hits.clone();
        let (_h, vcx) = testing::open_window(cx, move |_, _| Host {
            build: Box::new(move |_, _| {
                let h3 = h2.clone();
                let root = div()
                    .w(px(320.0))
                    .p(px(24.0))
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
                    .child(ColorArea::new("ca-live", &t).hsva(Hsva::new(32.0, 0.8, 0.9, 1.0)))
                    .child(ColorArea::new("ca-off", &t).disabled(true).on_change(
                        move |_, _, _| {
                            h3.set(h3.get() + 1);
                        },
                    ));
                mark(root, BoxKind::Region, "root", false).into_any_element()
            }),
        });

        let frame = measure(vcx, 380.0, 480.0);
        let mut bad = Vec::new();
        let at = |what: &str| what.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "layout audit failed: {bad:?}");
        mtest::assert_idle(vcx);

        testing::click_id(vcx, "ca-off");
        assert_eq!(hits.get(), 0);
        mtest::assert_idle(vcx);
    }
}
