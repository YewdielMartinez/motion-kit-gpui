//! The motion layer of `mk_ui`: interruptible values, springs, staggering, the Material state
//! layer, elevation, the reduced-motion switch and the frame accounting behind the "0 frames at
//! rest" promise. Design: `docs/teoria-de-diseno.md` §8 (§8.6 for this module).
//!
//! # Building blocks
//!
//! | Item | What it is |
//! |---|---|
//! | [`Tween`] | An eased value `from -> to` over a duration. Retargets from the value painted now (no jump). |
//! | [`SpringValue`] | A physical spring with velocity: retargeting keeps the inertia; it settles and stops. |
//! | [`Lerp`] | Interpolation for `f32`, [`Pixels`](gpui::Pixels), `Point`, `Size`, `Bounds`, `Rgba`, `Hsla`. |
//! | [`stagger`] / [`Stagger`] | Per-item progress inside **one** container animation (the web `TIMING` presets). |
//! | [`FlowIn`] / [`flow_in`] | The web `flowInMenu` / `flowInForm` / `flowInPalette` entrances as reusable pose presets. |
//! | [`HoverIntent`] | Open / close delay hysteresis for tooltips, hover cards and previews. |
//! | [`elastic_out`] / [`back_out`] | GSAP 3's exact `elastic.out` and `back.out` curves (`core/gsap.ts`). |
//! | [`state_layer`] / [`Interaction`] / [`DISABLED_OPACITY`] | Material state layer (hover 8 %, focus / press 10 %), disabled at 0.38. |
//! | [`elevation`] | `shadow(theme)` / `shadow_soft(theme)`: the web `--mk-shadow*` layers as `BoxShadow`s. |
//! | [`duration`] | The web scale for control state transitions: 250 / 450 / 700 ms. |
//! | [`reduced_motion`] & co. | The single reduced-motion switch: Windows' "Show animations" ([`system_prefers_reduced`]) plus an app override ([`set_motion_preference`]). |
//! | [`now`] / [`request_frame`] / [`progress`] | The clock (virtual in tests), the counted frame request and the reduced-aware `0..=1` progress. |
//! | [`testing`] (feature `test-support`) | [`FrameProbe`](testing::FrameProbe), `assert_idle`, a frozen clock, a per-thread reduced-motion override. |
//!
//! ```
//! use std::time::Duration;
//! use mk_ui::motion::{Tween, duration, ease};
//!
//! // An entity field: the switch thumb's x offset.
//! let mut thumb = Tween::new(0.0_f32);
//! thumb.to(16.0, duration::BASE, ease::SWATCH); // starts from wherever it is painted now
//! // In `render`: `let x = thumb.tick(window);` paints `x` and asks for the next frame only while
//! // it runs; once settled it asks for nothing (0 % CPU at rest).
//! # let _ = thumb.target();
//! ```
//!
//! # Rules every primitive follows
//!
//! 1. **Animate only while something is active.** Frames are asked with [`request_frame`] (or
//!    through [`Tween::tick`] / [`SpringValue::tick`], which call it), never with a bare
//!    `window.request_animation_frame()`: the call is counted, and [`testing::assert_idle`] uses the
//!    count to prove that a settled view asks for nothing. gpui's `with_animation` is fine for
//!    one-shot animations that end on their own (it stops asking when done); never `.repeat()` at rest.
//! 2. **Time comes from [`now`]**, never `Instant::now()`: tests freeze and advance it
//!    ([`testing::freeze_clock`], [`testing::advance`]).
//! 3. **Reduced motion is consulted in one place:** [`reduced_motion`] (or [`progress`], which
//!    already returns `1.0` under it). Under reduced motion the final state shows at once, callbacks
//!    still fire, colour / opacity fades of up to [`duration::REDUCED_FADE`] may stay, and particles,
//!    bounces and displacement are skipped.
//! 4. **Nothing blocks the control:** the model changes and callbacks fire immediately; the
//!    animation only decorates the change.
//! 5. **One animation per container**, the items derive their own progress with [`stagger`].
//!
//! # Element and canvas primitives (lotes 1b-1e)
//!
//! | Item | What it is |
//! |---|---|
//! | [`press_squash`] | The web `press()`: squash to .95 x .90 in 100 ms, spring back in 500 ms (a size change, so it takes the control's `size`). |
//! | [`shake`] / [`shake_with`] | The error shake (`x: [0, -4, 4, -4, 0]`, 500 ms; fields use [`SHAKE_FIELD_AMPLITUDE`]). |
//! | [`ring_pulse`] | The focus / success ring pulse (a growing and fading outline, 1 s). |
//! | [`enter`] / [`enter_sized`] / [`enter_with`] + [`Enter`] | Entrance (`Rise`, `Pop`, `Soft`) staggered by item index. |
//! | [`exit`] + [`Exit`] | Exit (`Up`, `Left`, `Down`); [`exit_done`] says when to remove the item. |
//! | [`collapse`] | Height fold in 250 ms (`power2.in`); [`collapse_done`] says when to remove the item. |
//! | [`RollingText`] / [`RollAlign`] / [`RollDirection`] | Digits that roll only where they changed (`rollDigits`) and the slot-text variant. |
//! | [`TweenNumber`] / [`NumberFormat`] | A counter that counts to its target (`countTo`) with locale-aware formatting. |
//! | [`SlideIndicator`] / [`IndicatorMotion`] | The sliding selection pill of segmented controls and tabs (`IndicatorMotion::SIGNATURE` tween, the web default, or `DOCK_PILL` spring). |
//! | [`Morph`] / [`morph_rect`] | A surface that grows from its trigger's rectangle (popover, dialog). |
//! | [`Burst`] | Radial dots + ring (like, check, copy). |
//! | [`DrawPath`] / [`DrawMode`] | A path that draws itself (check marks, lines, branches). |
//! | [`Confetti`] | Falling pieces for celebrations. |
//! | [`loop_phase`] / [`loop_frame`] | The shared epoch of activity loops (spinner, skeleton, indeterminate progress): the one exception to "0 frames at rest", running only while painted. |
//!
//! The pure parts (`*_at`, `*_pose`, `roll_diff`, ...) take the instant explicitly so they can be
//! tested without a window.
//!
//! The helpers the primitives share (GSAP easings by name, the frame driver, the scaled box) are
//! private (`internal`): they are not importable from outside this module.
//!
//! ```compile_fail
//! use mk_ui::motion::power2_out; // internal helper: not public API
//! ```
//!
//! ```compile_fail
//! use mk_ui::motion::run_progress; // internal helper: not public API
//! ```
//!
//! ```compile_fail
//! use mk_ui::motion::keyframes; // internal helper: not public API
//! ```
//!
//! # Writing a new primitive
//!
//! - **Time-boxed effect started by an event** (press, shake, ring, collapse, burst): store
//!   `Option<Instant>` from [`now`] in the caller's state, compute `t = progress(start, dur, now())`,
//!   map it with the curve (`ease.solve(t)`, which may overshoot) and call [`request_frame`] while
//!   `t < 1.0`.
//! - **Interruptible state value** (indicator rect, thumb, counter): a [`Tween<T>`] (`T: Lerp`) or a
//!   [`SpringValue`] per channel.
//! - **Lists / entrances**: [`Stagger`] presets (`Stagger::MENU`, `FLOW`...) over one start instant.
//! - **Tests**: [`testing::FrameProbe`] / [`testing::assert_idle`] for "0 frames at rest",
//!   [`testing::reduced_motion_override`] for the reduced path (per thread, no races between tests),
//!   [`testing::freeze_clock`] + [`testing::advance`] to step time.

use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use gpui::Window;
pub use mk_theme::motion::{
    CubicBezier, Ease, LinearEase, Power, PowerDir, Spring, ease, gsap, spring,
};

mod internal;
mod lerp;
mod spring_value;
mod stagger;
mod state;
mod tween;

pub use lerp::{Lerp, lerp};
pub use spring_value::SpringValue;
pub use stagger::{Stagger, stagger};
pub use state::{
    DISABLED_OPACITY, FOCUS_LAYER, HOVER_LAYER, Interaction, PRESS_LAYER, elevation, state_layer,
};
pub use tween::Tween;

// Lote 9 primitives: the web `flowIn` entrances, the exact GSAP curves and the hover-intent timing.
mod flow_in;
mod gsap_curves;
mod hover_intent;

pub use flow_in::{FlowIn, flow_in};
pub use gsap_curves::{
    BACK_DEFAULT_OVERSHOOT, BackOut, ELASTIC_WEB, ElasticOut, back_out, elastic_out,
};
pub use hover_intent::HoverIntent;

// Lotes 1b-1e: one file each, re-exported item by item so the public API is exactly this list
// (the helpers they share live in the private `internal` module).
mod burst;
mod chips;
mod collapse;
mod confetti;
mod draw_path;
mod enter_exit;
mod indicator;
mod loop_phase;
mod morph;
mod press;
mod reflow;
mod reflow_list;
mod ring;
mod rolling_text;
mod row_enter;
mod shake;

pub use burst::{Burst, BurstDot, BurstRing};
pub use chips::{
    CHIP_ENTER_DURATION, CHIP_ENTER_SCALE, CHIP_EXIT_DURATION, CHIP_EXIT_SCALE, CHIP_STAGGER,
    ChipExitPose, ChipMotion, chip_exit_pose_at,
};
pub use collapse::{
    COLLAPSE_DURATION, collapse, collapse_amount_at, collapse_done, collapse_done_at,
    collapse_height_at,
};
pub use confetti::{Confetti, ConfettiPiece};
pub use draw_path::{DrawMode, DrawPath, PathPoint, polyline_length, trim_polyline};
pub use enter_exit::{
    EXIT_DURATION, Enter, Exit, Pose, enter, enter_pose, enter_sized, enter_with, exit, exit_done,
    exit_done_at, exit_pose,
};
pub use indicator::{IndicatorMotion, SlideIndicator};
pub use loop_phase::{loop_frame, loop_phase, loop_phase_at};
pub use morph::{
    DIALOG_CLOSE_DURATION, DIALOG_OPEN_DURATION, FALLBACK_SCALE, MENU_CLOSE_DURATION,
    MENU_OPEN_DURATION, Morph, MorphFrame, MorphSurfaceFrame, SURFACE_COLOR_DURATION, morph_rect,
};
pub use press::{
    PRESS_DOWN, PRESS_SQUASH_X, PRESS_SQUASH_Y, PRESS_TOTAL, PRESS_UP, Squash, press_squash,
    squash_at, squash_running,
};
pub use reflow::{
    REFLOW_DURATION, REFLOW_EASE, REFLOW_ENTER_FACTOR, REFLOW_ENTER_SCALE, ReflowContainer,
    ReflowEnter, ReflowItem, ReflowState, reflow_container, reflow_item,
};
pub use reflow_list::{REFLOW_EXIT_DURATION, ReflowList, reflow_exit_opacity};
pub use ring::{RING_PULSE_DURATION, RING_PULSE_WIDTH, ring_pulse, ring_pulse_width_at};
pub use rolling_text::{
    NumberFormat, RollAlign, RollCell, RollDirection, RollFrame, RollingText, TweenNumber,
    roll_diff,
};
pub(crate) use row_enter::RowEnter;
pub use shake::{
    SHAKE_AMPLITUDE, SHAKE_DURATION, SHAKE_FIELD_AMPLITUDE, SHAKE_FIELD_DURATION, shake,
    shake_offset_at, shake_with,
};

#[cfg(any(test, feature = "test-support"))]
pub mod testing;
#[cfg(test)]
mod tests;

/// Durations of the motion layer: the web kit's scale (`--mk-dur-*`), which the control state
/// transitions use (user decision 2026-11-30; `SWATCH` needs ~450 ms for its overshoot to read).
/// The shorter desktop values (120 / 200 / 320 ms) stay in [`mk_theme::motion::duration`] for
/// hover delays, tooltips and plain fades.
pub mod duration {
    use std::time::Duration;

    /// 250 ms: collapses, quick closes, icon swaps (`--mk-dur-fast`).
    pub const FAST: Duration = mk_theme::motion::duration::web::FAST;
    /// 450 ms: indicators, switches, checks, numbers, dialogs (`--mk-dur`). The default.
    pub const BASE: Duration = mk_theme::motion::duration::web::BASE;
    /// 700 ms: reveals and sheets (`--mk-dur-slow`).
    pub const SLOW: Duration = mk_theme::motion::duration::web::SLOW;
    /// 1.346 s: what the `PRESS` spring takes to settle (`--mk-dur-press`).
    pub const PRESS: Duration = mk_theme::motion::duration::web::PRESS;
    /// 0.779 s: what the `SUCCESS` spring takes to settle (`--mk-dur-success`).
    pub const SUCCESS: Duration = mk_theme::motion::duration::web::SUCCESS;
    /// Longest opacity / colour fade still allowed under reduced motion.
    pub const REDUCED_FADE: Duration = Duration::from_millis(150);
}

// ---------------------------------------------------------------------------------------------
// Reduced motion

/// Where [`reduced_motion`] gets its answer from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MotionPreference {
    /// Follow the operating system ([`system_prefers_reduced`]). The default.
    #[default]
    System,
    /// Always reduce (the app's "reduce motion" setting is on).
    Reduce,
    /// Always animate, whatever the system says.
    Full,
}

const PREF_SYSTEM: u8 = 0;
const PREF_REDUCE: u8 = 1;
const PREF_FULL: u8 = 2;
static PREFERENCE: AtomicU8 = AtomicU8::new(PREF_SYSTEM);

const SYS_UNKNOWN: u8 = 0;
const SYS_FULL: u8 = 1;
const SYS_REDUCED: u8 = 2;
static SYSTEM: AtomicU8 = AtomicU8::new(SYS_UNKNOWN);

/// Sets where the reduced-motion answer comes from (call it from the settings layer).
pub fn set_motion_preference(preference: MotionPreference) {
    let v = match preference {
        MotionPreference::System => PREF_SYSTEM,
        MotionPreference::Reduce => PREF_REDUCE,
        MotionPreference::Full => PREF_FULL,
    };
    PREFERENCE.store(v, Ordering::Relaxed);
}

/// The current [`MotionPreference`].
pub fn motion_preference() -> MotionPreference {
    match PREFERENCE.load(Ordering::Relaxed) {
        PREF_REDUCE => MotionPreference::Reduce,
        PREF_FULL => MotionPreference::Full,
        _ => MotionPreference::System,
    }
}

/// Turns the app's "reduce motion" override on or off: `true` is [`MotionPreference::Reduce`],
/// `false` is [`MotionPreference::Full`] (the system setting is then ignored; use
/// [`set_motion_preference`]`(MotionPreference::System)` to follow it again).
pub fn set_reduced_motion(reduced: bool) {
    set_motion_preference(if reduced {
        MotionPreference::Reduce
    } else {
        MotionPreference::Full
    });
}

/// Whether components must skip animation: the per-thread test override
/// ([`testing::reduced_motion_override`]), else the app preference, else the system setting.
pub fn reduced_motion() -> bool {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(forced) = testing::forced_reduced_motion() {
        return forced;
    }
    match motion_preference() {
        MotionPreference::Reduce => true,
        MotionPreference::Full => false,
        MotionPreference::System => system_prefers_reduced(),
    }
}

/// Whether the system asks for reduced motion. On Windows that is "Show animations in Windows"
/// turned off (`SPI_GETCLIENTAREAANIMATION`); elsewhere `false`. Read once and cached; call
/// [`refresh_system_motion`] when the system settings may have changed (window activation,
/// `WM_SETTINGCHANGE`).
pub fn system_prefers_reduced() -> bool {
    match SYSTEM.load(Ordering::Relaxed) {
        SYS_FULL => false,
        SYS_REDUCED => true,
        _ => refresh_system_motion(),
    }
}

/// Reads the system setting again (see [`system_prefers_reduced`]) and returns it.
pub fn refresh_system_motion() -> bool {
    let reduced = read_system_reduced();
    SYSTEM.store(
        if reduced { SYS_REDUCED } else { SYS_FULL },
        Ordering::Relaxed,
    );
    reduced
}

#[cfg(windows)]
fn read_system_reduced() -> bool {
    use std::ffi::c_void;

    const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(
            ui_action: u32,
            ui_param: u32,
            pv_param: *mut c_void,
            f_win_ini: u32,
        ) -> i32;
    }

    let mut enabled: i32 = 1;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL (i32) to `pv_param`, which points to a
    // live, aligned i32 for the whole call.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&raw mut enabled).cast::<c_void>(),
            0,
        )
    };
    ok != 0 && enabled == 0
}

#[cfg(not(windows))]
fn read_system_reduced() -> bool {
    false
}

// ---------------------------------------------------------------------------------------------
// Clock and frames

/// The motion clock: `Instant::now()`, or the frozen test clock ([`testing::freeze_clock`]).
pub fn now() -> Instant {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(t) = testing::frozen_now() {
        return t;
    }
    Instant::now()
}

thread_local! {
    static FRAMES_REQUESTED: Cell<u64> = const { Cell::new(0) };
}

/// Asks gpui for the next frame (`window.request_animation_frame()`, which re-renders the current
/// view) and counts the request. Every animation of the kit asks for frames through here.
pub fn request_frame(window: &Window) {
    note_frame_request();
    window.request_animation_frame();
}

/// Counts a frame request made some other way (for example a `cx.notify()` scheduled on the next
/// frame) so [`testing::FrameProbe`] sees it.
pub fn note_frame_request() {
    FRAMES_REQUESTED.with(|c| c.set(c.get().wrapping_add(1)));
}

/// Frames requested so far on this thread (gpui renders on one thread; each test has its own).
pub fn frames_requested() -> u64 {
    FRAMES_REQUESTED.with(Cell::get)
}

/// Linear progress `0..=1` of an effect that started at `start` and lasts `dur`, at `now`. `1.0`
/// under reduced motion or for a zero duration. Map it with a curve (`ease.solve(t)`).
///
/// ```
/// use std::time::Duration;
/// use mk_ui::motion::progress;
/// let start = std::time::Instant::now();
/// let t = progress(start, Duration::from_millis(400), start + Duration::from_millis(100));
/// assert!(t == 0.25 || mk_ui::reduced_motion());
/// ```
pub fn progress(start: Instant, dur: Duration, now: Instant) -> f32 {
    if reduced_motion() || dur.is_zero() {
        return 1.0;
    }
    let elapsed = now.saturating_duration_since(start).as_secs_f32();
    (elapsed / dur.as_secs_f32()).clamp(0.0, 1.0)
}

/// Easing for gpui animations. gpui asserts that the eased delta stays in `0..=1`, so the
/// overshooting curves (`POP`, `CLICK`) are clamped here.
pub fn clamped(curve: CubicBezier) -> impl Fn(f32) -> f32 + Clone + 'static {
    move |t| curve.solve(t).clamp(0.0, 1.0)
}
