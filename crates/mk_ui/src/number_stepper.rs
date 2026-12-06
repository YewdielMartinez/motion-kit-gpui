//! Bounded integer stepper (the web `quantity`, `components/quantity/quantity.css`): a capsule
//! with `−` (`secondary-soft`) and `+` (`accent-soft`) buttons that turn 15° with a "bite" out of
//! their corner on hover (0.4 s `cubic-bezier(.28,.71,0,.98)`), vertically rolling [`RollingText`]
//! digits, and self-contained keyboard navigation (`ArrowUp`/`ArrowRight`, `ArrowDown`/`ArrowLeft`,
//! `Home`, `End`). The web masks the bite out of the button; GPUI has no masks, so the bite is
//! painted in the stepper's surface colour.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Div, ElementId, FontWeight, IntoElement, KeyDownEvent, ParentElement,
    RenderOnce, Rgba, SharedString, Stateful, Styled, Transformation, Window, div, prelude::*, px,
    radians,
};
use mk_icons::{Icon, icon};
use mk_theme::motion::{CubicBezier, Ease};
use mk_theme::{Theme, rgb};

use crate::button::ButtonSize;
use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{self, RollingText, Tween};

type ChangeFn = Rc<dyn Fn(i64, &mut Window, &mut App) + 'static>;

/// Clamps `value` into the inclusive range `[min, max.max(min)]`.
///
/// ```
/// use mk_ui::number_stepper::clamp_step_value;
///
/// assert_eq!(clamp_step_value(5, 0, 10), 5);
/// assert_eq!(clamp_step_value(-3, 0, 10), 0);
/// assert_eq!(clamp_step_value(42, 0, 10), 10);
/// assert_eq!(clamp_step_value(7, 10, 5), 10);
/// ```
pub fn clamp_step_value(value: i64, min: i64, max: i64) -> i64 {
    let hi = max.max(min);
    value.clamp(min, hi)
}

struct StepperState {
    rolling: RollingText,
    text_size_bits: u32,
}

impl StepperState {
    fn new(initial: i64, family: &'static str, text_size: f32, line_height: f32) -> Self {
        let mut rolling = RollingText::new(initial.to_string())
            .font_family(family)
            .text_size(px(text_size))
            .line_height(px(line_height))
            .font_weight(FontWeight::MEDIUM);
        rolling.jump_to(initial.to_string());
        Self {
            rolling,
            text_size_bits: text_size.to_bits(),
        }
    }
}

/// Bounded numeric stepper with capsule container (`surface_2`, `1 px` `outline_soft` border),
/// circular `−` / `+` buttons that turn and bite on hover, [`RollingText`] digits, and keyboard controls.
///
/// ```ignore
/// let entity = cx.entity();
/// NumberStepper::new("qty", &theme, quantity)
///     .range(1, 99)
///     .step(1)
///     .on_change(move |next, _, cx| {
///         entity.update(cx, |this, cx| {
///             this.quantity = next;
///             cx.notify();
///         });
///     })
/// ```
#[derive(IntoElement)]
pub struct NumberStepper {
    id: ElementId,
    theme: Theme,
    value: i64,
    min: i64,
    max: i64,
    step: i64,
    size: ButtonSize,
    disabled: bool,
    focusable: bool,
    on_change: Option<ChangeFn>,
}

impl NumberStepper {
    /// Creates a [`NumberStepper`] with default range `0..=99`, step `1`, and [`ButtonSize::Md`].
    pub fn new(id: impl Into<ElementId>, theme: &Theme, value: i64) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            value,
            min: 0,
            max: 99,
            step: 1,
            size: ButtonSize::Md,
            disabled: false,
            focusable: true,
            on_change: None,
        }
    }

    /// Sets the inclusive `[min, max]` range (`max` is clamped to at least `min`).
    #[must_use]
    pub fn range(mut self, min: i64, max: i64) -> Self {
        self.min = min;
        self.max = max.max(min);
        self
    }

    /// Sets the minimum allowed value (default `0`).
    #[must_use]
    pub fn min(mut self, min: i64) -> Self {
        self.min = min;
        if self.max < min {
            self.max = min;
        }
        self
    }

    /// Sets the maximum allowed value (default `99`, clamped to at least `min`).
    #[must_use]
    pub fn max(mut self, max: i64) -> Self {
        self.max = max.max(self.min);
        self
    }

    /// Sets the increment/decrement step (clamped to at least `1`; default `1`).
    #[must_use]
    pub fn step(mut self, step: i64) -> Self {
        self.step = step.max(1);
        self
    }

    /// Sets the [`ButtonSize`] preset (`Sm` 28 px, `Md` 32 px default, `Lg` 40 px).
    #[must_use]
    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    /// Dimmed (`DISABLED_OPACITY`), inert, and not focusable.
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

    /// Callback invoked with the clamped next value when changed via buttons or keyboard.
    #[must_use]
    pub fn on_change(mut self, f: impl Fn(i64, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

fn max_digit_width(
    window: &Window,
    font_family: &'static str,
    text_size: f32,
    weight: FontWeight,
) -> f32 {
    let mut style = window.text_style();
    style.font_family = font_family.into();
    style.font_weight = weight;
    let font = style.font();
    let font_id = window.text_system().resolve_font(&font);
    let size = px(text_size);
    ('0'..='9')
        .map(|ch| {
            window
                .text_system()
                .advance(font_id, size, ch)
                .map_or(text_size * 0.55, |s| f32::from(s.width))
        })
        .fold(0.0_f32, f32::max)
}

/// The step buttons' hover turn (`transform: rotate(15deg)`, `quantity.css:8`).
const STEP_BUTTON_TILT_DEG: f32 = 15.0;
/// `transition: transform .4s cubic-bezier(.28,.71,0,.98)` (`quantity.css:5`).
pub(crate) const STEP_TILT_DURATION: Duration = Duration::from_millis(400);
const STEP_TILT_EASE: Ease = Ease::Cubic(CubicBezier::new(0.28, 0.71, 0.0, 0.98));
/// The "bite" (`mask-image: radial-gradient(circle at 100% 0, transparent 22%, ...)`): a circle on
/// the top-right corner whose radius is 22 % of the button's diagonal.
const BITE_RATIO: f32 = 0.22 * std::f32::consts::SQRT_2;

/// The centre of the bite relative to the button centre, for a button of `diameter` turned by
/// `angle` radians (the mask turns with the button).
pub(crate) fn bite_center(diameter: f32, angle: f32) -> (f32, f32) {
    let (x, y) = (diameter / 2.0, -diameter / 2.0);
    let (s, c) = angle.sin_cos();
    (x * c - y * s, x * s + y * c)
}

/// One `−` / `+` button of the stepper.
struct StepButton {
    id: ElementId,
    icon: Icon,
    icon_size: f32,
    diameter: f32,
    bg: Rgba,
    fg: Rgba,
    /// The surface behind the button (the bite shows it).
    surface: Rgba,
    parent_disabled: bool,
    enabled: bool,
    next_val: i64,
    on_change: Option<ChangeFn>,
}

impl StepButton {
    fn render(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let StepButton {
            id,
            icon: ic,
            icon_size,
            diameter,
            bg,
            fg,
            surface,
            parent_disabled,
            enabled,
            next_val,
            on_change,
        } = self;
        let tilt = window.use_keyed_state(
            ElementId::NamedChild(Box::new(id.clone()), "ns-tilt".into()),
            cx,
            |_, _| Tween::new(0.0_f32),
        );
        if !enabled {
            tilt.update(cx, |tw, _| tw.set(0.0));
        }
        let (turn, hovered) = {
            let tw = tilt.read(cx);
            (tw.tick(window), tw.target() > 0.0)
        };
        // Under reduced motion the bite still shows but the button does not turn (`quantity.css:14`).
        let angle = if motion::reduced_motion() {
            0.0
        } else {
            (STEP_BUTTON_TILT_DEG * turn).to_radians()
        };
        let mut glyph = icon(ic, icon_size, fg);
        if angle.abs() > 1e-5 {
            glyph = glyph.with_transformation(Transformation::rotate(radians(angle)));
        }
        let bite_r = diameter * BITE_RATIO;
        let (bx, by) = bite_center(diameter, angle);

        let mut el: Stateful<Div> = div()
            .id(id.clone())
            .relative()
            .block_mouse_except_scroll()
            .flex_none()
            .size(px(diameter))
            .rounded_full()
            .bg(bg)
            .flex()
            .items_center()
            .justify_center()
            .when(!parent_disabled && !enabled, |d| {
                d.opacity(crate::DISABLED_OPACITY)
            })
            .when(enabled, |d| d.cursor_pointer())
            .child(glyph)
            .when(hovered, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(diameter / 2.0 + bx - bite_r))
                        .top(px(diameter / 2.0 + by - bite_r))
                        .size(px(bite_r * 2.0))
                        .rounded_full()
                        .bg(surface),
                )
            });
        if enabled {
            let tw = tilt.clone();
            el = el.on_hover(move |hover, window, cx| {
                tw.update(cx, |t, _| {
                    let target = if *hover { 1.0 } else { 0.0 };
                    t.to(target, STEP_TILT_DURATION, STEP_TILT_EASE);
                });
                window.refresh();
            });
            if let Some(cb) = on_change {
                el = el.on_click(move |_, window, cx| cb(next_val, window, cx));
            }
        }
        // The buttons are pointer targets; the stepper itself is the keyboard stop.
        focus::wire(el, None, &id, diameter / 2.0, fg).into_any_element()
    }
}

impl RenderOnce for NumberStepper {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let id = self.id.clone();

        let min_val = self.min;
        let max_val = self.max.max(self.min);
        let step = self.step.max(1);
        let clamped = clamp_step_value(self.value, min_val, max_val);

        let enabled = !self.disabled;
        let can_dec = enabled && clamped > min_val;
        let can_inc = enabled && clamped < max_val;

        let height = self.size.height();
        let diameter = height - 6.0;
        let (text_size, line_h, icon_size) = match self.size {
            ButtonSize::Sm => (ty.ui_size_sm, 16.0, 12.0),
            ButtonSize::Md => (ty.ui_size_md, 18.0, 14.0),
            ButtonSize::Lg => (ty.ui_size_body, 20.0, 16.0),
        };

        let rolling_entity = window.use_keyed_state(
            ElementId::NamedChild(Box::new(id.clone()), "ns-rolling".into()),
            cx,
            |_, _| StepperState::new(clamped, ty.ui_family, text_size, line_h),
        );
        let target_text = clamped.to_string();
        let rolling_el = rolling_entity.update(cx, |st, _| {
            if st.text_size_bits != text_size.to_bits() {
                *st = StepperState::new(clamped, ty.ui_family, text_size, line_h);
            } else if st.rolling.text() != target_text {
                st.rolling.set(target_text);
            }
            st.rolling.element(window)
        });

        let digits = min_val
            .to_string()
            .len()
            .max(max_val.to_string().len())
            .max(2);
        let digit_w = max_digit_width(window, ty.ui_family, text_size, FontWeight::MEDIUM);
        let min_value_w = (digit_w * digits as f32 + 12.0).ceil();

        let value_box = div()
            .min_w(px(min_value_w))
            .px(px(6.0))
            .flex()
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .text_color(c.text)
            .child(rolling_el);

        let dec_id = ElementId::from(SharedString::from(format!("{id}-dec")));
        let inc_id = ElementId::from(SharedString::from(format!("{id}-inc")));
        let dec_val = clamp_step_value(clamped.saturating_sub(step), min_val, max_val);
        let inc_val = clamp_step_value(clamped.saturating_add(step), min_val, max_val);

        let roles = self.theme.mk_roles();
        // `quantity.css:4,6`: minus on `secondary-soft`, plus on `accent-soft`.
        let dec_btn = StepButton {
            id: dec_id,
            icon: Icon::Minimize,
            icon_size,
            diameter,
            bg: rgb(roles.secondary_soft),
            fg: rgb(roles.on_secondary_soft),
            surface: c.surface_2,
            parent_disabled: self.disabled,
            enabled: can_dec,
            next_val: dec_val,
            on_change: self.on_change.clone(),
        }
        .render(window, cx);
        let inc_btn = StepButton {
            id: inc_id,
            icon: Icon::Plus,
            icon_size,
            diameter,
            bg: self.theme.selected_fill(),
            fg: self.theme.on_selected(),
            surface: c.surface_2,
            parent_disabled: self.disabled,
            enabled: can_inc,
            next_val: inc_val,
            on_change: self.on_change.clone(),
        }
        .render(window, cx);

        let focus = (enabled && self.focusable).then(|| focus::handle(window, cx, &id));

        let mut root: Stateful<Div> = div()
            .id(id.clone())
            .relative()
            .block_mouse_except_scroll()
            .flex_none()
            .h(px(height))
            .p(px(2.0))
            .rounded_full()
            .bg(c.surface_2)
            .border_1()
            .border_color(c.outline_soft)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(2.0))
            .when(self.disabled, |d| d.opacity(crate::DISABLED_OPACITY))
            .child(dec_btn)
            .child(value_box)
            .child(inc_btn);

        if enabled {
            let on_change = self.on_change;
            root = root.on_key_down(move |ev: &KeyDownEvent, window, cx| {
                let m = ev.keystroke.modifiers;
                if m.control || m.alt || m.platform || m.function {
                    return;
                }
                let next = match ev.keystroke.key.as_str() {
                    "up" | "right" => Some(clamp_step_value(
                        clamped.saturating_add(step),
                        min_val,
                        max_val,
                    )),
                    "down" | "left" => Some(clamp_step_value(
                        clamped.saturating_sub(step),
                        min_val,
                        max_val,
                    )),
                    "home" => Some(min_val),
                    "end" => Some(max_val),
                    _ => None,
                };
                if let Some(next) = next {
                    cx.stop_propagation();
                    if next != clamped
                        && let Some(cb) = &on_change
                    {
                        cb(next, window, cx);
                    }
                }
            });
        }

        let root = mark(root, BoxKind::Widget, clamped.to_string(), false);
        focus::wire(root, focus, &id, height / 2.0, self.theme.focus_ring())
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{bounds_of, click_id, open_window, press};

    #[test]
    fn bite_sits_on_the_top_right_corner_and_turns_with_the_button() {
        let (x, y) = bite_center(40.0, 0.0);
        assert!((x - 20.0).abs() < 1e-4 && (y + 20.0).abs() < 1e-4);
        let (x, y) = bite_center(40.0, 15.0_f32.to_radians());
        assert!(x > 20.0 && y > -20.0, "turned clockwise: {x} {y}");
        assert_eq!(STEP_TILT_DURATION, std::time::Duration::from_millis(400));
    }

    #[test]
    fn clamp_step_value_bounds_and_inverted_range() {
        assert_eq!(clamp_step_value(5, 0, 10), 5);
        assert_eq!(clamp_step_value(-4, 0, 10), 0);
        assert_eq!(clamp_step_value(25, 0, 10), 10);
        assert_eq!(clamp_step_value(3, 8, 2), 8);
    }

    struct Host {
        theme: Theme,
        value: i64,
        min: i64,
        max: i64,
        step: i64,
        size: ButtonSize,
        disabled: bool,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let entity = cx.entity();
            let stepper = NumberStepper::new("ns-main", &self.theme, self.value)
                .range(self.min, self.max)
                .step(self.step)
                .size(self.size)
                .disabled(self.disabled)
                .on_change(move |next, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.value = next;
                        cx.notify();
                    });
                });

            mark(
                div()
                    .w(px(320.0))
                    .p(px(16.0))
                    .flex()
                    .flex_row()
                    .child(stepper),
                BoxKind::Region,
                "root",
                false,
            )
        }
    }

    #[gpui::test]
    fn buttons_increment_decrement_and_respect_bounds(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            value: 8,
            min: 0,
            max: 10,
            step: 2,
            size: ButtonSize::Md,
            disabled: false,
        });
        assert_idle(vcx);

        let initial_bounds = bounds_of(vcx, "ns-main").expect("stepper bounds");
        assert!((f32::from(initial_bounds.size.height) - 32.0).abs() < 0.5);

        // Increment: 8 -> 10 (crosses 1-digit to 2-digit threshold; tabular width stays stable).
        click_id(vcx, "ns-main-inc");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 10);
        let widened_bounds = bounds_of(vcx, "ns-main").expect("bounds after 8 -> 10");
        assert!(
            (f32::from(widened_bounds.size.width) - f32::from(initial_bounds.size.width)).abs()
                < 1.0,
            "tabular min_w should prevent horizontal jump: {initial_bounds:?} vs {widened_bounds:?}"
        );

        // At max: clicking + again is a no-op.
        click_id(vcx, "ns-main-inc");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 10);

        settle(vcx);
        assert_idle(vcx);

        // Decrement: 10 -> 8 -> ... -> 0, then stays clamped at 0.
        click_id(vcx, "ns-main-dec");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 8);
        for _ in 0..5 {
            click_id(vcx, "ns-main-dec");
        }
        assert_eq!(view.read_with(vcx, |h, _| h.value), 0);
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn keyboard_arrows_home_and_end_update_value(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            value: 10,
            min: 0,
            max: 50,
            step: 5,
            size: ButtonSize::Md,
            disabled: false,
        });

        press(vcx, "tab up");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 15);
        press(vcx, "right");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 20);
        press(vcx, "down");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 15);
        press(vcx, "left");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 10);
        press(vcx, "end");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 50);
        press(vcx, "home");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 0);

        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn disabled_ignores_clicks_and_keyboard_and_is_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::light(),
            value: 5,
            min: 0,
            max: 10,
            step: 1,
            size: ButtonSize::Md,
            disabled: true,
        });

        click_id(vcx, "ns-main-inc");
        click_id(vcx, "ns-main-dec");
        press(vcx, "tab up down home end");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 5);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_changes_value_with_zero_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            value: 5,
            min: 0,
            max: 20,
            step: 1,
            size: ButtonSize::Md,
            disabled: false,
        });
        assert_idle(vcx);

        let probe = FrameProbe::start();
        click_id(vcx, "ns-main-inc");
        render_frame(vcx);
        probe.assert_none("NumberStepper under reduced motion");
        assert_eq!(view.read_with(vcx, |h, _| h.value), 6);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn all_sizes_and_edge_values_pass_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();

        for (size, value) in [
            (ButtonSize::Sm, 0),
            (ButtonSize::Md, 42),
            (ButtonSize::Lg, 99),
        ] {
            let (_view, vcx) = open_window(cx, move |_, _| Host {
                theme: Theme::light(),
                value,
                min: 0,
                max: 99,
                step: 1,
                size,
                disabled: false,
            });
            let frame = measure(vcx, 320.0, 200.0);
            let mut bad = Vec::new();
            let at = |what: &str| what.to_string();
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "root", &["root"], &mut bad);
            assert!(
                bad.is_empty(),
                "layout_audit failed ({size:?}, value={value}): {bad:?}"
            );
        }
    }
}
