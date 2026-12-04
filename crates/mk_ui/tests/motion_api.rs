//! The public motion API, item by item. Every name is imported from outside the crate, so a
//! removed or renamed item fails to compile here. The glob-free `pub use` list of
//! `mk_ui::motion` is the source of truth; keep both in sync when the API changes on purpose.
//!
//! What must not be reachable (the shared helpers) is covered by the `compile_fail` doctests of
//! the `motion` module.
#![allow(unused_imports)]

// Core (lote 1a).
use mk_ui::motion::{
    CubicBezier, DISABLED_OPACITY, Ease, FOCUS_LAYER, HOVER_LAYER, Interaction, Lerp, LinearEase,
    MotionPreference, PRESS_LAYER, Power, PowerDir, Spring, SpringValue, Stagger, Tween, clamped,
    duration, ease, elevation, frames_requested, gsap, lerp, motion_preference, note_frame_request,
    now, progress, reduced_motion, refresh_system_motion, request_frame, set_motion_preference,
    set_reduced_motion, spring, stagger, state_layer, system_prefers_reduced,
};
// Element primitives (lote 1b).
use mk_ui::motion::{
    COLLAPSE_DURATION, EXIT_DURATION, Enter, Exit, PRESS_DOWN, PRESS_SQUASH_X, PRESS_SQUASH_Y,
    PRESS_TOTAL, PRESS_UP, Pose, RING_PULSE_DURATION, RING_PULSE_WIDTH, SHAKE_AMPLITUDE,
    SHAKE_DURATION, SHAKE_FIELD_AMPLITUDE, SHAKE_FIELD_DURATION, Squash, collapse,
    collapse_amount_at, collapse_done, collapse_done_at, collapse_height_at, enter, enter_pose,
    enter_sized, enter_with, exit, exit_done, exit_done_at, exit_pose, press_squash, ring_pulse,
    ring_pulse_width_at, shake, shake_offset_at, shake_with, squash_at, squash_running,
};
// Numbers and text (lote 1c).
use mk_ui::motion::{
    NumberFormat, RollAlign, RollCell, RollDirection, RollFrame, RollingText, TweenNumber,
    roll_diff,
};
// Indicator and morph (lote 1d).
use mk_ui::motion::{
    FALLBACK_SCALE, IndicatorMotion, Morph, MorphFrame, SlideIndicator, morph_rect,
};
// Canvas (lote 1e).
use mk_ui::motion::{
    Burst, BurstDot, BurstRing, Confetti, ConfettiPiece, DrawMode, DrawPath, PathPoint,
    polyline_length, trim_polyline,
};
// Activity loops (lote 5).
use mk_ui::motion::{loop_frame, loop_phase, loop_phase_at};
// The main items are also at the crate root.
use mk_ui::{
    Burst as RootBurst, Confetti as RootConfetti, DrawPath as RootDrawPath, Enter as RootEnter,
    Exit as RootExit, IndicatorMotion as RootIndicatorMotion, Morph as RootMorph,
    NumberFormat as RootNumberFormat, RollingText as RootRollingText,
    SlideIndicator as RootSlideIndicator, SpringValue as RootSpringValue, Stagger as RootStagger,
    Tween as RootTween, TweenNumber as RootTweenNumber, collapse as root_collapse,
    enter as root_enter, exit as root_exit, press_squash as root_press_squash,
    ring_pulse as root_ring_pulse, shake as root_shake,
};

#[test]
fn the_public_motion_api_resolves_and_keeps_its_web_numbers() {
    // Spot checks of constants that mirror the web kit, so a silent retune is noticed.
    assert_eq!(PRESS_TOTAL, PRESS_DOWN + PRESS_UP);
    assert_eq!(COLLAPSE_DURATION.as_millis(), 250);
    assert_eq!(duration::BASE.as_millis(), 450);
    assert_eq!(SHAKE_DURATION.as_millis(), 500);
    assert_eq!(RING_PULSE_DURATION.as_millis(), 1000);
    const { assert!(PRESS_SQUASH_X < 1.0 && PRESS_SQUASH_Y < PRESS_SQUASH_X) };
    // The root re-exports are the same items, not look-alikes.
    let _: RootTween<f32> = Tween::new(0.0);
    let _ = RootStagger::MENU == Stagger::MENU;
}
