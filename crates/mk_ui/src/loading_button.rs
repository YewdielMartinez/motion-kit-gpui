//! Async action button with [`LoadingState`] transitions (`Idle` -> `Loading` -> `Success` /
//! `Error`), the web `loading-button` (`components/loading-button/engine.ts`): the width glides
//! between contents (400 ms `SWATCH`), the state icon pops in (scale .6 -> 1, 300 ms `POP`), the
//! check / cross draw themselves (350 ms `WIPE` after 50 ms), an error shakes the button (±4 px,
//! 500 ms), the entering text rises 4 px (250 ms `power2.out`), the colours fade in 250 ms and,
//! with [`LoadingButton::on_reset`], it goes back to `Idle` after [`LOADING_RESET_AFTER`].
//!
//! # Differences from the web
//!
//! The icon's `blur(4px)` / text's `blur(6px)` entrance has no GPUI equivalent; only the scale,
//! opacity and offset run.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, IntoElement, ParentElement, RenderOnce, Rgba,
    SharedString, Stateful, Styled, Window, canvas, div, prelude::*, px,
};
use mk_theme::{Radius, Theme, rgb};

use crate::animated_check::AnimatedCheck;
use crate::button::{
    ButtonKind, ButtonSize, ButtonVariant, ClickFn, button_typography, kind_colors, label_width,
    state_bg_pair,
};
use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{self, DrawPath, PathPoint, Tween, ease, gsap};
use crate::press_wiring::{BUTTON_HOLD_SCALE, Press};

/// The width glide between contents (`duration: 0.4, ease: EASE.swatch`, `engine.ts:155`).
pub const LOADING_WIDTH_DURATION: Duration = Duration::from_millis(400);

/// The error shake: the web `shake()` (±4 px, 500 ms, `motion/micro.ts`).
pub const ERROR_SHAKE_DURATION: Duration = motion::SHAKE_DURATION;

/// The state icon's pop (`scale .6 -> 1`, `duration: 0.3, ease: EASE.pop`, `engine.ts:120`).
pub const LOADING_ICON_POP: Duration = Duration::from_millis(300);

/// The entering text's rise (`y: 4 -> 0`, `duration: 0.25, ease: 'power2.out'`, `engine.ts:157`).
pub const LOADING_CONTENT_IN: Duration = Duration::from_millis(250);

/// Time in `Success` / `Error` before [`LoadingButton::on_reset`] fires (`resetAfter`, 1800 ms).
pub const LOADING_RESET_AFTER: Duration = Duration::from_millis(1800);

/// The cross draws like the check: 350 ms `WIPE` after 50 ms (`engine.ts:124`).
const DRAW_DURATION: Duration = crate::animated_check::ANIMATED_CHECK_DURATION;
const DRAW_DELAY: Duration = crate::animated_check::ANIMATED_CHECK_DELAY;
/// Colour transition (`background-color 0.25s ease, color 0.25s ease`, `loading-button.css:19`).
const COLOR_DURATION: Duration = motion::duration::FAST;
/// One turn of the spinner (`mk-loading-spin 0.8s linear infinite`, `loading-button.css:72`).
const SPIN_PERIOD: Duration = Duration::from_millis(800);
/// The state icon's box (`width: 20px; height: 20px`, `loading-button.css:56-57`).
const ICON_BOX: f32 = 20.0;
/// Gap between the icon and the state's text (`gap: 0.5rem`, `loading-button.css:16`).
const GAP: f32 = 8.0;
/// `--mk-loading-success` (`loading-button.css:6`), with a white label.
const SUCCESS_BG: u32 = 0x1F9D5B;
/// `stroke-width: 2.5` in the 24 px view box, drawn in the 20 px box.
const ICON_STROKE: f32 = 2.0;

const ERROR_CROSS_L1: [PathPoint; 2] = [[7.5, 7.5], [16.5, 16.5]];
const ERROR_CROSS_L2: [PathPoint; 2] = [[16.5, 7.5], [7.5, 16.5]];

type ResetFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// The icon's pop at `at`: `(scale, opacity)` (`scale .6 -> 1`, `opacity 0 -> 1`, `POP`).
pub(crate) fn icon_pop_at(started: Option<Instant>, at: Instant) -> (f32, f32) {
    let Some(start) = started else {
        return (1.0, 1.0);
    };
    let t = motion::progress(start, LOADING_ICON_POP, at);
    let e = ease::POP.solve(t);
    (0.6 + 0.4 * e, e.clamp(0.0, 1.0))
}

/// The entering text at `at`: `(y offset px, opacity)` (`y 4 -> 0`, `power2.out`).
pub(crate) fn content_in_at(started: Option<Instant>, at: Instant) -> (f32, f32) {
    let Some(start) = started else {
        return (0.0, 1.0);
    };
    let t = motion::progress(start, LOADING_CONTENT_IN, at);
    let e = gsap::POWER2_OUT.solve(t);
    (4.0 * (1.0 - e), e)
}

/// The spinner's arc (`r = 8.5`, `stroke-dasharray: 40 14`) turned by `angle` radians.
fn spinner_arc(angle: f32) -> Vec<PathPoint> {
    const R: f32 = 8.5;
    const STEPS: usize = 28;
    let circumference = std::f32::consts::TAU * R;
    let sweep = std::f32::consts::TAU * (40.0 / circumference).min(1.0);
    (0..=STEPS)
        .map(|i| {
            let a = angle + sweep * i as f32 / STEPS as f32;
            [12.0 + R * a.cos(), 12.0 + R * a.sin()]
        })
        .collect()
}

/// A fixed origin for the spinner's phase, so every spinner turns together.
fn spin_epoch() -> Instant {
    thread_local! {
        static EPOCH: Instant = motion::now();
    }
    EPOCH.with(|e| *e)
}

fn spinner(fg: Rgba, window: &Window) -> AnyElement {
    let angle = if motion::reduced_motion() {
        // Without motion the ring stands still (`loading-button.css:84`).
        -std::f32::consts::FRAC_PI_2
    } else {
        // An endless spin while loading (`animation: ... infinite`): frames only in this state.
        motion::request_frame(window);
        let period = SPIN_PERIOD.as_millis();
        let ms = motion::now()
            .saturating_duration_since(spin_epoch())
            .as_millis();
        std::f32::consts::TAU * (ms % period) as f32 / period as f32
    };
    div()
        .relative()
        .size_full()
        .child(
            DrawPath::new(24.0, 24.0, fg)
                .polyline(spinner_arc(angle))
                .width(px(ICON_STROKE))
                .progress(1.0),
        )
        .into_any_element()
}

fn error_cross(fg: Rgba, started: Option<Instant>, at: Instant) -> AnyElement {
    let path = DrawPath::new(24.0, 24.0, fg)
        .polyline(&ERROR_CROSS_L1[..])
        .polyline(&ERROR_CROSS_L2[..])
        .width(px(ICON_STROKE));
    let drawing = started.is_some_and(|s| {
        !motion::reduced_motion() && at.saturating_duration_since(s) < DRAW_DELAY + DRAW_DURATION
    });
    let path = match started {
        Some(s) if drawing => path.animate(Some(s + DRAW_DELAY), DRAW_DURATION, ease::WIPE),
        _ => path.progress(1.0),
    };
    div().relative().size_full().child(path).into_any_element()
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

impl LoadingState {
    fn working(self) -> bool {
        self != LoadingState::Idle
    }
}

/// What the button keeps across frames: the width glide, the colour fades and the pending reset.
struct LbState {
    last_key: (LoadingState, SharedString),
    settled_width: Option<f32>,
    width: Tween<f32>,
    bg: Tween<Rgba>,
    fg: Tween<Rgba>,
    /// The `Success` / `Error` entry whose reset timer is armed.
    reset_for: Option<Instant>,
    /// The state entry painted last (the timer only resets if it is still current).
    changed_at: Option<Instant>,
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
///     .on_reset(|window, cx| { /* state = Idle */ })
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
    compact: bool,
    disabled: bool,
    focusable: bool,
    on_click: Option<ClickFn>,
    on_reset: Option<ResetFn>,
}

impl LoadingButton {
    /// Creates a [`LoadingButton`] in [`LoadingState::Idle`] with `Primary` variant, `Md` size and
    /// the web's `compact` look (icon only while working).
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
            compact: true,
            disabled: false,
            focusable: true,
            on_click: None,
            on_reset: None,
        }
    }

    /// Sets the current [`LoadingState`] (default [`LoadingState::Idle`]).
    #[must_use]
    pub fn state(mut self, state: LoadingState) -> Self {
        self.state = state;
        self
    }

    /// Timestamp of the last state transition (drives the icon pop, the check / cross draw, the
    /// error shake, the text rise, the width glide and the reset timer).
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

    /// Icon only while working (default `true`, the web `compact`); `false` also shows the
    /// state's text beside the icon.
    #[must_use]
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    /// Text of [`LoadingState::Loading`] (shown when not [`compact`](Self::compact); falls back
    /// to `"Cargando…"`).
    #[must_use]
    pub fn loading_label(mut self, label: impl Into<SharedString>) -> Self {
        self.loading_label = Some(label.into());
        self
    }

    /// Text of [`LoadingState::Success`] (shown when not compact; falls back to `"Listo"`).
    #[must_use]
    pub fn success_label(mut self, label: impl Into<SharedString>) -> Self {
        self.success_label = Some(label.into());
        self
    }

    /// Text of [`LoadingState::Error`] (shown when not compact; falls back to `"Error"`).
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

    /// Called [`LOADING_RESET_AFTER`] after entering `Success` or `Error` (the web `resetAfter`):
    /// set the state back to [`LoadingState::Idle`] there. Not called if the state changed since.
    #[must_use]
    pub fn on_reset(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_reset = Some(Rc::new(f));
        self
    }

    /// The text shown next to the icon (or the label when idle); empty when compact and working.
    fn active_label(&self) -> SharedString {
        let text = |custom: &Option<SharedString>, fallback: &'static str| {
            custom
                .clone()
                .unwrap_or_else(|| SharedString::new_static(fallback))
        };
        match self.state {
            LoadingState::Idle => self.label.clone(),
            _ if self.compact => SharedString::default(),
            LoadingState::Loading => text(&self.loading_label, "Cargando…"),
            LoadingState::Success => text(&self.success_label, "Listo"),
            LoadingState::Error => text(&self.error_label, "Error"),
        }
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
    let text_w = label_width(window, theme, size, label);
    let icon_w = if has_icon { ICON_BOX } else { 0.0 };
    let gap_w = if has_icon && !label.is_empty() {
        GAP
    } else {
        0.0
    };
    let border_w = if has_border { 2.0 } else { 0.0 };
    (pad_x * 2.0 + icon_w + gap_w + text_w + border_w).ceil()
}

/// Arms the one-shot reset timer for the `Success` / `Error` entry at `entered`.
fn arm_reset(
    window: &Window,
    cx: &App,
    state: gpui::Entity<LbState>,
    entered: Instant,
    on_reset: ResetFn,
) {
    let wait = (entered + LOADING_RESET_AFTER).saturating_duration_since(motion::now());
    window
        .spawn(cx, async move |cx| {
            cx.background_executor().timer(wait).await;
            let _ = cx.update(|window, cx| {
                if state.read(cx).changed_at == Some(entered) {
                    on_reset(window, cx);
                }
            });
        })
        .detach();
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
        let at = motion::now();

        let (text_size, weight) = button_typography(&self.theme, self.size);
        let idle_look = matches!(self.state, LoadingState::Idle | LoadingState::Loading);
        let pad_x = if self.variant == ButtonKind::Text && idle_look {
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
            LoadingState::Success => (Some(rgb(SUCCESS_BG)), rgb(0xFFFFFF), None),
            LoadingState::Error => (Some(rgb(roles.error)), rgb(roles.on_error), None),
            LoadingState::Idle | LoadingState::Loading => kind_colors(&self.theme, self.variant),
        };
        let is_ghost = self.variant == ButtonKind::Ghost && idle_look;
        let state_fg = if is_ghost { c.text } else { fg };
        let (hover_bg, press_bg) = state_bg_pair(state_fg, bg);
        let bg_target = bg.unwrap_or(Rgba { a: 0.0, ..fg });

        let active_label = self.active_label();
        let has_icon = self.state.working();
        let natural_width = measure_button_width(
            window,
            &self.theme,
            self.size,
            pad_x,
            border.is_some(),
            has_icon,
            &active_label,
        );

        let state_entity = window.use_keyed_state(
            ElementId::NamedChild(Box::new(id.clone()), "lb-state".into()),
            cx,
            |_, _| LbState {
                last_key: (self.state, active_label.clone()),
                settled_width: None,
                width: Tween::new(natural_width),
                bg: Tween::new(bg_target),
                fg: Tween::new(fg),
                reset_for: None,
                changed_at: self.state_changed_at,
            },
        );
        let state_changed_at = self.state_changed_at;
        let finished = matches!(self.state, LoadingState::Success | LoadingState::Error);
        let wants_reset = self.on_reset.is_some();
        let cur_key = (self.state, active_label.clone());
        let (animated_width, bg_now, fg_now, arm) = state_entity.update(cx, |ws, _| {
            if ws.last_key != cur_key {
                let from = if ws.width.is_running_at(at) {
                    ws.width.value_at(at)
                } else {
                    ws.settled_width.unwrap_or(natural_width)
                };
                ws.last_key = cur_key;
                let start_at = state_changed_at.unwrap_or(at);
                if !motion::reduced_motion() && (natural_width - from).abs() > 1.0 {
                    ws.width.set(from);
                    ws.width.to_at(
                        natural_width,
                        LOADING_WIDTH_DURATION,
                        ease::SWATCH,
                        start_at,
                    );
                } else {
                    ws.width.set(natural_width);
                }
            } else if motion::reduced_motion() && ws.width.is_running_at(at) {
                ws.width.set(natural_width);
            }
            ws.bg.to(bg_target, COLOR_DURATION, ease::FLOW);
            ws.fg.to(fg, COLOR_DURATION, ease::FLOW);
            ws.changed_at = state_changed_at;
            let arm = match state_changed_at {
                Some(t) if finished && wants_reset && ws.reset_for != Some(t) => {
                    ws.reset_for = Some(t);
                    Some(t)
                }
                _ => None,
            };
            let width = ws
                .width
                .is_running_at(at)
                .then(|| ws.width.tick(window).max(0.0));
            (width, ws.bg.tick(window), ws.fg.tick(window), arm)
        });
        if let (Some(entered), Some(on_reset)) = (arm, self.on_reset.clone()) {
            arm_reset(window, cx, state_entity.clone(), entered, on_reset);
        }

        let focus = (enabled && self.focusable).then(|| focus::handle(window, cx, &id));
        // The press squash sizes the root too: it waits while the width glides.
        let press = Press::new(window, cx, &id, interactive && animated_width.is_none())
            .hold(BUTTON_HOLD_SCALE);
        let squashing = press.squashing();

        // The state icon (popping in) and the entering text (rising in).
        let (icon_scale, icon_alpha) = icon_pop_at(state_changed_at, at);
        let (text_dy, text_alpha) = content_in_at(state_changed_at, at);
        let entering = state_changed_at.is_some_and(|s| {
            !motion::reduced_motion()
                && at.saturating_duration_since(s) < LOADING_ICON_POP.max(LOADING_CONTENT_IN)
        });
        if entering {
            motion::request_frame(window);
        }
        let glyph: Option<AnyElement> = has_icon.then(|| {
            let edge = ICON_BOX * icon_scale;
            let inner = match self.state {
                LoadingState::Loading => spinner(fg_now, window),
                LoadingState::Success => AnimatedCheck::new(fg_now.into())
                    .size(px(edge))
                    .stroke_width(px(ICON_STROKE))
                    .animate_from(state_changed_at)
                    .into_any_element(),
                _ => error_cross(fg_now, state_changed_at, at),
            };
            div()
                .size(px(ICON_BOX))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .flex_none()
                        .size(px(edge))
                        .opacity(icon_alpha)
                        .child(inner),
                )
                .into_any_element()
        });

        let probe_label = if active_label.is_empty() {
            SharedString::from(id.to_string())
        } else {
            active_label.clone()
        };

        let base: Stateful<Div> = div().id(id.clone());
        let mut el = base
            .relative()
            .block_mouse_except_scroll()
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
            .gap(px(GAP))
            .when(radius >= Radius::FULL, |d| d.rounded_full())
            .when(radius < Radius::FULL, |d| d.rounded(px(radius)))
            .font_family(ty.ui_family)
            .text_size(px(text_size))
            .font_weight(weight)
            .text_color(fg_now)
            .when(bg_now.a > 0.0, |d| d.bg(bg_now))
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
                d.child(
                    div()
                        .relative()
                        .top(px(text_dy))
                        .opacity(text_alpha)
                        .whitespace_nowrap()
                        .child(active_label),
                )
            });

        el = mark(el, BoxKind::Widget, probe_label, false);

        if interactive && let Some(f) = self.on_click {
            el = el.on_click(move |e, w, cx| f(e, w, cx));
        }

        // The settled width (the glide's start point for the next change).
        if animated_width.is_none() && squashing.is_none() {
            let st = state_entity;
            el = el.child(
                canvas(
                    move |bounds, _, cx| {
                        st.update(cx, |ws, _| {
                            ws.settled_width = Some(f32::from(bounds.size.width));
                        });
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );
        }

        let el = press.attach(el, window);
        let wired = focus::wire(el, focus, &id, ring_radius, self.theme.focus_ring());
        let finalized = press.wrap(wired, window);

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
    use crate::animated_check::{ANIMATED_CHECK_DELAY, ANIMATED_CHECK_DURATION};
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

        // Transition to Loading: the width glides over 400 ms; the spinner keeps turning.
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
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "the spinner turns while loading");

        // Transition to Success: check (50 + 350 ms) + width (400 ms), idle at 400 ms.
        let t1 = motion::now();
        view.update(vcx, |h, cx| {
            h.state = LoadingState::Success;
            h.changed_at = Some(t1);
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);
        advance(ANIMATED_CHECK_DELAY + ANIMATED_CHECK_DURATION);
        render_frame(vcx);
        assert_idle(vcx);

        // Transition to Error: shake (500 ms) + cross (400 ms), idle at 500 ms.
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
        advance(LOADING_WIDTH_DURATION);
        render_frame(vcx);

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

    #[test]
    fn icon_pops_from_60_percent_and_text_rises_4px() {
        let _r = reduced_motion_override(false);
        let t0 = motion::now();
        assert_eq!(icon_pop_at(None, t0), (1.0, 1.0));
        let (s, a) = icon_pop_at(Some(t0), t0);
        assert!((s - 0.6).abs() < 1e-4 && a.abs() < 1e-4, "{s} {a}");
        assert_eq!(icon_pop_at(Some(t0), t0 + LOADING_ICON_POP), (1.0, 1.0));
        let (dy, a) = content_in_at(Some(t0), t0);
        assert!((dy - 4.0).abs() < 1e-4 && a.abs() < 1e-4);
        assert_eq!(content_in_at(Some(t0), t0 + LOADING_CONTENT_IN), (0.0, 1.0));
        assert_eq!(LOADING_WIDTH_DURATION, Duration::from_millis(400));
        assert_eq!(ERROR_SHAKE_DURATION, Duration::from_millis(500));
        assert_eq!(LOADING_RESET_AFTER, Duration::from_millis(1800));
    }

    struct ResetHost {
        state: LoadingState,
        changed_at: Option<Instant>,
    }

    impl Render for ResetHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let this = cx.entity();
            div().child(
                LoadingButton::new("lb-reset", &Theme::dark(), "Guardar")
                    .state(self.state)
                    .state_changed_at(self.changed_at)
                    .on_reset(move |_, cx| {
                        this.update(cx, |h, cx| {
                            h.state = LoadingState::Idle;
                            h.changed_at = Some(motion::now());
                            cx.notify();
                        });
                    }),
            )
        }
    }

    #[gpui::test]
    fn success_goes_back_to_idle_after_1800_ms(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = open_window(cx, |_, _| ResetHost {
            state: LoadingState::Success,
            changed_at: Some(motion::now()),
        });
        render_frame(vcx);
        vcx.executor().advance_clock(Duration::from_millis(1700));
        vcx.run_until_parked();
        assert_eq!(view.read_with(vcx, |h, _| h.state), LoadingState::Success);
        vcx.executor().advance_clock(Duration::from_millis(200));
        vcx.run_until_parked();
        assert_eq!(view.read_with(vcx, |h, _| h.state), LoadingState::Idle);
    }
}
