//! `HoldButton`: hold to confirm on the same button, the web `components/hold-confirm`
//! (`hold-confirm/engine.ts`, `hold-confirm.css`).
//!
//! Holding the button (pointer, `Space` or `Enter`) runs a fill across it over
//! [`HOLD_DURATION`] (`1200` ms, `power1.in`) while the button presses in to
//! [`HOLD_SCALE`] (`0.96`, `power1.out`) and its label swaps with a short blur
//! (`engine.ts:131-140`). Letting go early springs the fill back over
//! [`HOLD_RELEASE_DURATION`] (`500` ms, `SWATCH`) and the button back with `CLICK`
//! (`engine.ts:142-150`). Holding to the end confirms: the fill stays, the button gives the web
//! `press()` bounce, a check draws itself (`450` ms `power2.out` after `100` ms) and a `Burst` of
//! `8` pairs flies `34` px (`engine.ts:163-181`). After [`HOLD_RESET_AFTER`] (`1800` ms; `0` keeps
//! it confirmed) it resets (`power2.out` over `400` ms, `engine.ts:152-161`).
//!
//! Colours, sizes, radius and states are the web CSS's (`hold-confirm.css:8-80`): a `48` px tall,
//! `192` px wide pill (`padding: 0 1.75rem`, `gap: .5rem`, `border-radius: 64px`), the error
//! `--mk-h*` tones by default or the neutral `surface-3` / `text` pair
//! (`.mk-hold-confirm--neutral`, `hold-confirm.css:74-80`), and a `0.2s ease` colour transition.
//!
//! # Differences from the web
//!
//! GPUI has no element transform, so the `0.96` press is the kit's fixed-box size change (like
//! `press_squash`): the pill is laid out in a box of its resting size and the content fills the
//! inset one, so text and icons are not scaled (the same deviation `button.rs` documents). The
//! label's `blur(6px)` swap has no GPUI equivalent: opacity and a `4` px offset carry it. The web
//! `aria-describedby` hint stays out (this gpui has no accessibility tree).
//!
//! ```ignore
//! HoldButton::new("delete-account", &theme, "Eliminar cuenta")
//!     .duration(Duration::from_millis(1400))
//!     .done_label("Cuenta eliminada")
//!     .on_confirm(move |cx| { /* delete */ })
//! ```
//!
//! The move starts on pointer down or `Space`/`Enter` down (repeats ignored, like the web's
//! `key.repeat` guard) and cancels on release, `Space`/`Enter` up, pointer leaving, or focus loss.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ElementId, FontWeight, IntoElement, ParentElement, Pixels, RenderOnce, Rgba,
    SharedString, Size, Styled, Window, canvas, div, prelude::*, px, relative,
};
use mk_theme::motion::gsap;
use mk_theme::{Theme, motion::ease, rgb};

use crate::DISABLED_OPACITY;
use crate::focus;
use crate::motion::{self, Burst, CubicBezier, DrawPath, Ease, Tween, squash_at, squash_running};

/// Default hold time (`duration: 1200`, `hold-confirm/engine.ts:41`).
pub const HOLD_DURATION: Duration = Duration::from_millis(1200);
/// How far the button presses in while held (`scale: 0.96`, `engine.ts:137`).
pub const HOLD_SCALE: f32 = 0.96;
/// The fill springs back over this when released early (`setProgress(0, 0.5, EASE.swatch)`,
/// `engine.ts:148`).
pub const HOLD_RELEASE_DURATION: Duration = Duration::from_millis(500);
/// The reset after confirming runs over `0.4` s with `power2.out` (`engine.ts:160`).
pub const HOLD_RESET_DURATION: Duration = Duration::from_millis(400);
/// Default time confirmed before resetting (`resetAfter: 1800`, `engine.ts:42`); `0` keeps it.
pub const HOLD_RESET_AFTER: Duration = Duration::from_millis(1800);
/// Label swap out (`opacity 0`, `duration: 0.12`, `power2.in`, `engine.ts:119`).
pub const HOLD_LABEL_OUT: Duration = Duration::from_millis(120);
/// Label swap in (`duration: 0.25`, `POP`, `engine.ts:121`).
pub const HOLD_LABEL_IN: Duration = Duration::from_millis(250);
/// The check draws itself over `0.45` s after a `0.1` s delay (`engine.ts:175`).
pub const HOLD_CHECK_DURATION: Duration = Duration::from_millis(450);
/// Delay before the check starts (`delay: 0.1`, `engine.ts:175`).
pub const HOLD_CHECK_DELAY: Duration = Duration::from_millis(100);
/// The confirmation burst: `8` pairs over `34` px (`burst(button, { count: 8, distance: 34 })`,
/// `engine.ts:176`).
pub const HOLD_BURST_COUNT: usize = 8;
/// How far the burst particles fly, in pixels (`engine.ts:176`).
pub const HOLD_BURST_DISTANCE: f32 = 34.0;

/// Pill height (`min-height: 3rem`, `hold-confirm.css:19`).
pub const HOLD_MIN_HEIGHT: f32 = 48.0;
/// Pill minimum width (`min-width: 12rem`, `hold-confirm.css:20`).
pub const HOLD_MIN_WIDTH: f32 = 192.0;
/// Horizontal padding (`padding: 0 1.75rem`, `hold-confirm.css:21`).
pub const HOLD_PADDING_X: f32 = 28.0;
/// Gap between the check and the label (`gap: .5rem`, `hold-confirm.css:18`).
pub const HOLD_GAP: f32 = 8.0;
/// Full pill radius (`border-radius: 64px`, `hold-confirm.css:24`).
pub const HOLD_RADIUS: f32 = 64.0;
/// Inherited label size (`font: inherit`; the web base is 16 px).
pub const HOLD_FONT_SIZE: f32 = 16.0;
/// Check box and stroke (`width="18" height="18"`, `stroke-width="2.5"`, `engine.ts:33`), the
/// stroke scaled from the 24 px view box.
pub const HOLD_CHECK_SIZE: f32 = 18.0;
const CHECK_STROKE: f32 = 2.5 * HOLD_CHECK_SIZE / 24.0;
/// Colour transitions (`transition: color 0.2s ease`, `hold-confirm.css:34`).
pub const HOLD_COLOR_DURATION: Duration = Duration::from_millis(200);

/// The CSS `ease` curve (`cubic-bezier(.25,.1,.25,1)`, `hold-confirm.css:34`).
const CSS_EASE: CubicBezier = CubicBezier::new(0.25, 0.1, 0.25, 1.0);
const CSS_EASE_VALUE: Ease = Ease::Cubic(CSS_EASE);

/// The two web variants: the error tones (default) and `.mk-hold-confirm--neutral`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HoldTone {
    /// `--mk-hold-bg: --mk-error-soft`, fill `--mk-error` (`hold-confirm.css:9-12`). Default.
    #[default]
    Danger,
    /// `--mk-hold-bg: --mk-surface-3`, fill `--mk-text` (`hold-confirm.css:74-80`).
    Neutral,
}

/// The visible phases of a [`HoldButton`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HoldPhase {
    /// Waiting; the label is the authored one.
    #[default]
    Idle,
    /// Being held; the fill runs and the label is `holding_label`.
    Holding,
    /// Confirmed; the fill is full, the check shows and the label is `done_label`.
    Confirmed,
}

type ConfirmFn = Rc<dyn Fn(&mut App) + 'static>;

/// The per-instance configuration the timers read back.
#[derive(Clone)]
struct HoldConfig {
    idle_label: SharedString,
    holding_label: SharedString,
    done_label: SharedString,
    duration: Duration,
    reset_after: Duration,
}

impl HoldConfig {
    fn label_for(&self, phase: HoldPhase) -> &SharedString {
        match phase {
            HoldPhase::Idle => &self.idle_label,
            HoldPhase::Holding => &self.holding_label,
            HoldPhase::Confirmed => &self.done_label,
        }
    }
}

/// A label swap in flight: the old label and when it started.
struct LabelSwap {
    from: SharedString,
    at: Instant,
}

struct HoldState {
    fill: Tween<f32>,
    scale: Tween<f32>,
    color: Tween<f32>,
    phase: HoldPhase,
    token: u64,
    label: SharedString,
    swap: Option<LabelSwap>,
    check_at: Option<Instant>,
    burst_at: Option<Instant>,
    press_at: Option<Instant>,
    measured: Option<Size<Pixels>>,
    was_focused: bool,
    cfg: HoldConfig,
}

impl HoldState {
    fn new(cfg: HoldConfig) -> Self {
        Self {
            fill: Tween::new(0.0),
            scale: Tween::new(1.0),
            color: Tween::new(0.0),
            phase: HoldPhase::Idle,
            token: 0,
            label: cfg.idle_label.clone(),
            swap: None,
            check_at: None,
            burst_at: None,
            press_at: None,
            measured: None,
            was_focused: false,
            cfg,
        }
    }

    /// Starts the hold; returns the token the confirm timer must match. `None` when it cannot start.
    fn begin(&mut self, at: Instant) -> Option<u64> {
        if self.phase != HoldPhase::Idle {
            return None;
        }
        self.phase = HoldPhase::Holding;
        self.token = self.token.wrapping_add(1);
        self.fill.to_at(1.0, self.cfg.duration, gsap::POWER1_IN, at);
        if !motion::reduced_motion() {
            self.scale
                .to_at(HOLD_SCALE, self.cfg.duration, gsap::POWER1_OUT, at);
        }
        self.color
            .to_at(1.0, HOLD_COLOR_DURATION, CSS_EASE_VALUE, at);
        Some(self.token)
    }

    /// Released early: the fill and the button spring back.
    fn cancel(&mut self) {
        if self.phase != HoldPhase::Holding {
            return;
        }
        self.phase = HoldPhase::Idle;
        self.token = self.token.wrapping_add(1);
        self.fill.to(0.0, HOLD_RELEASE_DURATION, ease::SWATCH);
        if !motion::reduced_motion() {
            self.scale.to(1.0, HOLD_RELEASE_DURATION, ease::CLICK);
        }
        self.color.to(0.0, HOLD_COLOR_DURATION, CSS_EASE_VALUE);
    }

    /// Held to the end: fill full, press bounce, check and burst.
    fn confirm(&mut self, at: Instant) -> bool {
        if self.phase != HoldPhase::Holding {
            return false;
        }
        self.phase = HoldPhase::Confirmed;
        self.fill.set(1.0);
        self.scale.set(1.0);
        self.color.set(1.0);
        self.press_at = Some(at);
        self.check_at = Some(at);
        self.burst_at = Some(at);
        true
    }

    /// Back to idle (`reset()` in the web, `engine.ts:152-161`).
    fn reset(&mut self) {
        if self.phase == HoldPhase::Idle {
            return;
        }
        self.phase = HoldPhase::Idle;
        self.token = self.token.wrapping_add(1);
        self.fill.to(0.0, HOLD_RESET_DURATION, gsap::POWER2_OUT);
        self.scale.set(1.0);
        self.color.to(0.0, HOLD_COLOR_DURATION, CSS_EASE_VALUE);
        self.press_at = None;
        self.check_at = None;
        self.burst_at = None;
    }
}

/// The label to paint and how: `(text, alpha, vertical offset, still swapping)`.
fn label_frame(
    swap: Option<&LabelSwap>,
    target: &SharedString,
    at: Instant,
) -> (SharedString, f32, f32, bool) {
    let Some(swap) = swap else {
        return (target.clone(), 1.0, 0.0, false);
    };
    if motion::reduced_motion() {
        return (target.clone(), 1.0, 0.0, false);
    }
    let elapsed = at.saturating_duration_since(swap.at);
    let out = HOLD_LABEL_OUT.as_secs_f32();
    let inn = HOLD_LABEL_IN.as_secs_f32();
    let t = elapsed.as_secs_f32();
    if t < out {
        let p = gsap::POWER2_IN.solve(t / out);
        (swap.from.clone(), (1.0 - p).clamp(0.0, 1.0), -4.0 * p, true)
    } else if t < out + inn {
        let p = ease::POP.solve(((t - out) / inn).clamp(0.0, 1.0));
        (target.clone(), p.clamp(0.0, 1.0), 4.0 * (1.0 - p), true)
    } else {
        (target.clone(), 1.0, 0.0, false)
    }
}

/// What the render needs after ticking the tweens.
struct HoldView {
    fill: f32,
    scale: f32,
    color: f32,
    label: SharedString,
    label_alpha: f32,
    label_dy: f32,
    press_x: f32,
    press_y: f32,
    press_running: bool,
    confirmed: bool,
    check_at: Option<Instant>,
    burst_at: Option<Instant>,
    measured: Option<Size<Pixels>>,
}

/// Hold-to-confirm pill button. See the [module docs](self).
#[derive(IntoElement)]
pub struct HoldButton {
    id: SharedString,
    theme: Theme,
    label: SharedString,
    tone: HoldTone,
    duration: Duration,
    reset_after: Duration,
    holding_label: SharedString,
    done_label: SharedString,
    disabled: bool,
    focusable: bool,
    on_confirm: Option<ConfirmFn>,
}

impl HoldButton {
    /// A danger-toned hold button with the web defaults (`1200` ms, reset after `1800` ms,
    /// `"Mantén pulsado…"` / `"Confirmado"`).
    pub fn new(id: impl Into<SharedString>, theme: &Theme, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            label: label.into(),
            tone: HoldTone::Danger,
            duration: HOLD_DURATION,
            reset_after: HOLD_RESET_AFTER,
            holding_label: "Mantén pulsado…".into(),
            done_label: "Confirmado".into(),
            disabled: false,
            focusable: true,
            on_confirm: None,
        }
    }

    /// The error tones (default) or the neutral surface/text pair.
    #[must_use]
    pub fn tone(mut self, tone: HoldTone) -> Self {
        self.tone = tone;
        self
    }

    /// Hold time before confirming (default [`HOLD_DURATION`], `engine.ts:41`).
    #[must_use]
    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = duration;
        self
    }

    /// Hold time in milliseconds (see [`HoldButton::duration`]).
    #[must_use]
    pub fn duration_ms(mut self, millis: u64) -> Self {
        self.duration = Duration::from_millis(millis);
        self
    }

    /// Time confirmed before resetting; `Duration::ZERO` keeps it confirmed (default
    /// [`HOLD_RESET_AFTER`], `engine.ts:42`).
    #[must_use]
    pub fn reset_after(mut self, reset_after: Duration) -> Self {
        self.reset_after = reset_after;
        self
    }

    /// Label while being held (default `"Mantén pulsado…"`, `engine.ts:135`).
    #[must_use]
    pub fn holding_label(mut self, label: impl Into<SharedString>) -> Self {
        self.holding_label = label.into();
        self
    }

    /// Label once confirmed (default `"Confirmado"`, `engine.ts:173`).
    #[must_use]
    pub fn done_label(mut self, label: impl Into<SharedString>) -> Self {
        self.done_label = label.into();
        self
    }

    /// Dimmed (`0.5`), inert and not focusable (`hold-confirm.css:42-45`).
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Whether the button is a tab stop (default `true`).
    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Runs once when the hold reaches the end (`onConfirm`, `engine.ts:178`).
    #[must_use]
    pub fn on_confirm(mut self, f: impl Fn(&mut App) + 'static) -> Self {
        self.on_confirm = Some(Rc::new(f));
        self
    }

    fn colors(&self) -> (Rgba, Rgba, Rgba, Rgba) {
        let roles = self.theme.mk_roles();
        match self.tone {
            HoldTone::Danger => (
                rgb(roles.error_soft),
                rgb(roles.on_error_soft),
                rgb(roles.error),
                rgb(roles.on_error),
            ),
            HoldTone::Neutral => (
                rgb(roles.surface_3),
                rgb(roles.text),
                rgb(roles.text),
                rgb(roles.bg),
            ),
        }
    }
}

/// Starts a hold and schedules the confirmation and (optional) reset timers.
fn start_hold(
    state: &gpui::Entity<HoldState>,
    on_confirm: Option<ConfirmFn>,
    window: &mut Window,
    cx: &mut App,
) {
    let at = motion::now();
    let token = state.update(cx, |s, _| s.begin(at));
    let Some(token) = token else { return };
    window.refresh();

    let reset_after = state.read(cx).cfg.reset_after;
    let duration = state.read(cx).cfg.duration;
    let st = state.clone();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(duration).await;
        let fired = st
            .update(cx, |s, _| {
                if s.phase == HoldPhase::Holding && s.token == token {
                    s.confirm(motion::now());
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
        if !fired {
            return;
        }
        let _ = cx.refresh();
        if let Some(cb) = on_confirm {
            let _ = cx.update(|app| cb(app));
        }
        if reset_after.is_zero() {
            return;
        }
        cx.background_executor().timer(reset_after).await;
        let _ = st.update(cx, |s, _| {
            if s.phase == HoldPhase::Confirmed {
                s.reset();
            }
        });
        let _ = cx.refresh();
    })
    .detach();
}

/// Releases a hold before it completes.
fn cancel_hold(state: &gpui::Entity<HoldState>, window: &mut Window, cx: &mut App) {
    let changed = state.update(cx, |s, _| {
        if s.phase == HoldPhase::Holding {
            s.cancel();
            true
        } else {
            false
        }
    });
    if changed {
        window.refresh();
    }
}

impl RenderOnce for HoldButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let enabled = !self.disabled;
        let id = ElementId::from(self.id.clone());
        let el_id = id.clone();
        let focus = (enabled && self.focusable).then(|| focus::handle(window, cx, &el_id));
        let theme = self.theme;
        let (bg, fg, fill_color, on_fill) = self.colors();
        let cfg = HoldConfig {
            idle_label: self.label.clone(),
            holding_label: self.holding_label.clone(),
            done_label: self.done_label.clone(),
            duration: self.duration,
            reset_after: self.reset_after,
        };
        let state_key =
            ElementId::NamedChild(Box::new(id), SharedString::new_static("mk-hold-state"));
        let state = window.use_keyed_state(state_key, cx, |_, _| HoldState::new(cfg.clone()));

        let at = motion::now();
        let focused_now = focus.as_ref().is_some_and(|h| h.is_focused(window));
        let view = state.update(cx, |s, _| {
            s.cfg = cfg;
            if s.was_focused && !focused_now && s.phase == HoldPhase::Holding {
                s.cancel();
            }
            s.was_focused = focused_now;

            let target = s.cfg.label_for(s.phase).clone();
            if s.label != target {
                if motion::reduced_motion() {
                    s.label = target;
                    s.swap = None;
                } else {
                    s.swap = Some(LabelSwap {
                        from: s.label.clone(),
                        at,
                    });
                    s.label = target;
                }
            }

            let fill = s.fill.tick(window);
            let scale = s.scale.tick(window);
            let color = s.color.tick(window);
            let (label, label_alpha, label_dy, swapping) =
                label_frame(s.swap.as_ref(), &s.label, at);
            if swapping {
                motion::request_frame(window);
            }
            let press = squash_at(s.press_at, at);
            let press_running = squash_running(s.press_at, at);
            if press_running {
                motion::request_frame(window);
            }
            HoldView {
                fill: fill.clamp(0.0, 1.0),
                scale,
                color: color.clamp(0.0, 1.0),
                label,
                label_alpha,
                label_dy,
                press_x: press.x,
                press_y: press.y,
                press_running,
                confirmed: s.phase == HoldPhase::Confirmed,
                check_at: s.check_at,
                burst_at: s.burst_at,
                measured: s.measured,
            }
        });

        let sx = view.scale * view.press_x;
        let sy = view.scale * view.press_y;
        let scaling = (sx - 1.0).abs() > 1e-3 || (sy - 1.0).abs() > 1e-3 || view.press_running;
        let text_color = motion::lerp(fg, on_fill, view.color);

        let mut surface = div()
            .id(el_id.clone())
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(HOLD_GAP))
            .rounded(px(HOLD_RADIUS))
            .bg(bg)
            .overflow_hidden()
            .font_family(theme.typography.ui_family)
            .text_size(px(HOLD_FONT_SIZE))
            .font_weight(FontWeight::MEDIUM)
            .text_color(text_color)
            .when(enabled, |d| d.cursor_pointer())
            .when(!enabled, |d| d.opacity(DISABLED_OPACITY))
            .when(scaling, |d| d.size_full())
            .when(!scaling, |d| {
                d.min_h(px(HOLD_MIN_HEIGHT))
                    .min_w(px(HOLD_MIN_WIDTH))
                    .px(px(HOLD_PADDING_X))
            })
            // The fill (`transform-origin: left`, `scaleX` 0 -> 1, `hold-confirm.css:47-54`).
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(relative(view.fill))
                    .rounded(px(HOLD_RADIUS))
                    .bg(fill_color),
            );

        if view.confirmed {
            let check = DrawPath::check(on_fill)
                .width(px(CHECK_STROKE))
                .round_caps(true)
                .animate(
                    view.check_at.map(|t| t + HOLD_CHECK_DELAY),
                    HOLD_CHECK_DURATION,
                    gsap::POWER2_OUT,
                );
            surface = surface.child(
                div()
                    .relative()
                    .flex_none()
                    .size(px(HOLD_CHECK_SIZE))
                    .child(check),
            );
        }

        surface = surface.child(
            div()
                .relative()
                .top(px(view.label_dy))
                .opacity(view.label_alpha)
                .whitespace_nowrap()
                .child(view.label),
        );

        // The burst paints inside the (clipping) pill, like the web layer appended to the button.
        surface = surface.child(
            Burst::new(on_fill)
                .count(HOLD_BURST_COUNT)
                .distance(px(HOLD_BURST_DISTANCE))
                .started(view.burst_at),
        );

        // A canvas child measures the resting size the scaled box needs (only while unscaled).
        let measure = state.clone();
        let measure_scaling = scaling;
        surface = surface.child(
            canvas(
                move |bounds: Bounds<Pixels>, _, cx| {
                    if !measure_scaling {
                        measure.update(cx, |s, _| {
                            if s.measured != Some(bounds.size) {
                                s.measured = Some(bounds.size);
                            }
                        });
                    }
                },
                |_, (), _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        );

        let wired = focus::wire(
            surface,
            focus,
            &el_id,
            HOLD_MIN_HEIGHT / 2.0,
            theme.focus_ring(),
        );

        let mut wired = wired;
        if enabled {
            let st_down = state.clone();
            let st_up = state.clone();
            let st_up_out = state.clone();
            let st_key_up = state.clone();
            let confirm = self.on_confirm.clone();

            wired = wired
                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                    start_hold(&st_down, confirm.clone(), window, cx);
                })
                .on_mouse_up(gpui::MouseButton::Left, move |_, window, cx| {
                    cancel_hold(&st_up, window, cx);
                })
                .on_mouse_up_out(gpui::MouseButton::Left, move |_, window, cx| {
                    cancel_hold(&st_up_out, window, cx);
                })
                .on_key_up(move |ev: &gpui::KeyUpEvent, window, cx| {
                    let key = ev.keystroke.key.as_str();
                    if key == "space" || key == "enter" {
                        cx.stop_propagation();
                        cancel_hold(&st_key_up, window, cx);
                    }
                });
            let st_key = state.clone();
            let confirm_key = self.on_confirm.clone();
            wired = wired.on_key_down(move |ev: &gpui::KeyDownEvent, window, cx| {
                let key = ev.keystroke.key.as_str();
                if key == "space" || key == "enter" {
                    cx.stop_propagation();
                    if !ev.is_held {
                        start_hold(&st_key, confirm_key.clone(), window, cx);
                    }
                }
            });
        }

        let bound = if scaling {
            match view.measured {
                Some(size) => {
                    let dx = size.width * ((1.0 - sx) / 2.0);
                    let dy = size.height * ((1.0 - sy) / 2.0);
                    div()
                        .relative()
                        .flex_none()
                        .w(size.width)
                        .h(size.height)
                        .child(
                            div()
                                .absolute()
                                .left(dx)
                                .right(dx)
                                .top(dy)
                                .bottom(dy)
                                .child(wired),
                        )
                }
                None => div().flex_none().child(wired),
            }
        } else {
            div().flex_none().child(wired)
        };

        crate::layout_probe::mark(
            bound,
            crate::layout_probe::BoxKind::Widget,
            self.id.to_string(),
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Modifiers, MouseButton, Render, TestAppContext, Window, div, px};

    use super::*;
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{bounds_of, open_window, press};

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn constants_match_the_web_engine_and_css() {
        assert_eq!(HOLD_DURATION, ms(1200));
        assert_eq!(HOLD_SCALE, 0.96);
        assert_eq!(HOLD_RELEASE_DURATION, ms(500));
        assert_eq!(HOLD_RESET_DURATION, ms(400));
        assert_eq!(HOLD_RESET_AFTER, ms(1800));
        assert_eq!(HOLD_LABEL_OUT + HOLD_LABEL_IN, ms(370));
        assert_eq!(HOLD_CHECK_DURATION, ms(450));
        assert_eq!(HOLD_CHECK_DELAY, ms(100));
        assert_eq!(HOLD_BURST_COUNT, 8);
        assert_eq!(HOLD_BURST_DISTANCE, 34.0);
        assert_eq!(HOLD_MIN_HEIGHT, 48.0);
        assert_eq!(HOLD_MIN_WIDTH, 192.0);
        assert_eq!(HOLD_PADDING_X, 28.0);
        assert_eq!(HOLD_GAP, 8.0);
        assert_eq!(HOLD_RADIUS, 64.0);
        assert_eq!(HOLD_COLOR_DURATION, ms(200));
    }

    #[test]
    fn tones_match_the_web_css_and_read_at_rest() {
        // `[data-mk-hold]` and `.mk-hold-confirm--neutral` (`hold-confirm.css:8-80`).
        for theme in [Theme::light(), Theme::dark(), Theme::oled()] {
            let roles = theme.mk_roles();
            let danger = HoldButton::new("danger", &theme, "Eliminar cuenta");
            let (bg, fg, fill, on_fill) = danger.colors();
            assert_eq!(bg, mk_theme::rgb(roles.error_soft));
            assert_eq!(fg, mk_theme::rgb(roles.on_error_soft));
            assert_eq!(fill, mk_theme::rgb(roles.error));
            assert_eq!(on_fill, mk_theme::rgb(roles.on_error));
            assert!(
                mk_theme::contrast_ratio(roles.on_error_soft, roles.error_soft) >= 4.5,
                "the resting danger label must read on its pill"
            );

            let neutral = HoldButton::new("neutral", &theme, "Publicar").tone(HoldTone::Neutral);
            let (bg, fg, fill, on_fill) = neutral.colors();
            assert_eq!(bg, mk_theme::rgb(roles.surface_3));
            assert_eq!(fg, mk_theme::rgb(roles.text));
            assert_eq!(fill, mk_theme::rgb(roles.text));
            assert_eq!(on_fill, mk_theme::rgb(roles.bg));
            assert!(mk_theme::contrast_ratio(roles.text, roles.surface_3) >= 4.5);
        }
    }

    #[test]
    fn label_swap_uses_power2_in_then_pop_and_ends_on_the_target() {
        let _r = reduced_motion_override(false);
        let t0 = Instant::now();
        let from: SharedString = "Antes".into();
        let to: SharedString = "Después".into();
        let swap = LabelSwap {
            from: from.clone(),
            at: t0,
        };
        let (text, alpha, dy, running) = label_frame(Some(&swap), &to, t0);
        assert_eq!(text, from);
        assert!(alpha > 0.99 && (dy - 0.0).abs() < 1e-4 && running);
        let (text, _, _, _) = label_frame(Some(&swap), &to, t0 + HOLD_LABEL_OUT);
        assert_eq!(text, to);
        let (_, alpha, dy, running) =
            label_frame(Some(&swap), &to, t0 + HOLD_LABEL_OUT + HOLD_LABEL_IN);
        assert!(alpha > 0.99 && dy.abs() < 1e-4 && !running);
    }

    struct Host {
        theme: Theme,
        hits: Rc<Cell<u32>>,
        neutral: bool,
        disabled: bool,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let hits = self.hits.clone();
            div().size_full().p(px(24.0)).child(
                div().w(px(420.0)).child(
                    HoldButton::new("hold", &self.theme, "Eliminar cuenta")
                        .tone(if self.neutral {
                            HoldTone::Neutral
                        } else {
                            HoldTone::Danger
                        })
                        .disabled(self.disabled)
                        .on_confirm(move |_| hits.set(hits.get() + 1)),
                ),
            )
        }
    }

    fn host(neutral: bool, disabled: bool) -> (Rc<Cell<u32>>, Host) {
        let hits = Rc::new(Cell::new(0));
        (
            hits.clone(),
            Host {
                theme: Theme::dark(),
                hits,
                neutral,
                disabled,
            },
        )
    }

    fn bounds(cx: &mut crate::testing::VisualTestContext, id: &str) -> Bounds<Pixels> {
        bounds_of(cx, id).unwrap_or_else(|| panic!("missing `{id}`"))
    }

    fn mouse_down(cx: &mut crate::testing::VisualTestContext, at: gpui::Point<Pixels>) {
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
    }

    fn mouse_up(cx: &mut crate::testing::VisualTestContext, at: gpui::Point<Pixels>) {
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
    }

    #[gpui::test]
    fn mount_is_idle_at_the_web_size(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_hits, view) = host(false, false);
        let (_view, vcx) = open_window(cx, |_, _| view);
        assert_idle(vcx);
        let b = bounds(vcx, "hold");
        assert!(f32::from(b.size.height) >= HOLD_MIN_HEIGHT - 0.01);
        assert!(f32::from(b.size.width) >= HOLD_MIN_WIDTH - 0.01);
    }

    #[gpui::test]
    fn holding_to_the_end_confirms_once_and_then_rests(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (hits, view) = host(false, false);
        let (_view, vcx) = open_window(cx, |_, _| view);
        assert_idle(vcx);

        let at = bounds(vcx, "hold").center();
        mouse_down(vcx, at);
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "a running hold asks for frames");

        advance(HOLD_DURATION);
        vcx.executor().advance_clock(HOLD_DURATION);
        vcx.run_until_parked();
        assert_eq!(hits.get(), 1, "the hold confirms after 1200 ms");

        settle(vcx);
        assert_idle(vcx);
        assert_eq!(hits.get(), 1, "it confirms only once");
    }

    #[gpui::test]
    fn releasing_early_cancels_without_confirming(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (hits, view) = host(false, false);
        let (_view, vcx) = open_window(cx, |_, _| view);

        let at = bounds(vcx, "hold").center();
        mouse_down(vcx, at);
        advance(ms(600));
        render_frame(vcx);
        mouse_up(vcx, at);
        assert_eq!(hits.get(), 0, "releasing before the end cancels");
        settle(vcx);
        assert_idle(vcx);
        assert_eq!(hits.get(), 0);
    }

    #[gpui::test]
    fn space_confirm_is_idle_again_after_settling(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (hits, view) = host(false, false);
        let (_view, vcx) = open_window(cx, |_, _| view);

        press(vcx, "tab");
        vcx.simulate_keystrokes("space");
        vcx.run_until_parked();
        advance(HOLD_DURATION);
        vcx.executor().advance_clock(HOLD_DURATION);
        vcx.run_until_parked();
        assert_eq!(hits.get(), 1, "Space holds to confirm");
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn disabled_ignores_pointer_and_keys(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (hits, view) = host(false, true);
        let (_view, vcx) = open_window(cx, |_, _| view);
        assert_idle(vcx);

        let at = bounds(vcx, "hold").center();
        mouse_down(vcx, at);
        advance(HOLD_DURATION);
        vcx.executor().advance_clock(HOLD_DURATION);
        vcx.run_until_parked();
        assert_eq!(hits.get(), 0, "a disabled hold ignores the pointer");

        press(vcx, "tab space");
        assert_eq!(hits.get(), 0, "and the keyboard");
    }

    #[gpui::test]
    fn reduced_motion_holds_without_frames_at_rest(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (hits, view) = host(true, false);
        let (_view, vcx) = open_window(cx, |_, _| view);
        assert_idle(vcx);

        let at = bounds(vcx, "hold").center();
        mouse_down(vcx, at);
        advance(HOLD_DURATION);
        vcx.executor().advance_clock(HOLD_DURATION);
        vcx.run_until_parked();
        assert_eq!(hits.get(), 1, "the confirmation still arrives on time");
        settle(vcx);
        assert_idle(vcx);
    }
}
