//! Async action button with [`LoadingState`] transitions (`Idle` -> `Loading` -> `Success` /
//! `Error`), smooth width easing, [`AnimatedCheck`] draw-in on success, and 300 ms
//! [`motion::shake_with`] + [`DrawPath`] cross on error.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, FontWeight, IntoElement, MouseButton,
    ParentElement, RenderOnce, Rgba, SharedString, Stateful, Styled, TextRun, Window, canvas, div,
    prelude::*, px,
};
use mk_icons::{Icon, icon};
use mk_theme::{Radius, Theme, motion::ease, rgb, tokens};

use crate::animated_check::AnimatedCheck;
use crate::button::{ButtonKind, ButtonSize, ButtonVariant, ClickFn, is_squashing, press_state};
use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::list::Spinner;
use crate::motion::{self, DrawPath, Interaction, Tween};

/// Duration of the smooth width transition between states (`250 ms`, `ease::SIGNATURE`).
pub const LOADING_WIDTH_DURATION: Duration = motion::duration::FAST;

/// Duration of the error shake (`300 ms`, matching form-field shake so rest settles in 300 ms).
pub const ERROR_SHAKE_DURATION: Duration = motion::SHAKE_FIELD_DURATION;

const ERROR_CROSS_L1: [[f32; 2]; 2] = [[7.5, 7.5], [16.5, 16.5]];
const ERROR_CROSS_L2: [[f32; 2]; 2] = [[16.5, 7.5], [7.5, 16.5]];

fn animated_error_cross(fg: Rgba, started: Option<Instant>, at: Instant) -> AnyElement {
    let drawing = !motion::reduced_motion()
        && started.is_some_and(|s| at.saturating_duration_since(s) < ERROR_SHAKE_DURATION);
    if drawing {
        return div()
            .relative()
            .flex_none()
            .size(px(16.0))
            .child(
                DrawPath::new(24.0, 24.0, fg)
                    .polyline(&ERROR_CROSS_L1[..])
                    .polyline(&ERROR_CROSS_L2[..])
                    .width(px(2.0))
                    .animate(started, ERROR_SHAKE_DURATION, ease::WIPE),
            )
            .into_any_element();
    }
    icon(Icon::Close, 16.0, fg).into_any_element()
}

/// Lifecycle state of a [`LoadingButton`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoadingState {
    #[default]
    Idle,
    Loading,
    Success,
    Error,
}

#[derive(Clone)]
struct WidthState {
    last_key: (LoadingState, SharedString),
    settled_width: Option<f32>,
    tween: Tween<f32>,
}

impl WidthState {
    fn new(state: LoadingState, label: SharedString, initial_width: f32) -> Self {
        Self {
            last_key: (state, label),
            settled_width: None,
            tween: Tween::new(initial_width),
        }
    }
}

/// Button that tracks an asynchronous operation across [`LoadingState::Idle`],
/// [`LoadingState::Loading`], [`LoadingState::Success`], and [`LoadingState::Error`].
///
/// ```ignore
/// LoadingButton::new("save-btn", &theme, "Guardar")
///     .state(state)
///     .state_changed_at(changed_at)
///     .loading_label("Guardando…")
///     .success_label("Listo")
///     .error_label("Error")
///     .on_click(|_, _, _| {})
/// ```
#[derive(IntoElement)]
pub struct LoadingButton {
    id: ElementId,
    theme: Theme,
    label: SharedString,
    loading_label: Option<SharedString>,
    success_label: Option<SharedString>,
    error_label: Option<SharedString>,
    state: LoadingState,
    state_changed_at: Option<Instant>,
    variant: ButtonVariant,
    size: ButtonSize,
    disabled: bool,
    focusable: bool,
    on_click: Option<ClickFn>,
}

impl LoadingButton {
    /// Creates a [`LoadingButton`] in [`LoadingState::Idle`] with `Primary` variant and `Md` size.
    pub fn new(id: impl Into<ElementId>, theme: &Theme, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            label: label.into(),
            loading_label: None,
            success_label: None,
            error_label: None,
            state: LoadingState::Idle,
            state_changed_at: None,
            variant: ButtonVariant::Primary,
            size: ButtonSize::Md,
            disabled: false,
            focusable: true,
            on_click: None,
        }
    }

    /// Sets the current [`LoadingState`] (default [`LoadingState::Idle`]).
    #[must_use]
    pub fn state(mut self, state: LoadingState) -> Self {
        self.state = state;
        self
    }

    /// Timestamp of the last state transition (drives [`AnimatedCheck`] on `Success`,
    /// [`motion::shake_with`] on `Error`, and width easing).
    #[must_use]
    pub fn state_changed_at(mut self, at: impl Into<Option<Instant>>) -> Self {
        self.state_changed_at = at.into();
        self
    }

    /// Sets the [`ButtonVariant`] used in `Idle` and `Loading` (default [`ButtonKind::Primary`]).
    #[must_use]
    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Sets the [`ButtonSize`] preset (default [`ButtonSize::Md`]).
    #[must_use]
    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    /// Label shown alongside the [`Spinner`] during [`LoadingState::Loading`] (falls back to the
    /// idle `label`).
    #[must_use]
    pub fn loading_label(mut self, label: impl Into<SharedString>) -> Self {
        self.loading_label = Some(label.into());
        self
    }

    /// Label shown alongside [`AnimatedCheck`] during [`LoadingState::Success`] (falls back to
    /// `"Listo"` when omitted).
    #[must_use]
    pub fn success_label(mut self, label: impl Into<SharedString>) -> Self {
        self.success_label = Some(label.into());
        self
    }

    /// Label shown alongside [`Icon::Close`] during [`LoadingState::Error`] (falls back to
    /// `"Error"` when omitted).
    #[must_use]
    pub fn error_label(mut self, label: impl Into<SharedString>) -> Self {
        self.error_label = Some(label.into());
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

    /// Click/Enter/Space handler; ignored while [`LoadingState::Loading`] or `disabled`.
    #[must_use]
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }

    fn active_label(&self) -> SharedString {
        match self.state {
            LoadingState::Idle => self.label.clone(),
            LoadingState::Loading => self
                .loading_label
                .clone()
                .unwrap_or_else(|| self.label.clone()),
            LoadingState::Success => self
                .success_label
                .clone()
                .unwrap_or_else(|| SharedString::new_static("Listo")),
            LoadingState::Error => self
                .error_label
                .clone()
                .unwrap_or_else(|| SharedString::new_static("Error")),
        }
    }
}

fn state_bg_pair(fg: Rgba, bg: Option<Rgba>) -> (Rgba, Rgba) {
    match bg {
        Some(bg) => (
            motion::state_layer(fg, bg, Interaction::Hover),
            motion::state_layer(fg, bg, Interaction::Press),
        ),
        None => (
            Rgba {
                a: motion::HOVER_LAYER,
                ..fg
            },
            Rgba {
                a: motion::PRESS_LAYER,
                ..fg
            },
        ),
    }
}

fn button_typography(theme: &Theme, size: ButtonSize) -> (f32, FontWeight) {
    let ty = theme.typography;
    match size {
        ButtonSize::Sm => (ty.ui_size_sm, FontWeight::MEDIUM),
        ButtonSize::Md => (ty.ui_size_md, FontWeight::MEDIUM),
        ButtonSize::Lg => (
            tokens::type_scale::LABEL_LARGE.size,
            tokens::type_scale::LABEL_LARGE.font_weight(),
        ),
    }
}

fn measure_button_width(
    window: &Window,
    theme: &Theme,
    size: ButtonSize,
    pad_x: f32,
    has_border: bool,
    has_icon: bool,
    label: &SharedString,
) -> f32 {
    let (text_size, weight) = button_typography(theme, size);
    let mut style = window.text_style();
    style.font_family = theme.typography.ui_family.into();
    style.font_weight = weight;
    let text_w = if label.is_empty() {
        0.0
    } else {
        let run = [TextRun {
            len: label.len(),
            font: style.font(),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        }];
        f32::from(
            window
                .text_system()
                .shape_line(label.clone(), px(text_size), &run, None)
                .width,
        )
    };
    let icon_w = if has_icon { 16.0 } else { 0.0 };
    let gap_w = if has_icon && !label.is_empty() {
        6.0
    } else {
        0.0
    };
    let border_w = if has_border { 2.0 } else { 0.0 };
    (pad_x * 2.0 + icon_w + gap_w + text_w + border_w).ceil()
}

impl RenderOnce for LoadingButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let roles = self.theme.mk_roles();
        let enabled = !self.disabled;
        let busy = self.state == LoadingState::Loading;
        let interactive = enabled && !busy;
        let id = self.id.clone();

        let (text_size, weight) = button_typography(&self.theme, self.size);
        let pad_x = if self.variant == ButtonKind::Text
            && matches!(self.state, LoadingState::Idle | LoadingState::Loading)
        {
            12.0
        } else {
            self.size.padding_x()
        };
        let radius = self.size.radius();
        let ring_radius = match self.size {
            ButtonSize::Sm => Radius::SM,
            ButtonSize::Md | ButtonSize::Lg => self.size.height() / 2.0,
        };

        let (bg, fg, border): (Option<Rgba>, Rgba, Option<Rgba>) = match self.state {
            LoadingState::Success => (Some(c.success), c.on_success, None),
            LoadingState::Error => (Some(c.error), rgb(roles.on_error), None),
            LoadingState::Idle | LoadingState::Loading => match self.variant {
                ButtonKind::Primary => (Some(c.text), c.bg, None),
                ButtonKind::Tonal => (
                    Some(rgb(roles.secondary_soft)),
                    rgb(roles.on_secondary_soft),
                    None,
                ),
                ButtonKind::Secondary => (
                    Some(self.theme.selected_fill()),
                    self.theme.on_selected(),
                    None,
                ),
                ButtonKind::Outlined => (None, self.theme.focus_ring(), Some(c.outline_soft)),
                ButtonKind::Text => (None, self.theme.focus_ring(), None),
                ButtonKind::Ghost => (None, c.muted, None),
            },
        };

        let is_ghost = self.variant == ButtonKind::Ghost
            && matches!(self.state, LoadingState::Idle | LoadingState::Loading);
        let state_fg = if is_ghost { c.text } else { fg };
        let (hover_bg, press_bg) = state_bg_pair(state_fg, bg);

        let active_label = self.active_label();
        let has_icon = self.state != LoadingState::Idle;
        let natural_width = measure_button_width(
            window,
            &self.theme,
            self.size,
            pad_x,
            border.is_some(),
            has_icon,
            &active_label,
        );

        let width_entity = window.use_keyed_state(
            ElementId::NamedChild(Box::new(id.clone()), "lb-width".into()),
            cx,
            |_, _| WidthState::new(self.state, active_label.clone(), natural_width),
        );
        let state_changed_at = self.state_changed_at;
        let cur_state = self.state;
        let cur_key = (cur_state, active_label.clone());
        let animated_width: Option<f32> = width_entity.update(cx, |ws, _| {
            let at = motion::now();
            if ws.last_key != cur_key {
                let from = if ws.tween.is_running_at(at) {
                    ws.tween.value_at(at)
                } else {
                    ws.settled_width.unwrap_or(natural_width)
                };
                ws.last_key = cur_key;
                let start_at = state_changed_at.unwrap_or(at);
                if !motion::reduced_motion() && (natural_width - from).abs() > 0.5 {
                    ws.tween.set(from);
                    ws.tween.to_at(
                        natural_width,
                        LOADING_WIDTH_DURATION,
                        ease::SIGNATURE,
                        start_at,
                    );
                } else {
                    ws.tween.set(natural_width);
                }
            } else if motion::reduced_motion() && ws.tween.is_running_at(at) {
                ws.tween.set(natural_width);
            }

            if ws.tween.is_running_at(at) {
                Some(ws.tween.tick(window).max(0.0))
            } else {
                None
            }
        });

        let focus = (enabled && self.focusable).then(|| focus::handle(window, cx, &id));
        let ps_entity = press_state(window, cx, &id);
        let ps_val = *ps_entity.read(cx);
        let squashing = if animated_width.is_some() {
            None
        } else {
            is_squashing(ps_val, interactive)
        };

        let glyph: Option<AnyElement> = match self.state {
            LoadingState::Idle => None,
            LoadingState::Loading => Some(Spinner::new(fg).into_any_element()),
            LoadingState::Success => Some(
                AnimatedCheck::new(fg.into())
                    .size(px(16.0))
                    .animate_from(self.state_changed_at)
                    .into_any_element(),
            ),
            LoadingState::Error => Some(animated_error_cross(
                fg,
                self.state_changed_at,
                motion::now(),
            )),
        };

        let probe_label = if active_label.is_empty() {
            SharedString::from(id.to_string())
        } else {
            active_label.clone()
        };

        let base: Stateful<Div> = div().id(id.clone());
        let mut el = base
            .relative()
            .occlude()
            .flex_none()
            .whitespace_nowrap()
            .when(squashing.is_some(), |d| d.size_full())
            .when(squashing.is_none(), |d| d.h(px(self.size.height())))
            .when_some(animated_width.filter(|_| squashing.is_none()), |d, w| {
                d.w(px(w)).overflow_hidden()
            })
            .px(px(pad_x))
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .when(radius >= Radius::FULL, |d| d.rounded_full())
            .when(radius < Radius::FULL, |d| d.rounded(px(radius)))
            .font_family(ty.ui_family)
            .text_size(px(text_size))
            .font_weight(weight)
            .text_color(fg)
            .when_some(bg, |d, bg| d.bg(bg))
            .when_some(border, |d, b| d.border_1().border_color(b))
            .when(self.disabled, |d| d.opacity(crate::DISABLED_OPACITY))
            .when(interactive, |d| {
                d.cursor_pointer()
                    .hover(move |s| {
                        let s = s.bg(hover_bg);
                        if is_ghost { s.text_color(c.text) } else { s }
                    })
                    .active(move |s| {
                        let s = s.bg(press_bg);
                        if is_ghost { s.text_color(c.text) } else { s }
                    })
            })
            .children(glyph)
            .when(!active_label.is_empty(), |d| {
                d.child(div().whitespace_nowrap().child(active_label))
            });

        el = mark(el, BoxKind::Widget, probe_label, false);

        if interactive && let Some(f) = self.on_click {
            el = el.on_click(move |e, w, cx| f(e, w, cx));
        }

        if interactive {
            let ps = ps_entity.clone();
            el = el.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                ps.update(cx, |s, _| s.pressed_at = Some(motion::now()));
                window.refresh();
            });
        }

        if squashing.is_none() {
            let ps = ps_entity;
            let we = width_entity;
            let record_settled = animated_width.is_none();
            let measure = canvas(
                move |bounds, _, cx| {
                    if record_settled {
                        we.update(cx, |ws, _| {
                            ws.settled_width = Some(f32::from(bounds.size.width));
                        });
                        ps.update(cx, |s, _| s.last_size = Some(bounds.size));
                    }
                },
                |_, (), _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full();
            el = el.child(measure);
            if interactive
                && animated_width.is_none()
                && !motion::reduced_motion()
                && motion::squash_running(ps_val.pressed_at, motion::now())
            {
                motion::request_frame(window);
            }
        }

        let wired = focus::wire(el, focus, &id, ring_radius, self.theme.focus_ring());
        let finalized = if let Some(sz) = squashing {
            motion::press_squash(wired, sz, ps_val.pressed_at).into_any_element()
        } else {
            wired.into_any_element()
        };

        if self.state == LoadingState::Error {
            motion::shake_with(
                finalized,
                self.state_changed_at,
                motion::SHAKE_AMPLITUDE,
                ERROR_SHAKE_DURATION,
            )
            .into_any_element()
        } else {
            finalized
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::animated_check::ANIMATED_CHECK_DURATION;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{bounds_of, click_id, open_window, press};

    struct Host {
        theme: Theme,
        state: LoadingState,
        changed_at: Option<Instant>,
        variant: ButtonVariant,
        size: ButtonSize,
        disabled: bool,
        hits: Rc<Cell<u32>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let hits = self.hits.clone();
            let btn = LoadingButton::new("lb-main", &self.theme, "Guardar")
                .state(self.state)
                .state_changed_at(self.changed_at)
                .variant(self.variant)
                .size(self.size)
                .loading_label("Guardando…")
                .success_label("Guardado")
                .error_label("Reintentar")
                .disabled(self.disabled)
                .on_click(move |_, window, _| {
                    hits.set(hits.get() + 1);
                    window.refresh();
                });

            mark(
                div()
                    .w(px(400.0))
                    .p(px(16.0))
                    .flex()
                    .flex_row()
                    .gap(px(8.0))
                    .child(btn),
                BoxKind::Region,
                "root",
                false,
            )
        }
    }

    #[gpui::test]
    fn all_four_states_render_and_settle_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let hits = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            state: LoadingState::Idle,
            changed_at: None,
            variant: ButtonVariant::Primary,
            size: ButtonSize::Md,
            disabled: false,
            hits,
        });
        assert_idle(vcx);

        let idle_bounds = bounds_of(vcx, "lb-main").expect("idle bounds");
        assert!((f32::from(idle_bounds.size.height) - 32.0).abs() < 0.5);

        // Transition to Loading: width eases smoothly over 250 ms and settles.
        let t0 = motion::now();
        view.update(vcx, |h, cx| {
            h.state = LoadingState::Loading;
            h.changed_at = Some(t0);
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "width transition should request frames"
        );
        advance(LOADING_WIDTH_DURATION);
        render_frame(vcx);
        assert_idle(vcx);

        // Transition to Success: AnimatedCheck (300 ms) + width (250 ms), idle at 300 ms.
        let t1 = motion::now();
        view.update(vcx, |h, cx| {
            h.state = LoadingState::Success;
            h.changed_at = Some(t1);
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);
        advance(ANIMATED_CHECK_DURATION);
        render_frame(vcx);
        assert_idle(vcx);

        // Transition to Error: shake (300 ms) + width (250 ms), idle at 300 ms.
        let t2 = motion::now();
        view.update(vcx, |h, cx| {
            h.state = LoadingState::Error;
            h.changed_at = Some(t2);
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);
        advance(ERROR_SHAKE_DURATION);
        render_frame(vcx);
        assert_idle(vcx);

        // Return to Idle and settle with zero idle frames.
        let t3 = motion::now();
        view.update(vcx, |h, cx| {
            h.state = LoadingState::Idle;
            h.changed_at = Some(t3);
            cx.notify();
        });
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn loading_blocks_click_and_keyboard_while_idle_success_error_allow_them(
        cx: &mut TestAppContext,
    ) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let hits = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            state: LoadingState::Idle,
            changed_at: None,
            variant: ButtonVariant::Primary,
            size: ButtonSize::Md,
            disabled: false,
            hits: hits.clone(),
        });

        click_id(vcx, "lb-main");
        assert_eq!(hits.get(), 1);
        settle(vcx);

        press(vcx, "tab enter");
        assert_eq!(hits.get(), 2);
        press(vcx, "space");
        assert_eq!(hits.get(), 3);
        settle(vcx);

        // Switch to Loading: clicks, Enter, and Space must be ignored.
        view.update(vcx, |h, cx| {
            h.state = LoadingState::Loading;
            h.changed_at = Some(motion::now());
            cx.notify();
        });
        settle(vcx);

        click_id(vcx, "lb-main");
        press(vcx, "enter space");
        assert_eq!(hits.get(), 3);

        // Error and Success allow activation (e.g. retry).
        view.update(vcx, |h, cx| {
            h.state = LoadingState::Error;
            h.changed_at = Some(motion::now());
            cx.notify();
        });
        settle(vcx);
        click_id(vcx, "lb-main");
        assert_eq!(hits.get(), 4);
    }

    #[gpui::test]
    fn disabled_ignores_click_and_keyboard_and_is_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let hits = Rc::new(Cell::new(0));
        let (_view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::light(),
            state: LoadingState::Idle,
            changed_at: None,
            variant: ButtonVariant::Tonal,
            size: ButtonSize::Md,
            disabled: true,
            hits: hits.clone(),
        });

        click_id(vcx, "lb-main");
        press(vcx, "tab enter space");
        assert_eq!(hits.get(), 0);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_requests_zero_frames_across_all_states(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let hits = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            state: LoadingState::Idle,
            changed_at: None,
            variant: ButtonVariant::Primary,
            size: ButtonSize::Md,
            disabled: false,
            hits,
        });
        assert_idle(vcx);

        for state in [
            LoadingState::Loading,
            LoadingState::Success,
            LoadingState::Error,
            LoadingState::Idle,
        ] {
            let probe = FrameProbe::start();
            view.update(vcx, |h, cx| {
                h.state = state;
                h.changed_at = Some(motion::now());
                cx.notify();
            });
            render_frame(vcx);
            probe.assert_none("LoadingButton under reduced motion");
            assert_idle(vcx);
        }
    }

    #[gpui::test]
    fn all_states_and_sizes_pass_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();

        for (state, variant, size) in [
            (LoadingState::Idle, ButtonVariant::Primary, ButtonSize::Sm),
            (LoadingState::Loading, ButtonVariant::Tonal, ButtonSize::Md),
            (
                LoadingState::Success,
                ButtonVariant::Secondary,
                ButtonSize::Md,
            ),
            (LoadingState::Error, ButtonVariant::Outlined, ButtonSize::Lg),
        ] {
            let hits = Rc::new(Cell::new(0));
            let (_view, vcx) = open_window(cx, move |_, _| Host {
                theme: Theme::light(),
                state,
                changed_at: None,
                variant,
                size,
                disabled: false,
                hits,
            });
            let frame = measure(vcx, 400.0, 200.0);
            let mut bad = Vec::new();
            let at = |what: &str| what.to_string();
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "root", &["root"], &mut bad);
            assert!(
                bad.is_empty(),
                "layout_audit failed ({state:?}, {variant:?}, {size:?}): {bad:?}"
            );
        }
    }
}
