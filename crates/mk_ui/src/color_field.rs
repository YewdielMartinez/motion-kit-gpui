//! `ColorField`: `TextField` paired with a `24 px` live color swatch.
//!
//! Typing a valid CSS color (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`, `hsl()`,
//! `hsla()`) transitions the swatch smoothly (`250 ms`); partial unparsed text marks the swatch
//! with a dashed outline. Confirming (`Enter` or blur) reformats the text in the chosen
//! [`ColorFormat`], pops the swatch, and fires `on_change`; invalid or empty text triggers
//! [`motion::shake`] and reverts to the last valid color. `Escape` reverts without shaking.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, BorderStyle, Corners, Edges, ElementId, Entity, Focusable, IntoElement, MouseButton,
    RenderOnce, Rgba, SharedString, Subscription, Window, canvas, div, fill, prelude::*, px, quad,
    transparent_black,
};
use mk_theme::{Radius, Theme};

use crate::color_math::{
    ColorFormat, format_color, paint_checkerboard, parse_color, same_color_8bit,
};
use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{
    self, DISABLED_OPACITY, SHAKE_FIELD_AMPLITUDE, SHAKE_FIELD_DURATION, Tween, ease,
    reduced_motion, shake_with,
};
use crate::text_field::{TextField, TextFieldEvent};

type RgbaFn = dyn Fn(Rgba, &mut Window, &mut App) + 'static;

const FIELD_H: f32 = 36.0;
const FIELD_RADIUS: f32 = Radius::SM; // 12 px
const SWATCH_SIZE: f32 = 24.0;
const SWATCH_RADIUS: f32 = 8.0;
const SWATCH_TRANSITION: Duration = Duration::from_millis(250);
const POP_DURATION: Duration = Duration::from_millis(300);

/// Which side of the [`ColorField`] displays the `24 px` color swatch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SwatchSide {
    /// Swatch on the left of the text input (default).
    #[default]
    Left,
    /// Swatch on the right of the text input.
    Right,
}

fn normalize_alpha(color: Rgba, alpha: bool) -> Rgba {
    if alpha {
        color
    } else {
        Rgba { a: 1.0, ..color }
    }
}

struct ColorFieldConfig {
    theme: Theme,
    format: ColorFormat,
    alpha: bool,
    disabled: bool,
    read_only: bool,
    on_change: Option<Rc<RgbaFn>>,
}

struct ColorFieldState {
    input: Entity<TextField>,
    last_valid: Rgba,
    last_prop: Rgba,
    last_format: ColorFormat,
    last_alpha: bool,
    swatch: Tween<Rgba>,
    pop_at: Option<Instant>,
    shook_at: Option<Instant>,
    unparsed: bool,
    config: Rc<RefCell<ColorFieldConfig>>,
    _sub: Subscription,
}

impl ColorFieldState {
    fn new(
        initial_color: Rgba,
        placeholder: SharedString,
        config: ColorFieldConfig,
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) -> Self {
        let initial_valid = normalize_alpha(initial_color, config.alpha);
        let initial_text = format_color(initial_valid, config.format, config.alpha);
        let theme = config.theme;
        let disabled = config.disabled;
        let read_only = config.read_only;
        let format = config.format;
        let alpha = config.alpha;

        let tf = cx.new(|cx| {
            TextField::new(theme, cx)
                .bare()
                .monospace(true)
                .placeholder(placeholder)
                .with_text(&initial_text)
                .disabled(disabled)
                .read_only(read_only)
        });

        let cfg = Rc::new(RefCell::new(config));
        let sub = cx.subscribe_in(
            &tf,
            window,
            move |st: &mut ColorFieldState, field, ev: &TextFieldEvent, window, cx| {
                let (format, alpha, disabled, read_only, on_change) = {
                    let c = st.config.borrow();
                    (
                        c.format,
                        c.alpha,
                        c.disabled,
                        c.read_only,
                        c.on_change.clone(),
                    )
                };
                match ev {
                    TextFieldEvent::Changed => {
                        let text = field.read(cx).text();
                        if let Some(parsed) = parse_color(text) {
                            let shown = normalize_alpha(parsed, alpha);
                            st.swatch.to(shown, SWATCH_TRANSITION, ease::FLOW);
                            st.unparsed = false;
                        } else {
                            st.unparsed = !text.trim().is_empty();
                        }
                        window.refresh();
                    }
                    TextFieldEvent::Submit | TextFieldEvent::Blur => {
                        if disabled || read_only {
                            return;
                        }
                        let text = field.read(cx).text().to_string();
                        if let Some(parsed) = parse_color(&text) {
                            let next = normalize_alpha(parsed, alpha);
                            let formatted = format_color(next, format, alpha);
                            let changed = !same_color_8bit(next, st.last_valid);
                            st.last_valid = next;
                            st.unparsed = false;
                            st.swatch.to(next, SWATCH_TRANSITION, ease::FLOW);
                            field.update(cx, |f, cx| {
                                f.set_text(&formatted, cx);
                                f.set_invalid(false, cx);
                            });
                            if changed {
                                st.pop_at = Some(motion::now());
                                if let Some(cb) = on_change {
                                    cb(next, window, cx);
                                }
                            }
                            window.refresh();
                        } else {
                            let reverted = format_color(st.last_valid, format, alpha);
                            st.unparsed = false;
                            st.shook_at = Some(motion::now());
                            st.swatch.to(st.last_valid, SWATCH_TRANSITION, ease::FLOW);
                            field.update(cx, |f, cx| {
                                f.set_text(&reverted, cx);
                                f.set_invalid(false, cx);
                            });
                            window.refresh();
                        }
                    }
                    TextFieldEvent::Cancel => {
                        if disabled || read_only {
                            return;
                        }
                        let reverted = format_color(st.last_valid, format, alpha);
                        st.unparsed = false;
                        st.swatch.to(st.last_valid, SWATCH_TRANSITION, ease::FLOW);
                        field.update(cx, |f, cx| {
                            f.set_text(&reverted, cx);
                            f.set_invalid(false, cx);
                        });
                        window.refresh();
                    }
                    _ => {}
                }
            },
        );

        Self {
            input: tf,
            last_valid: initial_valid,
            last_prop: initial_valid,
            last_format: format,
            last_alpha: alpha,
            swatch: Tween::new(initial_valid),
            pop_at: None,
            shook_at: None,
            unparsed: false,
            config: cfg,
            _sub: sub,
        }
    }
}

/// Color text input with a `24 px` live preview swatch, smooth valid color transition,
/// dashed unparsed indicator, pop on commit, and error shake on invalid submit/blur.
///
/// ```ignore
/// ColorField::new("accent-hex", &theme)
///     .color(color)
///     .format(ColorFormat::Hex)
///     .on_change(|next, _, cx| { /* store next */ })
/// ```
#[derive(IntoElement)]
pub struct ColorField {
    id: SharedString,
    theme: Theme,
    color: Rgba,
    format: ColorFormat,
    alpha: bool,
    swatch_side: SwatchSide,
    width: Option<f32>,
    placeholder: SharedString,
    disabled: bool,
    read_only: bool,
    on_change: Option<Rc<RgbaFn>>,
}

impl ColorField {
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            color: Rgba {
                r: 1.0,
                g: 0.533,
                b: 0.0,
                a: 1.0,
            },
            format: ColorFormat::Hex,
            alpha: false,
            swatch_side: SwatchSide::Left,
            width: Some(220.0),
            placeholder: SharedString::new_static("#rrggbb"),
            disabled: false,
            read_only: false,
            on_change: None,
        }
    }

    pub fn color(mut self, color: Rgba) -> Self {
        self.color = color;
        self
    }

    pub fn format(mut self, format: ColorFormat) -> Self {
        self.format = format;
        self
    }

    /// Preserves alpha (`false` forces committed and displayed colors to be opaque).
    pub fn alpha(mut self, alpha: bool) -> Self {
        self.alpha = alpha;
        self
    }

    pub fn swatch_side(mut self, side: SwatchSide) -> Self {
        self.swatch_side = side;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width.max(120.0));
        self
    }

    pub fn w_full(mut self) -> Self {
        self.width = None;
        self
    }

    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    pub fn on_change(mut self, f: impl Fn(Rgba, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ColorField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = self.theme;
        let c = theme.colors;
        let ring = theme.focus_ring();
        let el_id = ElementId::from(self.id.clone());
        let state_key = ElementId::NamedChild(
            Box::new(el_id.clone()),
            SharedString::new_static("mk-color-field-state"),
        );

        let prop_color = normalize_alpha(self.color, self.alpha);
        let format = self.format;
        let alpha = self.alpha;
        let disabled = self.disabled;
        let read_only = self.read_only;
        let placeholder = self.placeholder;
        let on_change = self.on_change;

        let state_entity = window.use_keyed_state(state_key, cx, |window, cx| {
            ColorFieldState::new(
                prop_color,
                placeholder,
                ColorFieldConfig {
                    theme,
                    format,
                    alpha,
                    disabled,
                    read_only,
                    on_change: on_change.clone(),
                },
                window,
                cx,
            )
        });

        let (input, swatch_color, pop_scale, shook_at, unparsed, input_focus) = state_entity
            .update(cx, |s, cx| {
                let (prev_theme, prev_disabled, prev_ro) = {
                    let cfg = s.config.borrow();
                    (cfg.theme, cfg.disabled, cfg.read_only)
                };
                *s.config.borrow_mut() = ColorFieldConfig {
                    theme,
                    format,
                    alpha,
                    disabled,
                    read_only,
                    on_change,
                };

                let prop_changed = !same_color_8bit(prop_color, s.last_prop)
                    || format != s.last_format
                    || alpha != s.last_alpha;
                if prop_changed {
                    s.last_prop = prop_color;
                    s.last_valid = prop_color;
                    s.last_format = format;
                    s.last_alpha = alpha;
                    s.unparsed = false;
                    s.swatch.to(prop_color, SWATCH_TRANSITION, ease::FLOW);
                    let formatted = format_color(prop_color, format, alpha);
                    s.input.update(cx, |f, cx| f.set_text(&formatted, cx));
                }

                if prev_theme != theme || prev_disabled != disabled || prev_ro != read_only {
                    s.input.update(cx, |f, cx| {
                        f.set_theme(theme, cx);
                        f.set_disabled(disabled, cx);
                        f.set_read_only(read_only, cx);
                    });
                }

                let sw = s.swatch.tick(window);
                let pop_scale = if let Some(t0) = s.pop_at {
                    let p = motion::progress(t0, POP_DURATION, motion::now());
                    if p < 1.0 && !reduced_motion() {
                        motion::request_frame(window);
                        motion::lerp(1.18, 1.0, ease::POP.solve(p))
                    } else {
                        1.0
                    }
                } else {
                    1.0
                };

                let focus_h = s.input.read(cx).focus_handle(cx);
                (
                    s.input.clone(),
                    sw,
                    pop_scale,
                    s.shook_at,
                    s.unparsed,
                    focus_h,
                )
            });

        let is_focused = input_focus.is_focused(window) && !disabled;
        let border_color = if is_focused { ring } else { c.surface_3 };
        let rim = Rgba { a: 0.22, ..c.text };
        let dash_color = c.muted;

        let swatch_el = div()
            .size(px(SWATCH_SIZE))
            .flex_none()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .when(disabled, |d| d.opacity(DISABLED_OPACITY))
            .child(
                div().size(px(SWATCH_SIZE * pop_scale)).flex_none().child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, (), window, _| {
                            if swatch_color.a < 0.999 {
                                paint_checkerboard(window, bounds, SWATCH_RADIUS, 6.0);
                            }
                            window.paint_quad(
                                fill(bounds, swatch_color).corner_radii(px(SWATCH_RADIUS)),
                            );
                            window.paint_quad(quad(
                                bounds,
                                Corners::all(px(SWATCH_RADIUS)),
                                transparent_black(),
                                Edges::all(px(1.0)),
                                rim,
                                BorderStyle::Solid,
                            ));
                            if unparsed {
                                window.paint_quad(quad(
                                    bounds.dilate(px(2.0)),
                                    Corners::all(px(SWATCH_RADIUS + 2.0)),
                                    transparent_black(),
                                    Edges::all(px(2.0)),
                                    dash_color,
                                    BorderStyle::Dashed,
                                ));
                            }
                        },
                    )
                    .size_full(),
                ),
            );

        let text_el = div().flex_1().min_w(px(0.0)).child(input);

        let id_str = el_id.to_string();
        let dbg_id = id_str.clone();
        let focus_click = input_focus.clone();
        let mut box_el = div()
            .id(el_id)
            .debug_selector(move || dbg_id)
            .relative()
            .h(px(FIELD_H))
            .when_some(self.width, |d, w| d.w(px(w)))
            .when(self.width.is_none(), |d| d.w_full())
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .rounded(px(FIELD_RADIUS))
            .bg(c.surface_3)
            .border_2()
            .border_color(border_color);
        box_el = match self.swatch_side {
            SwatchSide::Left => box_el
                .pl(px(6.0))
                .pr(px(10.0))
                .child(swatch_el)
                .child(text_el),
            SwatchSide::Right => box_el
                .pl(px(10.0))
                .pr(px(6.0))
                .child(text_el)
                .child(swatch_el),
        };
        box_el = box_el
            .when(!disabled, |d| {
                d.on_mouse_down(MouseButton::Left, move |_, window, _| {
                    window.focus(&focus_click);
                })
            })
            .child(focus::ring_element(
                input_focus,
                id_str.clone(),
                FIELD_RADIUS,
                ring,
            ));

        box_el = mark(box_el, BoxKind::Field, id_str, false);
        shake_with(
            box_el,
            shook_at,
            SHAKE_FIELD_AMPLITUDE,
            SHAKE_FIELD_DURATION,
        )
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

    type BuildHostFn = Box<dyn Fn(&mut Window, &mut Context<Host>) -> AnyElement>;

    struct Host {
        build: BuildHostFn,
    }

    impl Render for Host {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(420.0))
                .p(px(24.0))
                .child((self.build)(window, cx))
        }
    }

    #[gpui::test]
    fn color_field_parses_commits_and_reformats(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let color = Rc::new(Cell::new(rgb(0xFF8800)));
        let cc = color.clone();
        let (_h, vcx) = testing::open_window(cx, move |_, _| Host {
            build: Box::new(move |_, _| {
                let c2 = cc.clone();
                ColorField::new("cf-ok", &t)
                    .color(c2.get())
                    .format(ColorFormat::Hex)
                    .on_change(move |next, w, _| {
                        c2.set(next);
                        w.refresh();
                    })
                    .into_any_element()
            }),
        });
        mtest::assert_idle(vcx);

        testing::click_id(vcx, "cf-ok");
        testing::press(vcx, "ctrl-a");
        testing::type_text(vcx, "rgb(0, 170, 255)");
        testing::press(vcx, "enter");
        vcx.run_until_parked();

        assert!(same_color_8bit(color.get(), rgb(0x00AAFF)));
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn color_field_rejects_invalid_with_shake_and_escape_reverts(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let color = Rc::new(Cell::new(rgb(0xFF8800)));
        let hits = Rc::new(Cell::new(0usize));
        let cc = color.clone();
        let hh = hits.clone();
        let (_h, vcx) = testing::open_window(cx, move |_, _| Host {
            build: Box::new(move |_, _| {
                let c2 = cc.clone();
                let h2 = hh.clone();
                ColorField::new("cf-err", &t)
                    .color(c2.get())
                    .on_change(move |next, w, _| {
                        c2.set(next);
                        h2.set(h2.get() + 1);
                        w.refresh();
                    })
                    .into_any_element()
            }),
        });
        mtest::assert_idle(vcx);

        // Invalid text + Enter triggers shake (frames requested) and reverts without calling on_change.
        testing::click_id(vcx, "cf-err");
        testing::press(vcx, "ctrl-a");
        testing::type_text(vcx, "not-a-color");
        let probe = mtest::FrameProbe::start();
        testing::press(vcx, "enter");
        mtest::render_frame(vcx);
        assert!(probe.requested() > 0, "invalid submit must animate shake");
        assert_eq!(hits.get(), 0);
        assert!(same_color_8bit(color.get(), rgb(0xFF8800)));

        mtest::settle(vcx);
        mtest::assert_idle(vcx);

        // Escape reverts without shaking or changing value.
        testing::press(vcx, "ctrl-a");
        testing::type_text(vcx, "#12345");
        testing::press(vcx, "escape");
        vcx.run_until_parked();
        assert_eq!(hits.get(), 0);
        mtest::settle(vcx);
        mtest::assert_idle(vcx);

        // Reduced motion: invalid submit reverts with 0 frames.
        let _reduced = mtest::reduced_motion_override(true);
        testing::press(vcx, "ctrl-a");
        testing::type_text(vcx, "bad");
        testing::press(vcx, "enter");
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn color_field_layout_audit(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let (_h, vcx) = testing::open_window(cx, move |_, _| Host {
            build: Box::new(move |_, _| {
                let root = div()
                    .w(px(360.0))
                    .p(px(24.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(ColorField::new("cf-hex", &t).color(rgb(0xFF8800)))
                    .child(
                        ColorField::new("cf-rgb", &t)
                            .color(Rgba {
                                r: 0.0,
                                g: 0.67,
                                b: 1.0,
                                a: 0.5,
                            })
                            .format(ColorFormat::Rgb)
                            .alpha(true)
                            .swatch_side(SwatchSide::Right),
                    )
                    .child(
                        ColorField::new("cf-off", &t)
                            .color(rgb(0x7FCB8F))
                            .disabled(true),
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
    }
}
