//! `SlideConfirm`: "slide to confirm" ("Desliza para pagar"), the web
//! `components/slide-confirm` (`slide-confirm/engine.ts`, `slide-confirm.css`).
//!
//! A pill track with a round thumb and a centred label. The thumb follows the pointer 1:1 (with
//! rubber before the start and a little past the end), a tonal fill trails it and the label blurs
//! away as it goes (`engine.ts:426-434`, `slide-confirm.css:68-86`). Released before
//! [`SLIDE_DEFAULT_THRESHOLD`] it springs back on `SWATCH` over `0.55` s; past it, the control arms
//! and snaps to the end (`0.32` s `SWATCH`) and confirms (`engine.ts:447-451`, `:342-349`).
//!
//! Confirming may run async work: [`SlideConfirm::on_confirm`] can return a [`Task`]; the control
//! shows the spinner and [`SlideConfirm::loading_label`] until it settles, then the success colour
//! wipes the track (`0.6` s `WIPE`, `engine.ts:299`), the check draws itself and a `Burst` of `9`
//! pairs flies `38` px (`engine.ts:312-327`), or a danger tint, the error shake and
//! [`SlideConfirm::error_label`] show before resetting after [`SLIDE_ERROR_DURATION`]
//! (`engine.ts:330-340`). Without a task the success is immediate.
//!
//! Sizes, colours and radii are the web CSS's (`slide-confirm.css:4-283`): a `60` px track
//! (`--mk-slide-height`), `6` px inset, a `48` px thumb, `15` px label, `192` px minimum width,
//! `surface-4` track, `text` thumb, `bg` icon, `accent` success and `error` failure. Keyboard is the
//! web's: arrows step by quarters, `PageUp`/`PageDown` by halves, `End`, `Enter` and `Space`
//! confirm (the thumb travels across), `Home` and `Escape` send it back, and a blur mid-way returns
//! it (`engine.ts:484-498`).
//!
//! # Differences from the web
//!
//! GPUI has no `clip-path`, `filter: blur`, gradient-clipped text or `background-position`
//! animation: the success wipe is a left-to-right width growth (`WIPE`), the label crossfade uses
//! opacity plus a `28` px offset instead of blur, and the shimmering label and the idle arrow nudge
//! (both infinite CSS animations) are not drawn — they would ask for frames at rest, which the kit
//! forbids. The floating thumb scale and press are size changes (no element transform). The web
//! `aria-*` slider roles and the hidden form input have no GPUI counterpart. The focus ring is the
//! kit's shared one around the whole control instead of the web's halo around the thumb. The
//! success check and burst run as soon as the outcome lands (the web delays them until the thumb
//! arrives).
//!
//! ```ignore
//! SlideConfirm::new("pay", &theme)
//!     .label("Desliza para pagar")
//!     .on_confirm(move |cx| Some(cx.spawn(async move |cx| pay().await)))
//! ```
//!
//! Dragging starts on the thumb (the track tap only leans the thumb forward). A simple click does
//! not confirm: it must be dragged past the threshold or confirmed with the keyboard.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, BoxShadow, CursorStyle, ElementId, Entity, FontWeight, IntoElement, ParentElement,
    Pixels, Render, RenderOnce, Rgba, SharedString, Styled, Task, Window, canvas, div, point,
    prelude::*, px, relative,
};
use mk_theme::motion::gsap;
use mk_theme::{Theme, motion::ease, rgb};

use crate::DISABLED_OPACITY;
use crate::focus;
use crate::motion::{
    self, Burst, DrawPath, Ease, PathPoint, Tween, loop_frame, progress, squash_at, squash_running,
};

/// Default track height (`--mk-slide-height: 60px`, `slide-confirm.css:6`).
pub const SLIDE_HEIGHT: f32 = 60.0;
/// Inset between the track edge and the thumb (`--mk-slide-inset: 6px`, `slide-confirm.css:7`).
pub const SLIDE_INSET: f32 = 6.0;
/// Thumb diameter (`--mk-slide-thumb-size: height - 2 * inset`, `slide-confirm.css:8`), `48` at the
/// default height.
pub const SLIDE_THUMB: f32 = SLIDE_HEIGHT - 2.0 * SLIDE_INSET;
/// Minimum width (`min-width: 12rem`, `slide-confirm.css:25`).
pub const SLIDE_MIN_WIDTH: f32 = 192.0;
/// Default confirm threshold (`threshold` default `0.9`, `engine.ts:104`).
pub const SLIDE_DEFAULT_THRESHOLD: f32 = 0.9;
/// Smallest accepted threshold (`clamp(options.threshold, 0.05, 1)`, `engine.ts:104`).
pub const SLIDE_MIN_THRESHOLD: f32 = 0.05;
/// Label size (`font-size: 0.9375rem`, `slide-confirm.css:78`).
pub const SLIDE_LABEL_SIZE: f32 = 15.0;
/// Icon box (`svg { width: 22px; height: 22px }`, `slide-confirm.css:203-206`).
pub const SLIDE_ICON_SIZE: f32 = 22.0;
/// Default time confirmed before resetting (`resetAfter` default `0`, `engine.ts:105`).
pub const SLIDE_RESET_AFTER: Duration = Duration::ZERO;
/// Default time an error shows before resetting (`errorDuration: 1800`, `engine.ts:106`).
pub const SLIDE_ERROR_DURATION: Duration = Duration::from_millis(1800);
/// Snap to the end on release (`moveTo(1, 0.32, EASE.swatch)`, `engine.ts:349`).
pub const SLIDE_SNAP: Duration = Duration::from_millis(320);
/// Travel across the track for a keyboard confirm (`moveTo(1, 0.6, EASE.wipe)`, `engine.ts:348`).
pub const SLIDE_ACROSS: Duration = Duration::from_millis(600);
/// Spring back on a release before the threshold (`moveTo(0, 0.55, EASE.swatch)`, `engine.ts:450`).
pub const SLIDE_RETURN: Duration = Duration::from_millis(550);
/// Return after a blur mid-way (`moveTo(0, 0.55, ...)`, `engine.ts:482`).
pub const SLIDE_BLUR_RETURN: Duration = Duration::from_millis(550);
/// Keyboard step move (`moveTo(next, 0.4, EASE.swatch)`, `engine.ts:497`).
pub const SLIDE_KEY_STEP: Duration = Duration::from_millis(400);
/// `Home` / `Escape` back (`moveTo(0, 0.45, EASE.swatch)`, `engine.ts:493`).
pub const SLIDE_HOME: Duration = Duration::from_millis(450);
/// Reset after success/error (`moveTo(0, 0.6, EASE.swatch)`, `engine.ts:387`).
pub const SLIDE_RESET: Duration = Duration::from_millis(600);
/// Grab scale-in (`scale: .92`, `duration: .15`, `power2.out`, `engine.ts:402`).
pub const SLIDE_GRAB_IN: Duration = Duration::from_millis(150);
/// Grab scale-out (`duration: .5`, `CLICK`, `engine.ts:402`).
pub const SLIDE_GRAB_OUT: Duration = Duration::from_millis(500);
/// Thumb scale while grabbed (`scale: 0.92`, `engine.ts:402`).
pub const SLIDE_GRAB_SCALE: f32 = 0.92;
/// The success wipe (`clip-path` reveal, `duration: 0.6`, `EASE.wipe`, `engine.ts:299`).
pub const SLIDE_WIPE: Duration = Duration::from_millis(600);
/// The danger tint fade-in (`duration: 0.25`, `power2.out`, `engine.ts:293`).
pub const SLIDE_ERROR_FADE: Duration = Duration::from_millis(250);
/// The outcome fade-out (`opacity 0`, `duration: 0.35`, `power2.out`, `engine.ts:306`).
pub const SLIDE_SWEEP_OUT: Duration = Duration::from_millis(350);
/// The label swap out (`duration: 0.12`, `power2.in`, `engine.ts:271`).
pub const SLIDE_LABEL_OUT: Duration = Duration::from_millis(120);
/// The label swap in (`duration: 0.3`, `POP`, `engine.ts:275`).
pub const SLIDE_LABEL_IN: Duration = Duration::from_millis(300);
/// The check draws in over `0.45` s after `0.12` s (`engine.ts:321`).
pub const SLIDE_CHECK_DURATION: Duration = Duration::from_millis(450);
/// Delay before the check starts (`delay: 0.12`, `engine.ts:321`).
pub const SLIDE_CHECK_DELAY: Duration = Duration::from_millis(120);
/// Success burst: `9` pairs over `38` px (`burst(spark, { count: 9, distance: 38 })`,
/// `engine.ts:324`).
pub const SLIDE_BURST_COUNT: usize = 9;
/// How far the burst flies, in pixels (`engine.ts:324`).
pub const SLIDE_BURST_DISTANCE: f32 = 38.0;
/// The error shake distance (`shake(root, 6)`, `engine.ts:337`).
pub const SLIDE_ERROR_SHAKE: f32 = 6.0;
/// Keyboard step (`±0.25`), in quarters (`engine.ts:494-495`).
pub const SLIDE_KEY_STEP_VALUE: f32 = 0.25;
/// Keyboard page step (`±0.5`, `engine.ts:494`).
pub const SLIDE_KEY_PAGE_VALUE: f32 = 0.5;
/// Rubbery give before the start, in pixels (`-14 * (1 - exp(px / 14))`, `engine.ts:431`).
const RUBBER_BEFORE: f32 = 14.0;
/// Rubbery give past the end, in pixels (`6 * (1 - exp(-(px - span) / 6))`, `engine.ts:431`).
const RUBBER_AFTER: f32 = 6.0;
/// The track-tap lean over `0.18` s and back over `0.6` s (`engine.ts:471`).
const LEAN: Duration = Duration::from_millis(180);
/// The thumb's leaning translation while dragging (`--mk-slide-at * 3px`, `slide-confirm.css:222`).
const ARROW_LEAN: f32 = 3.0;
/// The label's horizontal drift as it fades (`--mk-slide-at * 28px`, `slide-confirm.css:84`).
const LABEL_DRIFT: f32 = 28.0;
/// Spinner turn period (`0.8s linear infinite`, `slide-confirm.css:243`).
const SPIN_PERIOD: Duration = Duration::from_millis(800);

/// The four web states (`data-mk-state`, `engine.ts:24`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SlideConfirmState {
    /// Waiting.
    #[default]
    Idle,
    /// The thumb is held and following the pointer.
    Dragging,
    /// A confirm task is pending.
    Loading,
    /// Confirmed.
    Success,
    /// The confirm task failed (or it threw).
    Error,
}

/// What the outcome colour wiped in with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SweepTone {
    #[default]
    Success,
    Error,
}

type ConfirmFn = Rc<dyn Fn(&mut App) -> Option<Task<Result<(), SharedString>>> + 'static>;
type StateFn = Rc<dyn Fn(SlideConfirmState, &mut App) + 'static>;

#[derive(Clone)]
struct SlideConfig {
    idle: SharedString,
    loading: SharedString,
    success: SharedString,
    error: SharedString,
    threshold: f32,
    reset_after: Duration,
    error_duration: Duration,
    burst: bool,
    disabled: bool,
    on_state: Option<StateFn>,
}

impl SlideConfig {
    fn label_for(&self, phase: SlideConfirmState) -> &SharedString {
        match phase {
            SlideConfirmState::Idle | SlideConfirmState::Dragging => &self.idle,
            SlideConfirmState::Loading => &self.loading,
            SlideConfirmState::Success => &self.success,
            SlideConfirmState::Error => &self.error,
        }
    }
}

struct LabelSwap {
    from: SharedString,
    at: Instant,
}

struct DragStart {
    start_x: f32,
    start_p: f32,
    span: f32,
}

struct SlideState {
    shown: Tween<f32>,
    goal: f32,
    grab: Tween<f32>,
    press_at: Option<Instant>,
    shake_at: Option<Instant>,
    phase: SlideConfirmState,
    token: u64,
    label: SharedString,
    swap: Option<LabelSwap>,
    sweep_at: Option<Instant>,
    sweep_tone: SweepTone,
    sweep_out_at: Option<Instant>,
    width: f32,
    drag: Option<DragStart>,
    armed: bool,
    was_focused: bool,
    cfg: SlideConfig,
}

impl SlideState {
    fn new(cfg: SlideConfig) -> Self {
        Self {
            shown: Tween::new(0.0),
            goal: 0.0,
            grab: Tween::new(1.0),
            press_at: None,
            shake_at: None,
            phase: SlideConfirmState::Idle,
            token: 0,
            label: cfg.idle.clone(),
            swap: None,
            sweep_at: None,
            sweep_tone: SweepTone::Success,
            sweep_out_at: None,
            width: 0.0,
            drag: None,
            armed: false,
            was_focused: false,
            cfg,
        }
    }

    /// The value painted now, or the target while gliding (the web reads `shown.p`).
    fn current(&self) -> f32 {
        if self.shown.is_running() {
            self.goal
        } else {
            self.shown.value()
        }
    }

    fn move_to(&mut self, p: f32, duration: Duration, curve: Ease) {
        self.goal = p;
        if duration.is_zero() {
            self.shown.set(p);
        } else {
            self.shown.to(p, duration, curve);
        }
    }
}

/// The rubber-band mapping around `[0, span]` (`engine.ts:431`).
pub fn rubber_at(raw: f32, span: f32) -> f32 {
    let span = span.max(1.0);
    if raw < 0.0 {
        -RUBBER_BEFORE * (1.0 - (raw / RUBBER_BEFORE).exp())
    } else if raw > span {
        span + RUBBER_AFTER * (1.0 - (-(raw - span) / RUBBER_AFTER).exp())
    } else {
        raw
    }
}

/// The thumb travel: the track's inner width (`width - height`; see [`thumb_left`]).
pub fn slide_travel(width: f32, height: f32) -> f32 {
    (width - height).max(1.0)
}

/// Thumb left edge for progress `p` inside a `width` x `height` track (`slide-confirm.css:135`).
pub fn thumb_left(p: f32, width: f32, height: f32) -> f32 {
    SLIDE_INSET + p * slide_travel(width, height)
}

/// The trailing fill width in px (`slide-confirm.css:43`): `height + at * travel`, `at` clamped.
pub fn fill_width(p: f32, width: f32, height: f32) -> f32 {
    height + p.clamp(0.0, 1.0) * slide_travel(width, height)
}

/// One keyboard step from `from` (`engine.ts:494-495`): quarters, clamped to `[0, 1]`.
pub fn slide_key_value(from: f32, delta: f32) -> f32 {
    (((from + delta) * 4.0).round() / 4.0).clamp(0.0, 1.0)
}

impl Default for DragStart {
    fn default() -> Self {
        Self {
            start_x: 0.0,
            start_p: 0.0,
            span: 1.0,
        }
    }
}

/// The label to paint and how, with the web's out/in blur swap approximated by opacity + offset.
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
    let out = SLIDE_LABEL_OUT.as_secs_f32();
    let inn = SLIDE_LABEL_IN.as_secs_f32();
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

fn set_phase(s: &mut SlideState, next: SlideConfirmState, cx: &mut App) {
    if s.phase == next {
        return;
    }
    s.phase = next;
    if let Some(cb) = s.cfg.on_state.clone() {
        cb(next, cx);
    }
}

fn reset(s: &mut SlideState, at: Instant, cx: &mut App) {
    let was = s.phase;
    s.token = s.token.wrapping_add(1);
    set_phase(s, SlideConfirmState::Idle, cx);
    if matches!(
        was,
        SlideConfirmState::Loading | SlideConfirmState::Success | SlideConfirmState::Error
    ) {
        s.sweep_out_at = Some(at);
    }
    s.drag = None;
    s.armed = false;
    s.grab.set(1.0);
    s.press_at = None;
    s.shake_at = None;
    s.move_to(0.0, SLIDE_RESET, ease::SWATCH);
}

/// Puts the control in the success or error outcome and records the sweep.
fn finish(s: &mut SlideState, ok: bool, at: Instant, cx: &mut App) {
    if matches!(
        s.phase,
        SlideConfirmState::Success | SlideConfirmState::Error
    ) {
        return;
    }
    if ok {
        set_phase(s, SlideConfirmState::Success, cx);
        s.sweep_tone = SweepTone::Success;
        s.press_at = Some(at);
    } else {
        set_phase(s, SlideConfirmState::Error, cx);
        s.sweep_tone = SweepTone::Error;
        s.shake_at = Some(at);
    }
    s.sweep_at = Some(at);
    s.sweep_out_at = None;
    s.grab.set(1.0);
}

fn schedule_reset(state: &Entity<SlideState>, wait: Duration, cx: &mut App) {
    if wait.is_zero() {
        return;
    }
    let st = state.clone();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(wait).await;
        let _ = st.update(cx, |s, cx| {
            if matches!(
                s.phase,
                SlideConfirmState::Success | SlideConfirmState::Error
            ) {
                reset(s, motion::now(), cx);
            }
        });
        let _ = cx.refresh();
    })
    .detach();
}

/// Starts the snap (release past the threshold or a keyboard confirm) and runs `on_confirm`.
fn run(
    state: &Entity<SlideState>,
    across: bool,
    confirm: Option<&ConfirmFn>,
    window: &mut Window,
    cx: &mut App,
) {
    let at = motion::now();
    let started = state.update(cx, |s, _| {
        if s.cfg.disabled
            || matches!(
                s.phase,
                SlideConfirmState::Loading | SlideConfirmState::Success
            )
        {
            return false;
        }
        s.token = s.token.wrapping_add(1);
        s.armed = false;
        s.drag = None;
        if across {
            s.press_at = Some(at);
            s.grab.set(1.0);
            s.move_to(1.0, SLIDE_ACROSS, ease::WIPE);
        } else {
            s.move_to(1.0, SLIDE_SNAP, ease::SWATCH);
        }
        true
    });
    if !started {
        return;
    }
    window.refresh();

    let task = confirm.and_then(|f| f(cx));
    match task {
        Some(task) => {
            state.update(cx, |s, cx| {
                set_phase(s, SlideConfirmState::Loading, cx);
            });
            window.refresh();
            let st = state.clone();
            cx.spawn(async move |cx| {
                let outcome = task.await;
                let ok = outcome.is_ok();
                let _ = st.update(cx, |s, cx| finish(s, ok, motion::now(), cx));
                let _ = cx.refresh();
                let wait = st
                    .read_with(cx, |s, _| {
                        if ok {
                            s.cfg.reset_after
                        } else {
                            s.cfg.error_duration
                        }
                    })
                    .unwrap_or(Duration::ZERO);
                if !wait.is_zero() {
                    cx.background_executor().timer(wait).await;
                    let _ = st.update(cx, |s, cx| {
                        if matches!(
                            s.phase,
                            SlideConfirmState::Success | SlideConfirmState::Error
                        ) {
                            reset(s, motion::now(), cx);
                        }
                    });
                    let _ = cx.refresh();
                }
            })
            .detach();
        }
        None => {
            state.update(cx, |s, cx| finish(s, true, at, cx));
            window.refresh();
            let wait = state.read(cx).cfg.reset_after;
            schedule_reset(state, wait, cx);
        }
    }
}

struct SlideView {
    shown: f32,
    grab: f32,
    press_x: f32,
    press_y: f32,
    label: SharedString,
    label_alpha: f32,
    label_dy: f32,
    sweep_opacity: f32,
    sweep_fraction: f32,
    sweep_tone: SweepTone,
    width: f32,
    armed: bool,
    phase: SlideConfirmState,
    sweep_at: Option<Instant>,
    burst_at: Option<Instant>,
}

struct ThumbDrag(SharedString);

struct SlideDragGhost;

impl Render for SlideDragGhost {
    fn render(&mut self, _window: &mut Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

fn check_icon(color: Rgba, started: Option<Instant>) -> impl IntoElement {
    div().relative().size(px(SLIDE_ICON_SIZE)).child(
        DrawPath::check(color)
            .width(px(2.4 * SLIDE_ICON_SIZE / 24.0))
            .round_caps(true)
            .animate(
                started.map(|t| t + SLIDE_CHECK_DELAY),
                SLIDE_CHECK_DURATION,
                gsap::POWER2_OUT,
            ),
    )
}

fn cross_icon(color: Rgba) -> impl IntoElement {
    div().relative().size(px(SLIDE_ICON_SIZE)).child(
        DrawPath::svg(24.0, 24.0, "M6 6l12 12M18 6L6 18", color)
            .width(px(2.4 * SLIDE_ICON_SIZE / 24.0))
            .round_caps(true)
            .progress(1.0),
    )
}

fn arrow_icon(color: Rgba, shift: f32) -> impl IntoElement {
    div()
        .relative()
        .left(px(shift))
        .size(px(SLIDE_ICON_SIZE))
        .child(
            DrawPath::svg(24.0, 24.0, "M5 12h14M13 6l6 6-6 6", color)
                .width(px(2.4 * SLIDE_ICON_SIZE / 24.0))
                .round_caps(true)
                .progress(1.0),
        )
}

/// A spinner arc over a faint ring, turned by the shared activity loop (only while loading).
fn spinner_icon(color: Rgba, window: &Window) -> impl IntoElement {
    let faint = Rgba { a: 0.25, ..color };
    let angle = if motion::reduced_motion() {
        -std::f32::consts::FRAC_PI_2
    } else {
        -std::f32::consts::FRAC_PI_2 + loop_frame(window, SPIN_PERIOD) * std::f32::consts::TAU
    };
    let ring: Vec<PathPoint> = (0..=32)
        .map(|i| {
            let a = i as f32 / 32.0 * std::f32::consts::TAU;
            [12.0 + 8.5 * a.cos(), 12.0 + 8.5 * a.sin()]
        })
        .collect();
    let arc: Vec<PathPoint> = (0..=20)
        .map(|i| {
            let a = angle + i as f32 / 20.0 * std::f32::consts::TAU * 0.72;
            [12.0 + 8.5 * a.cos(), 12.0 + 8.5 * a.sin()]
        })
        .collect();
    div()
        .relative()
        .size(px(SLIDE_ICON_SIZE))
        .child(
            DrawPath::new(24.0, 24.0, faint)
                .polyline(ring)
                .width(px(2.4 * SLIDE_ICON_SIZE / 24.0))
                .progress(1.0),
        )
        .child(
            DrawPath::new(24.0, 24.0, color)
                .polyline(arc)
                .width(px(2.4 * SLIDE_ICON_SIZE / 24.0))
                .round_caps(true)
                .progress(1.0),
        )
}

fn ring(color: Rgba, spread: f32, alpha: f32) -> BoxShadow {
    BoxShadow {
        color: Rgba { a: alpha, ..color }.into(),
        offset: point(px(0.0), px(0.0)),
        blur_radius: px(0.0),
        spread_radius: px(spread),
    }
}

fn drop(shadow: Rgba, y: f32, blur: f32, alpha: f32) -> BoxShadow {
    BoxShadow {
        color: Rgba { a: alpha, ..shadow }.into(),
        offset: point(px(0.0), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.0),
    }
}

struct SlideColors {
    track: Rgba,
    fill: Rgba,
    fill_armed: Rgba,
    thumb: Rgba,
    icon: Rgba,
    label: Rgba,
    success: Rgba,
    on_success: Rgba,
    error: Rgba,
    on_error: Rgba,
    error_soft: Rgba,
    on_error_soft: Rgba,
    shadow: Rgba,
}

/// Slide-to-confirm pill. See the [module docs](self).
#[derive(IntoElement)]
pub struct SlideConfirm {
    id: SharedString,
    theme: Theme,
    label: SharedString,
    loading_label: SharedString,
    success_label: SharedString,
    error_label: SharedString,
    threshold: f32,
    reset_after: Duration,
    error_duration: Duration,
    burst: bool,
    disabled: bool,
    focusable: bool,
    height: f32,
    on_confirm: Option<ConfirmFn>,
    on_state_change: Option<StateFn>,
}

impl SlideConfirm {
    /// A slide-to-confirm pill with the web defaults (`"Desliza para pagar"`, threshold `0.9`,
    /// `"Procesando…"`, `"Pagado"`, `"Pago rechazado"`, stays confirmed).
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            label: "Desliza para pagar".into(),
            loading_label: "Procesando…".into(),
            success_label: "Pagado".into(),
            error_label: "Pago rechazado".into(),
            threshold: SLIDE_DEFAULT_THRESHOLD,
            reset_after: SLIDE_RESET_AFTER,
            error_duration: SLIDE_ERROR_DURATION,
            burst: true,
            disabled: false,
            focusable: true,
            height: SLIDE_HEIGHT,
            on_confirm: None,
            on_state_change: None,
        }
    }

    /// The resting label (`label`, `engine.ts:99`).
    #[must_use]
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    /// Text while a confirm task is pending (`loadingLabel`, `engine.ts:101`).
    #[must_use]
    pub fn loading_label(mut self, label: impl Into<SharedString>) -> Self {
        self.loading_label = label.into();
        self
    }

    /// Text once confirmed (`successLabel`, `engine.ts:102`).
    #[must_use]
    pub fn success_label(mut self, label: impl Into<SharedString>) -> Self {
        self.success_label = label.into();
        self
    }

    /// Text when the confirm task fails (`errorLabel`, `engine.ts:103`).
    #[must_use]
    pub fn error_label(mut self, label: impl Into<SharedString>) -> Self {
        self.error_label = label.into();
        self
    }

    /// Progress `0.05..=1` that confirms on release (default [`SLIDE_DEFAULT_THRESHOLD`],
    /// `engine.ts:104`).
    #[must_use]
    pub fn threshold(mut self, threshold: f32) -> Self {
        self.threshold = threshold.clamp(SLIDE_MIN_THRESHOLD, 1.0);
        self
    }

    /// Time confirmed before resetting; `Duration::ZERO` stays confirmed (default `0`,
    /// `engine.ts:105`).
    #[must_use]
    pub fn reset_after(mut self, reset_after: Duration) -> Self {
        self.reset_after = reset_after;
        self
    }

    /// How long an error shows before resetting (default [`SLIDE_ERROR_DURATION`]).
    #[must_use]
    pub fn error_duration(mut self, error_duration: Duration) -> Self {
        self.error_duration = error_duration;
        self
    }

    /// Whether the success `Burst` runs (default `true`, `engine.ts:324`).
    #[must_use]
    pub fn burst(mut self, burst: bool) -> Self {
        self.burst = burst;
        self
    }

    /// Attenuates the control and ignores drag and keyboard (default `false`).
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Whether the thumb is a tab stop (default `true`).
    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Track height in px (default [`SLIDE_HEIGHT`], `--mk-slide-height`).
    #[must_use]
    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(SLIDE_INSET * 2.0 + 8.0);
        self
    }

    /// Runs on confirm. Return `None` to succeed at once, or `Some(task)` to show the spinner
    /// until it settles (a rejected task shows the error).
    #[must_use]
    pub fn on_confirm(
        mut self,
        f: impl Fn(&mut App) -> Option<Task<Result<(), SharedString>>> + 'static,
    ) -> Self {
        self.on_confirm = Some(Rc::new(f));
        self
    }

    /// Called on every state change (`onStateChange`, `engine.ts:257`).
    #[must_use]
    pub fn on_state_change(mut self, f: impl Fn(SlideConfirmState, &mut App) + 'static) -> Self {
        self.on_state_change = Some(Rc::new(f));
        self
    }

    fn colors(&self) -> SlideColors {
        let roles = self.theme.mk_roles();
        let track = rgb(roles.surface_4);
        let text = rgb(roles.text);
        SlideColors {
            track,
            fill: Rgba { a: 0.14, ..text },
            fill_armed: Rgba {
                a: 0.26,
                ..rgb(roles.accent)
            },
            thumb: text,
            icon: rgb(roles.bg),
            label: rgb(roles.muted),
            success: rgb(roles.accent),
            on_success: rgb(roles.on_accent),
            error: rgb(roles.error),
            on_error: rgb(roles.on_error),
            error_soft: Rgba {
                a: 0.24,
                ..rgb(roles.error)
            },
            on_error_soft: rgb(roles.on_error_soft),
            shadow: rgb(roles.shadow_color),
        }
    }
}

/// Finishes a drag (inside or outside the track) or ignores a non-drag release.
fn release(
    state: &Entity<SlideState>,
    threshold: f32,
    confirm: Option<&ConfirmFn>,
    window: &mut Window,
    cx: &mut App,
) {
    let decided = state.update(cx, |s, _| {
        if s.phase != SlideConfirmState::Dragging {
            return None;
        }
        let p = s.shown.value();
        s.drag = None;
        s.grab.to(1.0, SLIDE_GRAB_OUT, ease::CLICK);
        Some(p >= threshold)
    });
    let Some(confirm_it) = decided else { return };
    window.refresh();
    if confirm_it {
        run(state, false, confirm, window, cx);
    } else {
        state.update(cx, |s, cx| {
            set_phase(s, SlideConfirmState::Idle, cx);
            s.move_to(0.0, SLIDE_RETURN, ease::SWATCH);
        });
        window.refresh();
    }
}

impl RenderOnce for SlideConfirm {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let enabled = !self.disabled;
        let id = ElementId::from(self.id.clone());
        let thumb_id = ElementId::from(SharedString::from(format!("{}-thumb", self.id)));
        let focus = (enabled && self.focusable).then(|| focus::handle(window, cx, &id));
        let theme = self.theme;
        let colors = self.colors();
        let height = self.height;
        let cfg = SlideConfig {
            idle: self.label.clone(),
            loading: self.loading_label.clone(),
            success: self.success_label.clone(),
            error: self.error_label.clone(),
            threshold: self.threshold,
            reset_after: self.reset_after,
            error_duration: self.error_duration,
            burst: self.burst,
            disabled: self.disabled,
            on_state: self.on_state_change.clone(),
        };
        let state_key = ElementId::NamedChild(
            Box::new(id.clone()),
            SharedString::new_static("mk-slide-state"),
        );
        let state = window.use_keyed_state(state_key, cx, |_, _| SlideState::new(cfg.clone()));

        let at = motion::now();
        let focused_now = focus.as_ref().is_some_and(|h| h.is_focused(window));
        let view = state.update(cx, |s, _| {
            s.cfg = cfg;
            if s.was_focused
                && !focused_now
                && s.phase == SlideConfirmState::Idle
                && s.drag.is_none()
                && s.shown.value().abs() > 1e-4
            {
                s.move_to(0.0, SLIDE_BLUR_RETURN, ease::SWATCH);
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

            let shown = s.shown.tick(window);
            let grab = s.grab.tick(window);
            let (label, label_alpha, label_dy, swapping) =
                label_frame(s.swap.as_ref(), &s.label, at);
            if swapping {
                motion::request_frame(window);
            }
            let press = squash_at(s.press_at, at);
            if squash_running(s.press_at, at) {
                motion::request_frame(window);
            }
            let clamped = shown.clamp(0.0, 1.0);
            s.armed = s.phase == SlideConfirmState::Dragging && clamped >= s.cfg.threshold;

            let mut sweep_running = false;
            let (sweep_opacity, sweep_fraction) = if let Some(out) = s.sweep_out_at {
                let t = progress(out, SLIDE_SWEEP_OUT, at);
                sweep_running = t < 1.0;
                if !sweep_running {
                    s.sweep_at = None;
                    s.sweep_out_at = None;
                }
                (1.0 - gsap::POWER2_OUT.solve(t), 1.0)
            } else if let Some(start) = s.sweep_at {
                match s.sweep_tone {
                    SweepTone::Success => {
                        let t = progress(start, SLIDE_WIPE, at);
                        sweep_running = t < 1.0;
                        (1.0, ease::WIPE.solve(t))
                    }
                    SweepTone::Error => {
                        let t = progress(start, SLIDE_ERROR_FADE, at);
                        sweep_running = t < 1.0;
                        (gsap::POWER2_OUT.solve(t), 1.0)
                    }
                }
            } else {
                (0.0, 0.0)
            };
            if sweep_running {
                motion::request_frame(window);
            }

            let width = if s.width > 0.0 {
                s.width
            } else {
                SLIDE_MIN_WIDTH
            };
            SlideView {
                shown,
                grab,
                press_x: press.x,
                press_y: press.y,
                label,
                label_alpha,
                label_dy,
                sweep_opacity,
                sweep_fraction,
                sweep_tone: s.sweep_tone,
                width,
                armed: s.armed,
                phase: s.phase,
                sweep_at: s.sweep_at,
                burst_at: if s.phase == SlideConfirmState::Success {
                    s.sweep_at
                } else {
                    None
                },
            }
        });

        let phase = view.phase;
        let active_outcome = matches!(
            phase,
            SlideConfirmState::Loading | SlideConfirmState::Success | SlideConfirmState::Error
        );
        let clamped = view.shown.clamp(0.0, 1.0);
        let travel = slide_travel(view.width, height);
        let thumb_d = SLIDE_THUMB.min(height - 2.0 * SLIDE_INSET).max(0.0);
        let thumb_w = thumb_d * view.grab * view.press_x;
        let thumb_h = thumb_d * view.grab * view.press_y;
        let thumb_left = SLIDE_INSET + view.shown * travel + (thumb_d - thumb_w) / 2.0;
        let thumb_top = SLIDE_INSET + (thumb_d - thumb_h) / 2.0;
        let fill_w = fill_width(view.shown, view.width, height);
        let label_alpha = if active_outcome {
            1.0
        } else {
            view.label_alpha
        };
        let label_shift = if active_outcome {
            0.0
        } else {
            clamped * LABEL_DRIFT
        };
        let label_color = match phase {
            SlideConfirmState::Success => colors.on_success,
            SlideConfirmState::Error => colors.on_error_soft,
            _ => colors.label,
        };
        let label_pad_left = if active_outcome {
            3.0 * SLIDE_INSET
        } else {
            2.0 * SLIDE_INSET + thumb_d
        };
        let label_pad_right = if active_outcome {
            2.0 * SLIDE_INSET + thumb_d
        } else {
            3.0 * SLIDE_INSET
        };

        let (thumb_bg, thumb_fg) = match phase {
            SlideConfirmState::Success => (colors.on_success, colors.success),
            SlideConfirmState::Error => (colors.error, colors.on_error),
            _ => (colors.thumb, colors.icon),
        };

        let mut thumb = div()
            .id(thumb_id)
            .debug_selector({
                let selector = format!("{}-thumb", self.id);
                move || selector
            })
            .absolute()
            .left(px(thumb_left))
            .top(px(thumb_top))
            .w(px(thumb_w))
            .h(px(thumb_h))
            .rounded_full()
            .bg(thumb_bg)
            .flex()
            .items_center()
            .justify_center()
            .when(enabled && phase == SlideConfirmState::Idle, |d| {
                d.cursor(CursorStyle::OpenHand)
            })
            .when(phase == SlideConfirmState::Dragging, |d| {
                d.cursor(CursorStyle::ClosedHand)
            })
            .when(!enabled, |d| d.cursor(CursorStyle::OperationNotAllowed));

        match phase {
            SlideConfirmState::Success => thumb = thumb.child(check_icon(thumb_fg, view.sweep_at)),
            SlideConfirmState::Error => thumb = thumb.child(cross_icon(thumb_fg)),
            SlideConfirmState::Loading => thumb = thumb.child(spinner_icon(thumb_fg, window)),
            _ => {
                let shift = if phase == SlideConfirmState::Dragging {
                    clamped * ARROW_LEAN
                } else {
                    0.0
                };
                thumb = thumb.child(arrow_icon(thumb_fg, shift));
            }
        }

        if phase == SlideConfirmState::Dragging {
            thumb = thumb.shadow(vec![
                ring(colors.thumb, 5.0, 0.14),
                drop(colors.shadow, 4.0, 16.0, 0.34),
            ]);
        } else {
            let thumb_color = colors.thumb;
            let shadow_color = colors.shadow;
            thumb = thumb.shadow(vec![drop(shadow_color, 2.0, 10.0, 0.28)]);
            if enabled && phase == SlideConfirmState::Idle {
                thumb = thumb.hover(move |d| {
                    d.shadow(vec![
                        ring(thumb_color, 5.0, 0.14),
                        drop(shadow_color, 2.0, 10.0, 0.28),
                    ])
                });
            }
        }

        // The thumb is the drag source and grabs on pointer down (the track tap only leans it).
        if enabled {
            let st_thumb = state.clone();
            thumb = thumb
                .on_mouse_down(gpui::MouseButton::Left, move |e, window, cx| {
                    cx.stop_propagation();
                    let started = st_thumb.update(cx, |s, cx| {
                        if s.cfg.disabled
                            || !matches!(
                                s.phase,
                                SlideConfirmState::Idle | SlideConfirmState::Dragging
                            )
                        {
                            return false;
                        }
                        let width = if s.width > 0.0 {
                            s.width
                        } else {
                            SLIDE_MIN_WIDTH
                        };
                        let travel = slide_travel(width, height);
                        set_phase(s, SlideConfirmState::Dragging, cx);
                        s.drag = Some(DragStart {
                            start_x: f32::from(e.position.x),
                            start_p: s.current(),
                            span: travel,
                        });
                        s.grab.to(SLIDE_GRAB_SCALE, SLIDE_GRAB_IN, gsap::POWER2_OUT);
                        true
                    });
                    if started {
                        window.refresh();
                    }
                })
                .on_drag(ThumbDrag(self.id.clone()), |_, _, _, cx| {
                    cx.new(|_| SlideDragGhost)
                });
        }

        let fill_bg = if view.armed {
            colors.fill_armed
        } else {
            colors.fill
        };

        let mut root = div()
            .id(id.clone())
            .debug_selector({
                let selector = self.id.to_string();
                move || selector
            })
            .relative()
            .w_full()
            .min_w(px(SLIDE_MIN_WIDTH))
            .h(px(height))
            .rounded_full()
            .bg(colors.track)
            .font_family(theme.typography.ui_family)
            .text_size(px(SLIDE_LABEL_SIZE))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.label)
            .when(!enabled, |d| d.opacity(DISABLED_OPACITY))
            .when(enabled, |d| d.cursor(CursorStyle::PointingHand))
            // Measure the track width once per frame (absolute, behind everything).
            .child({
                let measure = state.clone();
                canvas(
                    move |bounds: Bounds<Pixels>, _, cx| {
                        measure.update(cx, |s, _| {
                            let w = f32::from(bounds.size.width);
                            if (s.width - w).abs() > 0.01 {
                                s.width = w;
                            }
                        });
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full()
            })
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(px(fill_w))
                    .rounded_full()
                    .bg(fill_bg),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(relative(view.sweep_fraction))
                    .rounded_full()
                    .bg(match view.sweep_tone {
                        SweepTone::Success => colors.success,
                        SweepTone::Error => colors.error_soft,
                    })
                    .opacity(view.sweep_opacity),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .pl(px(label_pad_left))
                    .pr(px(label_pad_right))
                    .overflow_hidden()
                    .text_color(label_color)
                    .child(
                        div()
                            .relative()
                            .left(px(label_shift))
                            .top(px(view.label_dy))
                            .opacity(label_alpha)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(view.label),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .top(px(SLIDE_INSET))
                    .right(px(SLIDE_INSET))
                    .size(px(thumb_d))
                    .child(if view.burst_at.is_some() && state.read(cx).cfg.burst {
                        Burst::new(colors.success)
                            .colors([colors.success, colors.label])
                            .count(SLIDE_BURST_COUNT)
                            .distance(px(SLIDE_BURST_DISTANCE))
                            .started(view.burst_at)
                            .into_any_element()
                    } else {
                        gpui::Empty.into_any_element()
                    }),
            )
            .child(thumb);

        let threshold = self.threshold;
        let confirm = self.on_confirm.clone();

        if enabled {
            let st_tap = state.clone();
            let st_tap_reset = state.clone();
            let st_up = state.clone();
            let st_up_out = state.clone();
            let st_move = state.clone();
            let confirm_up = confirm.clone();
            let confirm_out = confirm.clone();
            let drag_id = self.id.clone();

            root = root
                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                    if motion::reduced_motion() {
                        return;
                    }
                    let lean = st_tap.update(cx, |s, _| {
                        if s.phase == SlideConfirmState::Idle
                            && s.drag.is_none()
                            && !s.shown.is_running()
                        {
                            s.press_at = Some(motion::now());
                            s.move_to(0.1, LEAN, gsap::POWER2_OUT);
                            true
                        } else {
                            false
                        }
                    });
                    if lean {
                        window.refresh();
                        let st = st_tap_reset.clone();
                        cx.spawn(async move |cx| {
                            cx.background_executor()
                                .timer(LEAN + Duration::from_millis(10))
                                .await;
                            let _ = st.update(cx, |s, _| {
                                if s.phase == SlideConfirmState::Idle && s.drag.is_none() {
                                    s.move_to(0.0, SLIDE_ACROSS, ease::SWATCH);
                                }
                            });
                            let _ = cx.refresh();
                        })
                        .detach();
                    }
                })
                .on_mouse_up(gpui::MouseButton::Left, move |_, window, cx| {
                    release(&st_up, threshold, confirm_up.as_ref(), window, cx);
                })
                .on_mouse_up_out(gpui::MouseButton::Left, move |_, window, cx| {
                    release(&st_up_out, threshold, confirm_out.as_ref(), window, cx);
                })
                .on_drag_move::<ThumbDrag>(move |ev, window, cx| {
                    if ev.drag(cx).0 != drag_id {
                        return;
                    }
                    let x = f32::from(ev.event.position.x);
                    let changed = st_move.update(cx, |s, _| {
                        let Some(drag) = s.drag.as_ref() else {
                            return false;
                        };
                        let raw = drag.start_p * drag.span + (x - drag.start_x);
                        let p = rubber_at(raw, drag.span) / drag.span;
                        s.shown.set(p);
                        s.goal = p;
                        true
                    });
                    if changed {
                        window.refresh();
                    }
                });
        }

        // Keyboard on the focused control (`engine.ts:484-498`).
        if enabled {
            let st_key = state.clone();
            let confirm_key = self.on_confirm.clone();
            root = root.on_key_down(move |ev: &gpui::KeyDownEvent, window, cx| {
                let m = ev.keystroke.modifiers;
                if m.control || m.alt || m.platform || m.function {
                    return;
                }
                let key = ev.keystroke.key.as_str();
                if !matches!(
                    key,
                    "arrowright"
                        | "arrowup"
                        | "arrowleft"
                        | "arrowdown"
                        | "pageup"
                        | "pagedown"
                        | "home"
                        | "end"
                        | "enter"
                        | "space"
                        | "escape"
                ) {
                    return;
                }
                {
                    let s = st_key.read(cx);
                    if s.phase != SlideConfirmState::Idle || s.cfg.disabled {
                        if key != "escape" || s.shown.value().abs() > 0.0 {
                            cx.stop_propagation();
                        }
                        return;
                    }
                    if ev.is_held && (key == "enter" || key == "space") {
                        return;
                    }
                }
                cx.stop_propagation();
                let from = st_key.read(cx).current().clamp(0.0, 1.0);
                if key == "enter" || key == "space" || key == "end" {
                    run(&st_key, true, confirm_key.as_ref(), window, cx);
                    return;
                }
                if key == "home" || key == "escape" {
                    st_key.update(cx, |s, _| s.move_to(0.0, SLIDE_HOME, ease::SWATCH));
                    window.refresh();
                    return;
                }
                let delta = match key {
                    "pageup" => SLIDE_KEY_PAGE_VALUE,
                    "pagedown" => -SLIDE_KEY_PAGE_VALUE,
                    "arrowright" | "arrowup" => SLIDE_KEY_STEP_VALUE,
                    _ => -SLIDE_KEY_STEP_VALUE,
                };
                let next = slide_key_value(from, delta);
                if next >= 1.0 {
                    run(&st_key, true, confirm_key.as_ref(), window, cx);
                } else {
                    st_key.update(cx, |s, _| s.move_to(next, SLIDE_KEY_STEP, ease::SWATCH));
                    window.refresh();
                }
            });
        }

        let wired = focus::wire(root, focus, &id, height / 2.0, theme.focus_ring());
        let shaken = if matches!(view.phase, SlideConfirmState::Error) {
            state.read(cx).shake_at
        } else {
            None
        };
        crate::layout_probe::mark(
            motion::shake(wired, shaken, SLIDE_ERROR_SHAKE),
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

    use gpui::{Context, Render, TestAppContext, Window, div, px};

    use super::*;
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{bounds_of, open_window, press};

    #[test]
    fn constants_match_the_web_engine_and_css() {
        assert_eq!(SLIDE_HEIGHT, 60.0);
        assert_eq!(SLIDE_INSET, 6.0);
        assert_eq!(SLIDE_THUMB, 48.0);
        assert_eq!(SLIDE_MIN_WIDTH, 192.0);
        assert_eq!(SLIDE_DEFAULT_THRESHOLD, 0.9);
        assert_eq!(SLIDE_LABEL_SIZE, 15.0);
        assert_eq!(SLIDE_ICON_SIZE, 22.0);
        assert_eq!(SLIDE_BURST_COUNT, 9);
        assert_eq!(SLIDE_BURST_DISTANCE, 38.0);
        assert_eq!(SLIDE_ERROR_SHAKE, 6.0);
        assert_eq!(SLIDE_KEY_STEP_VALUE, 0.25);
        assert_eq!(SLIDE_KEY_PAGE_VALUE, 0.5);
        assert_eq!(SLIDE_SNAP, Duration::from_millis(320));
        assert_eq!(SLIDE_ACROSS, Duration::from_millis(600));
        assert_eq!(SLIDE_WIPE, Duration::from_millis(600));
        assert_eq!(SLIDE_ERROR_DURATION, Duration::from_millis(1800));
    }

    #[test]
    fn rubber_gives_before_the_start_and_past_the_end() {
        assert_eq!(rubber_at(0.0, 340.0), 0.0);
        assert_eq!(rubber_at(100.0, 340.0), 100.0);
        assert_eq!(rubber_at(340.0, 340.0), 340.0);
        let back = rubber_at(-50.0, 340.0);
        assert!(back < 0.0 && back > -14.0, "{back}");
        let over = rubber_at(400.0, 340.0);
        assert!(over > 340.0 && over < 346.0, "{over}");
        // Monotonic through the range.
        let mut last = f32::NEG_INFINITY;
        for i in -20..=420 {
            let v = rubber_at(i as f32, 340.0);
            assert!(v >= last - 1e-4, "{i}: {v} < {last}");
            last = v;
        }
    }

    #[test]
    fn travel_thumb_and_fill_geometry_follow_the_css() {
        assert_eq!(slide_travel(400.0, 60.0), 340.0);
        assert_eq!(thumb_left(0.0, 400.0, 60.0), 6.0);
        assert_eq!(thumb_left(1.0, 400.0, 60.0), 346.0);
        assert_eq!(fill_width(0.0, 400.0, 60.0), 60.0);
        assert_eq!(fill_width(1.0, 400.0, 60.0), 400.0);
        assert_eq!(fill_width(-1.0, 400.0, 60.0), 60.0);
        assert_eq!(fill_width(2.0, 400.0, 60.0), 400.0);
    }

    #[test]
    fn keyboard_steps_are_quarters_and_clamp() {
        assert_eq!(slide_key_value(0.0, 0.25), 0.25);
        assert_eq!(slide_key_value(0.25, 0.25), 0.5);
        assert_eq!(slide_key_value(0.5, 0.5), 1.0);
        assert_eq!(slide_key_value(0.0, -0.25), 0.0);
        assert_eq!(slide_key_value(0.6, 0.25), 0.75);
        assert_eq!(slide_key_value(0.1, 0.1), 0.25);
    }

    struct Host {
        theme: Theme,
        success: Rc<Cell<bool>>,
        disabled: bool,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let success = self.success.clone();
            div().size_full().p(px(24.0)).child(
                div().w(px(400.0)).child(
                    SlideConfirm::new("slide", &self.theme)
                        .disabled(self.disabled)
                        .on_state_change(move |state, _| {
                            if state == SlideConfirmState::Success {
                                success.set(true);
                            }
                        }),
                ),
            )
        }
    }

    fn host(disabled: bool) -> (Rc<Cell<bool>>, Host) {
        let success = Rc::new(Cell::new(false));
        (
            success.clone(),
            Host {
                theme: Theme::dark(),
                success,
                disabled,
            },
        )
    }

    fn bounds(cx: &mut crate::testing::VisualTestContext, id: &str) -> Bounds<Pixels> {
        bounds_of(cx, id).unwrap_or_else(|| panic!("missing `{id}`"))
    }

    #[gpui::test]
    fn mount_is_idle_with_a_48px_thumb_at_the_left_inset(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_success, view) = host(false);
        let (_view, vcx) = open_window(cx, |_, _| view);
        assert_idle(vcx);

        let track = bounds(vcx, "slide");
        assert!((f32::from(track.size.height) - SLIDE_HEIGHT).abs() < 0.01);
        let thumb = bounds(vcx, "slide-thumb");
        assert!((f32::from(thumb.size.width) - SLIDE_THUMB).abs() < 0.5);
        assert!(
            (f32::from(thumb.origin.x - track.origin.x) - SLIDE_INSET).abs() < 0.5,
            "{thumb:?} in {track:?}"
        );
    }

    #[gpui::test]
    fn end_confirms_and_the_thumb_travels_to_the_end(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (success, view) = host(false);
        let (_view, vcx) = open_window(cx, |_, _| view);
        assert_idle(vcx);

        press(vcx, "tab end");
        assert!(success.get(), "End confirms");
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "the thumb travels and the wipe runs");

        settle(vcx);
        assert_idle(vcx);

        let track = bounds(vcx, "slide");
        let thumb = bounds(vcx, "slide-thumb");
        let right_gap = f32::from(track.right() - thumb.right());
        assert!(
            (right_gap - SLIDE_INSET).abs() < 0.75,
            "right gap {right_gap}"
        );
    }

    #[gpui::test]
    fn dragging_past_the_threshold_confirms(cx: &mut TestAppContext) {
        use gpui::{Modifiers, MouseButton, point, px};

        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (success, view) = host(false);
        let (_view, vcx) = open_window(cx, |_, _| view);
        assert_idle(vcx);

        let track = bounds(vcx, "slide");
        let thumb = bounds(vcx, "slide-thumb");
        let start = thumb.center();
        let end_x = track.right() - px(10.0);
        vcx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        vcx.run_until_parked();
        vcx.simulate_mouse_move(
            start + point(px(20.0), px(0.0)),
            Some(MouseButton::Left),
            Modifiers::none(),
        );
        vcx.run_until_parked();
        vcx.simulate_mouse_move(
            point(end_x, start.y),
            Some(MouseButton::Left),
            Modifiers::none(),
        );
        vcx.run_until_parked();
        render_frame(vcx);
        let moved = bounds(vcx, "slide-thumb");
        assert!(
            f32::from(moved.origin.x - track.origin.x) > 200.0,
            "the thumb follows the drag: {moved:?}"
        );
        vcx.simulate_mouse_up(point(end_x, start.y), MouseButton::Left, Modifiers::none());
        vcx.run_until_parked();
        assert!(success.get(), "releasing past 0.9 confirms");
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn releasing_before_the_threshold_returns(cx: &mut TestAppContext) {
        use gpui::{Modifiers, MouseButton, point, px};

        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (success, view) = host(false);
        let (_view, vcx) = open_window(cx, |_, _| view);

        let thumb = bounds(vcx, "slide-thumb");
        let start = thumb.center();
        vcx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        vcx.run_until_parked();
        vcx.simulate_mouse_move(
            start + point(px(40.0), px(0.0)),
            Some(MouseButton::Left),
            Modifiers::none(),
        );
        vcx.run_until_parked();
        let at = start + point(px(40.0), px(0.0));
        vcx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        vcx.run_until_parked();
        assert!(!success.get(), "a short drag does not confirm");
        settle(vcx);
        assert_idle(vcx);
        let thumb = bounds(vcx, "slide-thumb");
        assert!(
            (f32::from(thumb.origin.x - bounds(vcx, "slide").origin.x) - SLIDE_INSET).abs() < 0.5
        );
    }

    #[gpui::test]
    fn enter_confirms_and_updates_state(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (success, view) = host(false);
        let (_view, vcx) = open_window(cx, |_, _| view);
        press(vcx, "tab enter");
        assert!(success.get());
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn arrows_do_not_confirm(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (success, view) = host(false);
        let (_view, vcx) = open_window(cx, |_, _| view);
        press(vcx, "tab");
        for _ in 0..3 {
            press(vcx, "arrowright");
        }
        assert!(
            !success.get(),
            "three arrows reach 0.75, below the 0.9 threshold"
        );
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn disabled_ignores_keyboard(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (success, view) = host(true);
        let (_view, vcx) = open_window(cx, |_, _| view);
        assert_idle(vcx);
        press(vcx, "tab end");
        assert!(!success.get());
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_is_idle_and_still_confirms(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (success, view) = host(false);
        let (_view, vcx) = open_window(cx, |_, _| view);
        assert_idle(vcx);
        press(vcx, "tab end");
        assert!(success.get());
        advance(Duration::from_millis(50));
        render_frame(vcx);
        assert_idle(vcx);
    }
}
