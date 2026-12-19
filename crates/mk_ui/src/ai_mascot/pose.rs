//! The pose engine of `AiMascot`: every number of the character is a damped spring, and a change
//! of state or voice merely retargets it, so nothing ever waits for anything (`ai-mascot/README.md:5`,
//! `jelly/engine.ts` and `blob/engine.ts`).
//!
//! Ported verbatim from the web (constants and formulas):
//!
//! - **Springs** (`jelly.ts:130-167`, `blob.ts:126-160`): stiffness / damping per part, integrated
//!   with the same semi-implicit Euler (`v += (k·(aim - pose) - c·v)·h; pose += v·h`), at the web's
//!   step caps (`jelly.ts:1027`, `blob.ts:724`).
//! - **The look of a mood** (`jelly.ts:80-126`, `blob.ts:80-122`): every field of the target pose.
//! - **The jelly's outline** (`jelly.ts:178-238,570-585`): a 32-point ring where each point is
//!   pulled to its rest radius and to its two neighbours, and the mean is subtracted after every
//!   step so a dent in one place swells another (the volume is kept).
//! - **Physics** (`jelly.ts:965-1024`, `blob.ts:690-721`): the hop (`JUMP 190`, `GRAVITY 1100`),
//!   the wind-up, the melt (a critically damped spring `k 72`) and the face lagging the body.
//! - **The drawing** (`jelly.ts:635-873`, `blob.ts:490-622`): the body matrix, the Catmull-Rom
//!   outline, the "lens" eyes/mouth, the light that drifts, the core, the motes, the rings of
//!   sound, the sparkles, the z's.
//!
//! The only intentional deviations are rendering approximations (documented in [`super::paint`])
//! and the pointer: the web binds the window pointer, the desktop component knows the pointer only
//! while it is over the mascot (see [`Anim::pointer`]).

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::paint::{Brow, Cubic, Dot, EllipseStroke, PointF, Radial, Scene};
use super::palette::Tone;
use super::{AiMascotCharacter, AiMascotState};

// ── The web's spring constants (`jelly.ts:130-167`, `blob.ts:126-160`) ─────────────────────────
/// `JELLY` (jelly): the body's stretch spring (`jelly.ts:131`).
pub const AI_MASCOT_JELLY_SPRING: (f32, f32) = (230.0, 12.0);
/// `BODY` (jelly): swell, lean, crown and flare (`jelly.ts:132`).
pub const AI_MASCOT_JELLY_BODY_SPRING: (f32, f32) = (160.0, 14.0);
/// `FACE` (jelly): the eyes and the face's own springs (`jelly.ts:133`).
pub const AI_MASCOT_JELLY_FACE_SPRING: (f32, f32) = (420.0, 34.0);
/// `LIPS` (jelly): the mouth opens fast (`jelly.ts:134`).
pub const AI_MASCOT_JELLY_LIPS_SPRING: (f32, f32) = (520.0, 42.0);
/// `EYES` (jelly): the gaze (`jelly.ts:135`).
pub const AI_MASCOT_JELLY_EYES_SPRING: (f32, f32) = (210.0, 25.0);
/// `LIGHT` (jelly): the core, the flow, the motes, the rings, the shine (`jelly.ts:136`).
pub const AI_MASCOT_JELLY_LIGHT_SPRING: (f32, f32) = (60.0, 14.0);

/// `JELLY` (blob): the body's stretch spring (`blob.ts:127`).
pub const AI_MASCOT_BLOB_JELLY_SPRING: (f32, f32) = (260.0, 17.0);
/// `BODY` (blob) (`blob.ts:128`).
pub const AI_MASCOT_BLOB_BODY_SPRING: (f32, f32) = (170.0, 16.0);
/// `EARS` (blob): the floppy ears (`blob.ts:129`).
pub const AI_MASCOT_BLOB_EARS_SPRING: (f32, f32) = (130.0, 9.0);
/// `FACE` (blob) (`blob.ts:130`).
pub const AI_MASCOT_BLOB_FACE_SPRING: (f32, f32) = (420.0, 34.0);
/// `LIPS` (blob) (`blob.ts:131`).
pub const AI_MASCOT_BLOB_LIPS_SPRING: (f32, f32) = (520.0, 42.0);
/// `EYES` (blob) (`blob.ts:132`).
pub const AI_MASCOT_BLOB_EYES_SPRING: (f32, f32) = (210.0, 25.0);
/// `LIGHT` (blob) (`blob.ts:133`).
pub const AI_MASCOT_BLOB_LIGHT_SPRING: (f32, f32) = (64.0, 15.0);

/// `JUMP` in view units per second (`jelly.ts:194`, `blob.ts:180`).
pub const AI_MASCOT_JUMP: f32 = 190.0;
/// `GRAVITY` in view units per second squared (`jelly.ts:195`, `blob.ts:181`).
pub const AI_MASCOT_GRAVITY: f32 = 1100.0;
/// Jelly wind-up before the hop (`jelly.ts:196`).
pub const AI_MASCOT_WINDUP: f32 = 0.1;
/// Blob wind-up before the hop (`blob.ts:182`).
pub const AI_MASCOT_BLOB_WINDUP: f32 = 0.09;
/// The melt spring's stiffness (`MELT_K`, `jelly.ts:198`).
pub const AI_MASCOT_MELT_K: f32 = 72.0;
/// The melt spring's damping: critical (`MELT_C = 2·sqrt(72)`, `jelly.ts:199`).
pub const AI_MASCOT_MELT_C: f32 = 16.970_562;

/// The jelly's ring: points, stiffness, damping, neighbour coupling and displacement clamp
/// (`jelly.ts:178-184`).
pub const AI_MASCOT_RING_POINTS: usize = 32;
pub const AI_MASCOT_RING_K: f32 = 300.0;
pub const AI_MASCOT_RING_C: f32 = 3.4;
pub const AI_MASCOT_RING_S: f32 = 900.0;
pub const AI_MASCOT_RING_LIMIT: f32 = 11.0;

/// The typing dots: radius, gap, centre, arc, hop and rate (`jelly.ts:186-191`, `blob.ts:172-177`).
pub const AI_MASCOT_DOT_R: f32 = 11.5;
pub const AI_MASCOT_BLOB_DOT_R: f32 = 12.0;
pub const AI_MASCOT_DOT_GAP: f32 = 30.0;
pub const AI_MASCOT_BLOB_DOT_GAP: f32 = 31.0;
pub const AI_MASCOT_DOT_Y: f32 = 70.0;
pub const AI_MASCOT_BLOB_DOT_Y: f32 = 66.0;
pub const AI_MASCOT_DOT_ARC: f32 = 6.0;
pub const AI_MASCOT_DOT_HOP: f32 = 15.0;
pub const AI_MASCOT_DOT_RATE: f32 = 1.15;

/// Motes, sparkle particles and sound rings (`jelly.ts:201-203`).
pub const AI_MASCOT_MOTES: usize = 8;
pub const AI_MASCOT_SPARKS: usize = 8;
pub const AI_MASCOT_RINGS: usize = 3;

// ── Pose fields ───────────────────────────────────────────────────────────────────────────────
pub(crate) mod key {
    pub const STRETCH: usize = 0;
    pub const SWELL: usize = 1;
    pub const LEAN: usize = 2;
    pub const CROWN: usize = 3;
    pub const FLARE: usize = 4;
    pub const EAR_UP: usize = 5;
    pub const EAR_OUT: usize = 6;
    pub const EYE_W: usize = 7;
    pub const EYE_TOP: usize = 8;
    pub const EYE_BOT: usize = 9;
    pub const EYE_TILT: usize = 10;
    pub const EYE_Y: usize = 11;
    pub const MOUTH_W: usize = 12;
    pub const MOUTH_TOP: usize = 13;
    pub const MOUTH_BOT: usize = 14;
    pub const MOUTH_X: usize = 15;
    pub const CHEEK: usize = 16;
    pub const BROW: usize = 17;
    pub const GAZE_X: usize = 18;
    pub const GAZE_Y: usize = 19;
    pub const CORE: usize = 20;
    pub const FLOW: usize = 21;
    pub const SWIRL: usize = 22;
    pub const RISE: usize = 23;
    pub const RING: usize = 24;
    pub const SHINE: usize = 25;
    pub const SHEEN: usize = 26;
    pub const SPIN: usize = 27;
    pub const ALERT: usize = 28;
    pub const DIM: usize = 29;
    pub const GLOW: usize = 30;
    pub const BREATH: usize = 31;
    pub const TEMPO: usize = 32;
    pub const COUNT: usize = 33;
}

pub(crate) type Look = [f32; key::COUNT];

/// All the keys, in order (the spring integration walks this array).
const KEYS: [usize; key::COUNT] = {
    let mut keys = [0; key::COUNT];
    let mut i = 0;
    while i < key::COUNT {
        keys[i] = i;
        i += 1;
    }
    keys
};

fn jelly_spring(key: usize) -> (f32, f32) {
    use key::*;
    match key {
        STRETCH => AI_MASCOT_JELLY_SPRING,
        SWELL | LEAN | CROWN | FLARE | EAR_UP | EAR_OUT => AI_MASCOT_JELLY_BODY_SPRING,
        EYE_W | EYE_TOP | EYE_BOT | EYE_TILT | EYE_Y | MOUTH_X | BROW => {
            AI_MASCOT_JELLY_FACE_SPRING
        }
        MOUTH_W | MOUTH_TOP | MOUTH_BOT => AI_MASCOT_JELLY_LIPS_SPRING,
        GAZE_X | GAZE_Y => AI_MASCOT_JELLY_EYES_SPRING,
        _ => AI_MASCOT_JELLY_LIGHT_SPRING,
    }
}

fn blob_spring(key: usize) -> (f32, f32) {
    use key::*;
    match key {
        STRETCH => AI_MASCOT_BLOB_JELLY_SPRING,
        SWELL | LEAN | CROWN | FLARE => AI_MASCOT_BLOB_BODY_SPRING,
        EAR_UP | EAR_OUT => AI_MASCOT_BLOB_EARS_SPRING,
        EYE_W | EYE_TOP | EYE_BOT | EYE_TILT | EYE_Y | MOUTH_X | BROW => AI_MASCOT_BLOB_FACE_SPRING,
        MOUTH_W | MOUTH_TOP | MOUTH_BOT => AI_MASCOT_BLOB_LIPS_SPRING,
        GAZE_X | GAZE_Y => AI_MASCOT_BLOB_EYES_SPRING,
        _ => AI_MASCOT_BLOB_LIGHT_SPRING,
    }
}

/// The resting pose of the jelly (`jelly.ts:80-110`).
fn jelly_rest() -> Look {
    use key::*;
    let mut l = [0.0; COUNT];
    l[SWELL] = 1.0;
    l[EYE_W] = 4.5;
    l[EYE_TOP] = 8.2;
    l[EYE_BOT] = 8.2;
    l[MOUTH_W] = 3.4;
    l[MOUTH_TOP] = -1.0;
    l[MOUTH_BOT] = 2.3;
    l[CHEEK] = 0.55;
    l[CORE] = 0.6;
    l[FLOW] = 0.05;
    l[RISE] = 0.7;
    l[SHINE] = 0.85;
    l[GLOW] = 0.7;
    l[BREATH] = 0.02;
    l[TEMPO] = 0.22;
    l
}

/// The resting pose of the blob (`blob.ts:80-106`).
fn blob_rest() -> Look {
    use key::*;
    let mut l = [0.0; COUNT];
    l[SWELL] = 1.0;
    l[EYE_W] = 5.2;
    l[EYE_TOP] = 7.4;
    l[EYE_BOT] = 7.4;
    l[MOUTH_W] = 3.1;
    l[MOUTH_TOP] = -0.9;
    l[MOUTH_BOT] = 2.1;
    l[CHEEK] = 0.42;
    l[SHEEN] = 0.22;
    l[SPIN] = 0.05;
    l[GLOW] = 0.6;
    l[BREATH] = 0.016;
    l[TEMPO] = 0.24;
    l
}

/// The target pose of a mood with these overrides applied.
fn from(mut base: Look, overrides: &[(usize, f32)]) -> Look {
    for &(key, value) in overrides {
        base[key] = value;
    }
    base
}

/// Target pose of `state` for the jelly (`jelly.ts:112-126`).
pub(crate) fn jelly_look(state: AiMascotState) -> Look {
    use key::*;
    let rest = jelly_rest();
    match state {
        AiMascotState::Idle => rest,
        AiMascotState::Listening => from(
            rest,
            &[
                (STRETCH, 0.05),
                (SWELL, 1.03),
                (CROWN, 0.05),
                (EYE_W, 5.1),
                (EYE_TOP, 10.0),
                (EYE_BOT, 9.4),
                (EYE_Y, -0.6),
                (MOUTH_W, 1.9),
                (MOUTH_TOP, 0.9),
                (MOUTH_BOT, 1.9),
                (CHEEK, 0.7),
                (CORE, 0.85),
                (FLOW, 0.08),
                (RISE, 0.9),
                (RING, 0.7),
                (GLOW, 0.95),
                (BREATH, 0.012),
                (TEMPO, 0.3),
            ],
        ),
        AiMascotState::Thinking => from(
            rest,
            &[
                (STRETCH, 0.02),
                (CROWN, 0.02),
                (EYE_W, 4.2),
                (EYE_TOP, 7.4),
                (EYE_BOT, 6.2),
                (EYE_Y, -1.6),
                (MOUTH_W, 1.7),
                (MOUTH_TOP, 1.2),
                (MOUTH_BOT, 1.4),
                (MOUTH_X, 3.6),
                (CHEEK, 0.35),
                (BROW, 0.7),
                (GAZE_Y, -0.9),
                (CORE, 1.05),
                (FLOW, 0.34),
                (SWIRL, 1.0),
                (RISE, 0.0),
                (GLOW, 1.0),
                (BREATH, 0.012),
                (TEMPO, 0.2),
            ],
        ),
        AiMascotState::Typing => from(rest, &[(CORE, 0.7), (FLOW, 0.18), (GLOW, 0.85)]),
        AiMascotState::Speaking => from(
            rest,
            &[
                (STRETCH, 0.01),
                (SWELL, 1.015),
                (CROWN, 0.02),
                (EYE_TOP, 7.8),
                (EYE_BOT, 7.6),
                (MOUTH_W, 3.6),
                (MOUTH_TOP, 0.3),
                (MOUTH_BOT, 1.5),
                (CHEEK, 0.7),
                (CORE, 0.95),
                (FLOW, 0.1),
                (RING, 0.8),
                (RISE, 0.8),
                (GLOW, 0.95),
                (BREATH, 0.008),
                (TEMPO, 0.3),
            ],
        ),
        AiMascotState::Happy => from(
            rest,
            &[
                (STRETCH, 0.03),
                (SWELL, 1.04),
                (CROWN, 0.04),
                (FLARE, 0.02),
                (EYE_W, 6.0),
                (EYE_TOP, 5.8),
                (EYE_BOT, -3.4),
                (MOUTH_W, 5.6),
                (MOUTH_TOP, -0.8),
                (MOUTH_BOT, 6.4),
                (CHEEK, 1.0),
                (CORE, 1.0),
                (FLOW, 0.16),
                (RISE, 1.0),
                (GLOW, 1.15),
                (SHINE, 1.0),
                (BREATH, 0.014),
                (TEMPO, 0.42),
            ],
        ),
        AiMascotState::Error => from(
            rest,
            &[
                (STRETCH, -0.04),
                (SWELL, 0.985),
                (CROWN, -0.04),
                (FLARE, 0.03),
                (EYE_W, 4.6),
                (EYE_TOP, 5.4),
                (EYE_BOT, 7.4),
                (EYE_TILT, 15.0),
                (EYE_Y, 0.7),
                (MOUTH_W, 3.4),
                (MOUTH_TOP, 2.1),
                (MOUTH_BOT, -1.0),
                (CHEEK, 0.12),
                (BROW, 1.0),
                (GAZE_Y, 0.2),
                (CORE, 0.35),
                (FLOW, 0.01),
                (RISE, 0.2),
                (ALERT, 0.58),
                (GLOW, 0.45),
                (SHINE, 0.55),
                (BREATH, 0.012),
                (TEMPO, 0.5),
            ],
        ),
        AiMascotState::Sleeping => from(
            rest,
            &[
                (STRETCH, -0.12),
                (SWELL, 1.05),
                (CROWN, -0.12),
                (FLARE, 0.07),
                (EYE_W, 5.2),
                (EYE_TOP, -1.8),
                (EYE_BOT, 3.4),
                (MOUTH_W, 1.7),
                (MOUTH_TOP, 1.0),
                (MOUTH_BOT, 1.3),
                (CHEEK, 0.4),
                (CORE, 0.2),
                (FLOW, 0.012),
                (RISE, 0.25),
                (DIM, 0.22),
                (GLOW, 0.26),
                (SHINE, 0.45),
                (BREATH, 0.04),
                (TEMPO, 0.12),
            ],
        ),
    }
}

/// Target pose of `state` for the blob (`blob.ts:108-122`).
pub(crate) fn blob_look(state: AiMascotState) -> Look {
    use key::*;
    let rest = blob_rest();
    match state {
        AiMascotState::Idle => rest,
        AiMascotState::Listening => from(
            rest,
            &[
                (STRETCH, 0.03),
                (SWELL, 1.055),
                (EAR_UP, 1.0),
                (EAR_OUT, -0.18),
                (EYE_W, 5.9),
                (EYE_TOP, 9.0),
                (EYE_BOT, 8.7),
                (EYE_Y, -0.5),
                (MOUTH_W, 2.3),
                (MOUTH_TOP, 0.8),
                (MOUTH_BOT, 1.7),
                (CHEEK, 0.55),
                (SHEEN, 0.32),
                (SPIN, 0.08),
                (GLOW, 0.9),
                (BREATH, 0.01),
                (TEMPO, 0.3),
            ],
        ),
        AiMascotState::Thinking => from(
            rest,
            &[
                (STRETCH, 0.015),
                (EAR_UP, 0.2),
                (EAR_OUT, 0.1),
                (EYE_W, 4.8),
                (EYE_TOP, 7.0),
                (EYE_BOT, 6.3),
                (EYE_Y, -1.4),
                (MOUTH_W, 1.8),
                (MOUTH_TOP, 1.2),
                (MOUTH_BOT, 1.4),
                (MOUTH_X, 3.4),
                (CHEEK, 0.26),
                (BROW, 0.7),
                (GAZE_Y, -0.9),
                (SHEEN, 1.0),
                (SPIN, 0.42),
                (GLOW, 0.85),
                (BREATH, 0.012),
                (TEMPO, 0.22),
            ],
        ),
        AiMascotState::Typing => from(rest, &[(SHEEN, 0.4), (SPIN, 0.2), (GLOW, 0.8)]),
        AiMascotState::Speaking => from(
            rest,
            &[
                (STRETCH, 0.01),
                (SWELL, 1.02),
                (EAR_UP, 0.4),
                (EYE_TOP, 7.2),
                (EYE_BOT, 7.0),
                (MOUTH_W, 3.5),
                (MOUTH_TOP, 0.3),
                (MOUTH_BOT, 1.5),
                (CHEEK, 0.55),
                (SHEEN, 0.36),
                (SPIN, 0.1),
                (GLOW, 0.85),
                (BREATH, 0.008),
                (TEMPO, 0.3),
            ],
        ),
        AiMascotState::Happy => from(
            rest,
            &[
                (STRETCH, 0.02),
                (SWELL, 1.03),
                (EAR_UP, 0.8),
                (EAR_OUT, 0.22),
                (EYE_W, 6.8),
                (EYE_TOP, 6.4),
                (EYE_BOT, -3.1),
                (MOUTH_W, 5.5),
                (MOUTH_TOP, -0.8),
                (MOUTH_BOT, 6.2),
                (CHEEK, 1.0),
                (SHEEN, 0.45),
                (SPIN, 0.14),
                (GLOW, 1.0),
                (BREATH, 0.014),
                (TEMPO, 0.42),
            ],
        ),
        AiMascotState::Error => from(
            rest,
            &[
                (STRETCH, -0.03),
                (SWELL, 0.98),
                (EAR_UP, -0.8),
                (EAR_OUT, 0.7),
                (EYE_W, 5.1),
                (EYE_TOP, 5.6),
                (EYE_BOT, 7.2),
                (EYE_TILT, 15.0),
                (EYE_Y, 0.6),
                (MOUTH_W, 3.3),
                (MOUTH_TOP, 2.1),
                (MOUTH_BOT, -1.0),
                (CHEEK, 0.1),
                (BROW, 1.0),
                (GAZE_Y, 0.2),
                (SHEEN, 0.08),
                (ALERT, 0.5),
                (GLOW, 0.45),
                (BREATH, 0.012),
                (TEMPO, 0.5),
            ],
        ),
        AiMascotState::Sleeping => from(
            rest,
            &[
                (STRETCH, -0.05),
                (EAR_UP, -1.0),
                (EAR_OUT, 0.6),
                (EYE_W, 5.7),
                (EYE_TOP, -1.7),
                (EYE_BOT, 3.5),
                (MOUTH_W, 1.7),
                (MOUTH_TOP, 1.0),
                (MOUTH_BOT, 1.3),
                (CHEEK, 0.42),
                (SHEEN, 0.05),
                (SPIN, 0.02),
                (DIM, 0.2),
                (GLOW, 0.24),
                (BREATH, 0.036),
                (TEMPO, 0.13),
            ],
        ),
    }
}

pub(crate) fn look_of(character: AiMascotCharacter, state: AiMascotState) -> Look {
    match character {
        AiMascotCharacter::Jelly => jelly_look(state),
        AiMascotCharacter::Blob => blob_look(state),
    }
}

// ── Geometry ──────────────────────────────────────────────────────────────────────────────────
const CX: f32 = 60.0;
const GROUND: f32 = 100.0;
const CORE_Y: f32 = 63.0;
const EYE_X: f32 = 16.5;
const EYE_LINE_Y: f32 = 67.0;
const MOUTH_Y: f32 = 79.5;

const BLOB_CY: f32 = 62.0;
const BLOB_GROUND: f32 = 96.0;
const BLOB_EYE_X: f32 = 17.5;
const BLOB_EYE_LINE_Y: f32 = 65.0;
const BLOB_MOUTH_Y: f32 = 77.5;

const JELLY_POINTS: usize = AI_MASCOT_RING_POINTS;
const BLOB_POINTS: usize = 44;

/// The sampled resting outline (a dome for the jelly, a super-ellipse for the blob).
struct Hull {
    angle: Vec<f32>,
    cos: Vec<f32>,
    sin: Vec<f32>,
    radius: Vec<f32>,
    top: Vec<f32>,
    base: Vec<f32>,
}

impl Hull {
    fn new(character: AiMascotCharacter) -> Self {
        let points = match character {
            AiMascotCharacter::Jelly => JELLY_POINTS,
            AiMascotCharacter::Blob => BLOB_POINTS,
        };
        let mut angle = Vec::with_capacity(points);
        let mut cos = Vec::with_capacity(points);
        let mut sin = Vec::with_capacity(points);
        let mut radius = Vec::with_capacity(points);
        let mut top = Vec::with_capacity(points);
        let mut base = Vec::with_capacity(points);
        for i in 0..points {
            let a = -PI + (i as f32 / points as f32) * TAU;
            let (s, c) = a.sin_cos();
            angle.push(a);
            cos.push(c);
            sin.push(s);
            match character {
                // `jelly.ts:223-235`.
                AiMascotCharacter::Jelly => {
                    let power = if s < 0.0 { 2.25 } else { 3.1 };
                    let half = if s < 0.0 { 40.0 } else { 31.0 };
                    let taper = if s < 0.0 {
                        1.0 - 0.07 * (-s).powf(1.6)
                    } else {
                        1.0
                    };
                    let denom = (c.abs() / 43.0).powf(power) + (s.abs() / half).powf(power);
                    radius.push(taper / denom.powf(1.0 / power));
                    top.push(if s < 0.0 { (-s).powf(1.4) } else { 0.0 });
                    base.push(if s > 0.0 { s.powf(1.2) } else { 0.0 });
                }
                // `blob.ts:202-212`.
                AiMascotCharacter::Blob => {
                    let power = if s < 0.0 { 2.12 } else { 2.7 };
                    let half = if s < 0.0 { 38.0 } else { 34.0 };
                    let denom = (c.abs() / 43.0).powf(power) + (s.abs() / half).powf(power);
                    radius.push(1.0 / denom.powf(1.0 / power));
                    top.push(0.0);
                    base.push(0.0);
                }
            }
        }
        Self {
            angle,
            cos,
            sin,
            radius,
            top,
            base,
        }
    }

    fn len(&self) -> usize {
        self.angle.len()
    }
}

/// A closed Catmull-Rom through the samples, the web's outline (`jelly.ts:668-677`).
fn catmull(points: &[PointF]) -> Cubic {
    let n = points.len();
    let wrap = |i: isize| -> usize { ((i % n as isize) + n as isize) as usize % n };
    let mut curves = Vec::with_capacity(n);
    for i in 0..n {
        let p0 = points[wrap(i as isize - 1)];
        let p1 = points[i];
        let p2 = points[wrap(i as isize + 1)];
        let p3 = points[wrap(i as isize + 2)];
        curves.push([
            PointF::new(p1.x + (p2.x - p0.x) / 6.0, p1.y + (p2.y - p0.y) / 6.0),
            PointF::new(p2.x - (p3.x - p1.x) / 6.0, p2.y - (p3.y - p1.y) / 6.0),
            p2,
        ]);
    }
    Cubic {
        start: points[0],
        curves,
    }
}

/// The "lens": a closed shape from half width and top/bottom bulge (`jelly.ts:240-248`).
fn lens(x: f32, y: f32, width: f32, top: f32, bottom: f32) -> Cubic {
    let up = y - (top * 4.0) / 3.0;
    let down = y + (bottom * 4.0) / 3.0;
    let left = x - width;
    let right = x + width;
    Cubic {
        start: PointF::new(left, y),
        curves: vec![
            [
                PointF::new(left, up),
                PointF::new(right, up),
                PointF::new(right, y),
            ],
            [
                PointF::new(right, down),
                PointF::new(left, down),
                PointF::new(left, y),
            ],
        ],
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smooth(a: f32, b: f32, value: f32) -> f32 {
    let t = ((value - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn fract(value: f32) -> f32 {
    value - value.floor()
}

/// A 2-D affine transform (the SVG matrix and the composed face transform).
#[derive(Clone, Copy)]
struct Affine {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

impl Affine {
    const IDENTITY: Affine = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    fn apply(&self, p: PointF) -> PointF {
        PointF::new(
            self.a * p.x + self.c * p.y + self.e,
            self.b * p.x + self.d * p.y + self.f,
        )
    }

    fn translate(tx: f32, ty: f32) -> Affine {
        Affine {
            e: tx,
            f: ty,
            ..Affine::IDENTITY
        }
    }

    /// Scale about `(cx, cy)`.
    fn scale_about(s: f32, cx: f32, cy: f32) -> Affine {
        Affine {
            a: s,
            d: s,
            e: cx - s * cx,
            f: cy - s * cy,
            ..Affine::IDENTITY
        }
    }

    /// The body matrix around the ground: `matrix(sx 0 -shear sy e f)`.
    fn body(sx: f32, sy: f32, shear: f32, e: f32, f: f32) -> Affine {
        Affine {
            a: sx,
            b: 0.0,
            c: -shear,
            d: sy,
            e,
            f,
        }
    }

    /// `apply` after `first` (the resulting transform is `self ∘ first`).
    fn after(self, first: Affine) -> Affine {
        Affine {
            a: self.a * first.a + self.c * first.b,
            b: self.b * first.a + self.d * first.b,
            c: self.a * first.c + self.c * first.d,
            d: self.b * first.c + self.d * first.d,
            e: self.a * first.e + self.c * first.f + self.e,
            f: self.b * first.e + self.d * first.f + self.f,
        }
    }

    fn scale_x(&self) -> f32 {
        (self.a * self.a + self.b * self.b).sqrt()
    }

    fn scale_y(&self) -> f32 {
        (self.c * self.c + self.d * self.d).sqrt()
    }
}

fn rotate_point(p: PointF, cx: f32, cy: f32, degrees: f32) -> PointF {
    if degrees == 0.0 {
        return p;
    }
    let (sin, cos) = degrees.to_radians().sin_cos();
    let dx = p.x - cx;
    let dy = p.y - cy;
    PointF::new(cx + dx * cos - dy * sin, cy + dx * sin + dy * cos)
}

/// A sparkle particle (`jelly.ts:523`). `life >= 1` means it is waiting in the pool.
#[derive(Clone, Copy, Debug)]
struct Spark {
    life: f32,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    size: f32,
    spin: f32,
    turn: f32,
    span: f32,
}

impl Default for Spark {
    fn default() -> Self {
        Self {
            life: 1.0,
            x: 0.0,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            size: 0.0,
            spin: 0.0,
            turn: 0.0,
            span: 1.0,
        }
    }
}

fn dead_spark() -> Spark {
    Spark::default()
}

/// The jump ahead of the first draw (the static part of the scene).
#[derive(Clone, Copy, Debug)]
pub(crate) struct AnimOptions {
    pub wobble: f32,
    pub glow: f32,
    pub speed: f32,
    pub follow: bool,
    pub blink: bool,
    pub size: f32,
    pub simulate_voice: bool,
}

impl Default for AnimOptions {
    fn default() -> Self {
        Self {
            wobble: 1.0,
            glow: 1.0,
            speed: 1.0,
            follow: true,
            blink: true,
            size: 96.0,
            simulate_voice: false,
        }
    }
}

/// The live state of one mascot.
pub(crate) struct Anim {
    pub character: AiMascotCharacter,
    pub state: AiMascotState,
    target: f32,
    drawn: f32,
    time: f32,
    elapsed: f32,
    phase: f32,
    flow_t: f32,
    spin_t: f32,
    pose: Look,
    speed: Look,
    aim: Look,
    melt: f32,
    melt_speed: f32,
    u: [f32; AI_MASCOT_RING_POINTS],
    u_speed: [f32; AI_MASCOT_RING_POINTS],
    press: [f32; AI_MASCOT_RING_POINTS],
    pressed: f32,
    pressed_speed: f32,
    press_at: f32,
    lift: f32,
    lift_speed: f32,
    windup: f32,
    power: f32,
    next_hop: f32,
    face_y: f32,
    face_y_speed: f32,
    face_x: f32,
    face_x_speed: f32,
    slide_x: f32,
    slide_x_speed: f32,
    kick: f32,
    nudge_in: f32,
    blink_in: f32,
    blink_at: f32,
    blink: f32,
    glance_in: f32,
    glance_x: f32,
    glance_y: f32,
    glancing: bool,
    spark: [Spark; AI_MASCOT_SPARKS],
    sparkling: bool,
    joy: bool,
    joy_until: f32,
    hovered: bool,
    held: bool,
    pointer: Option<(f32, f32)>,
    fed_at: f32,
    hull: Hull,
    opts: AnimOptions,
    still: bool,
    jiggle: f32,
}

impl Anim {
    pub fn new(
        character: AiMascotCharacter,
        state: AiMascotState,
        level: f32,
        opts: AnimOptions,
    ) -> Self {
        let look = look_of(character, state);
        Self {
            character,
            state,
            target: level.clamp(0.0, 1.0),
            drawn: level.clamp(0.0, 1.0),
            time: 0.0,
            elapsed: 0.0,
            phase: 0.0,
            flow_t: 0.0,
            spin_t: 0.0,
            pose: look,
            speed: [0.0; key::COUNT],
            aim: look,
            melt: if state == AiMascotState::Typing {
                1.0
            } else {
                0.0
            },
            melt_speed: 0.0,
            u: [0.0; AI_MASCOT_RING_POINTS],
            u_speed: [0.0; AI_MASCOT_RING_POINTS],
            press: [0.0; AI_MASCOT_RING_POINTS],
            pressed: 0.0,
            pressed_speed: 0.0,
            press_at: -FRAC_PI_2,
            lift: 0.0,
            lift_speed: 0.0,
            windup: 0.0,
            power: 0.0,
            next_hop: 0.0,
            face_y: 0.0,
            face_y_speed: 0.0,
            face_x: 0.0,
            face_x_speed: 0.0,
            slide_x: 0.0,
            slide_x_speed: 0.0,
            kick: 0.0,
            nudge_in: 2.2,
            blink_in: 1.6,
            blink_at: -1.0,
            blink: 0.0,
            glance_in: 2.5,
            glance_x: 0.0,
            glance_y: 0.0,
            glancing: false,
            spark: [dead_spark(); AI_MASCOT_SPARKS],
            sparkling: false,
            joy: false,
            joy_until: 0.0,
            hovered: false,
            held: false,
            pointer: None,
            fed_at: -10.0,
            hull: Hull::new(character),
            opts,
            still: false,
            jiggle: 0.0,
        }
    }

    pub fn set_options(&mut self, opts: AnimOptions) {
        let changed_size = (opts.size - self.opts.size).abs() > 0.001;
        self.opts = opts;
        if changed_size {
            self.opts.size = opts.size;
        }
    }

    pub fn set_still(&mut self, still: bool) {
        self.still = still;
    }

    pub fn set_state(&mut self, next: AiMascotState) {
        if next == self.state {
            return;
        }
        let previous = self.state;
        self.state = next;
        let jelly = self.character == AiMascotCharacter::Jelly;
        // Crossing into or out of the dots warms the goo in the web; here the geometry alone reacts.
        if next == AiMascotState::Happy {
            self.launch(1.0);
            self.next_hop = 0.62;
            if jelly {
                self.burst(7, 1.0);
            }
        } else if next == AiMascotState::Error {
            if jelly {
                self.ripple(46.0, 3.0);
                self.drive(-40.0);
            } else {
                self.jiggle = 1.0;
            }
        } else if next == AiMascotState::Sleeping {
            if jelly {
                self.drive(-60.0);
            }
        } else if next != AiMascotState::Typing && jelly {
            self.ripple(26.0, 2.0);
            self.dent(-FRAC_PI_2, 20.0, 3.0);
        }
        let _ = previous;
    }

    pub fn set_level(&mut self, level: f32) {
        self.target = if level.is_finite() {
            level.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.fed_at = self.time;
    }

    pub fn set_hovered(&mut self, hovered: bool) {
        self.hovered = hovered;
    }

    pub fn set_held(&mut self, held: bool) {
        self.held = held;
    }

    /// The pointer offset from the mascot's centre, in CSS px, while it is over the mascot.
    pub fn set_pointer(&mut self, pointer: Option<(f32, f32)>) {
        self.pointer = pointer;
    }

    /// A press: it dents the body where the finger went and holds a squash until release.
    pub fn press_down(&mut self, angle: f32) {
        self.held = true;
        self.press_at = angle;
        if self.character == AiMascotCharacter::Jelly {
            self.press_spot(angle);
            self.dent(angle, 60.0, 2.2);
        }
    }

    /// The web's `poke()` (`jelly.ts:1229-1249`, `blob.ts:887-904`): a dent, a hop, a smile and
    /// sparkles.
    pub fn poke(&mut self, angle: f32) {
        // Under reduced motion there is no loop to clear a smile, so the still pose simply stays
        // in its state; the poke's host callback still fires (like the web, `README.md:81-82`).
        if self.still {
            return;
        }
        if self.state == AiMascotState::Typing {
            self.kick = 0.8;
        } else {
            self.emit_joy();
            if self.character == AiMascotCharacter::Jelly {
                self.dent(angle, 150.0, 2.4);
                self.ripple(22.0, 2.0);
                self.launch(0.72);
                self.burst(3, 0.7);
            } else {
                self.launch(0.72);
            }
        }
    }

    fn emit_joy(&mut self) {
        self.joy = true;
        self.joy_until = self.elapsed + 1.1;
    }

    /// Jump straight to the target pose (reduced motion or nothing to animate).
    pub fn settle(&mut self) {
        self.drawn = self.target;
        self.blink = 0.0;
        self.blink_at = -1.0;
        self.compose();
        self.pose = self.aim;
        self.speed = [0.0; key::COUNT];
        self.melt = if self.state == AiMascotState::Typing {
            1.0
        } else {
            0.0
        };
        self.melt_speed = 0.0;
        self.lift = 0.0;
        self.lift_speed = 0.0;
        self.windup = 0.0;
        self.next_hop = 0.0;
        self.kick = 0.0;
        self.face_y = 0.0;
        self.face_y_speed = 0.0;
        self.face_x = 0.0;
        self.face_x_speed = 0.0;
        self.slide_x = 0.0;
        self.slide_x_speed = 0.0;
        self.pressed = if self.held { 1.0 } else { 0.0 };
        self.pressed_speed = 0.0;
        self.u = [0.0; AI_MASCOT_RING_POINTS];
        self.u_speed = [0.0; AI_MASCOT_RING_POINTS];
        for spark in &mut self.spark {
            spark.life = 1.0;
        }
        self.sparkling = false;
        self.jiggle = 0.0;
    }

    /// Advances `dt` seconds. `still` freezes the idle life (reduced motion).
    pub fn tick(&mut self, dt: f32, still: bool) {
        let dt = if dt.is_finite() {
            dt.clamp(0.0, 0.2)
        } else {
            0.0
        };
        if dt <= 0.0 {
            return;
        }
        self.still = still;
        self.elapsed += dt;
        if self.joy && self.elapsed >= self.joy_until {
            self.joy = false;
        }
        let jelly = self.character == AiMascotCharacter::Jelly;
        let life = if jelly { dt * self.opts.speed } else { dt };
        self.time += life;

        let level = self.voice(still);
        let rate = if level > self.drawn { 0.42 } else { 0.15 };
        self.drawn += (level - self.drawn) * (1.0 - (-(dt * 60.0) * rate).exp());

        self.compose();
        self.look_around(life);
        self.blink_step(life);
        self.physics(dt);
        if self.expression_is_happy() && self.lift <= 0.0 {
            self.aim[key::LEAN] += (self.time * 3.1).sin() * if jelly { 0.04 } else { 0.045 };
        }
        self.springs(dt);
        self.phase += life * self.pose[key::TEMPO] * TAU;
        self.flow_t += life * self.pose[key::FLOW];
        self.spin_t += dt * self.pose[key::SPIN];
    }

    /// The voice the face follows: `setLevel`, or a soft chatter when `speaking` is left without
    /// one (`jelly.ts:541-545`). `simulate_voice` stands in for the demo's `speak()` envelope
    /// (`apps/playground/src/demos/voice-aura/speech.ts`).
    fn voice(&self, still: bool) -> f32 {
        if self.target > 0.0 {
            return self.target;
        }
        if still {
            return self.target;
        }
        if self.state == AiMascotState::Speaking && self.time - self.fed_at >= 0.7 {
            let t = self.time;
            return (0.24 + 0.24 * (t * 10.5).sin() * (t * 3.3).sin() + 0.12 * (t * 6.1).sin())
                .clamp(0.0, 1.0);
        }
        if self.opts.simulate_voice
            && matches!(
                self.state,
                AiMascotState::Listening | AiMascotState::Speaking
            )
        {
            // A made-up syllable envelope: a fast attack and a slower decay.
            let t = self.time;
            return (0.18
                + 0.62
                    * (0.5 + 0.5 * (t * 9.0).sin())
                    * (0.55 + 0.45 * (t * 3.7 + 1.3).sin().abs()))
            .clamp(0.0, 1.0);
        }
        self.target
    }

    fn expression_is_happy(&self) -> bool {
        self.joy && self.state != AiMascotState::Typing || self.state == AiMascotState::Happy
    }

    fn expression(&self) -> Look {
        let state = if self.joy && self.state != AiMascotState::Typing {
            AiMascotState::Happy
        } else {
            self.state
        };
        look_of(self.character, state)
    }

    /// The pose this frame wants: the mood's look plus the voice and touch (`jelly.ts:598-632`).
    fn compose(&mut self) {
        use key::*;
        let look = self.expression();
        self.aim = look;
        let jelly = self.character == AiMascotCharacter::Jelly;
        if self.state == AiMascotState::Speaking && !self.joy {
            let drawn = self.drawn;
            self.aim[STRETCH] += (drawn - 0.3) * 0.17;
            self.aim[EYE_TOP] -= drawn * 0.9;
            self.aim[MOUTH_W] += drawn * 1.3;
            self.aim[MOUTH_TOP] += drawn * 3.2;
            self.aim[MOUTH_BOT] += drawn * 5.6;
            if jelly {
                self.aim[SWELL] += drawn * 0.025;
                self.aim[CORE] += drawn * 0.4;
                self.aim[GLOW] += drawn * 0.3;
                self.aim[RING] += drawn * 0.5;
            } else {
                self.aim[EAR_UP] += drawn * 0.7;
                self.aim[GLOW] += drawn * 0.25;
            }
        } else if self.state == AiMascotState::Listening {
            let drawn = self.drawn;
            self.aim[EYE_TOP] += drawn * 0.9;
            if jelly {
                self.aim[SWELL] += drawn * 0.05;
                self.aim[STRETCH] += drawn * 0.03;
                self.aim[CORE] += drawn * 0.4;
                self.aim[GLOW] += drawn * 0.35;
                self.aim[RING] += drawn * 0.5;
            } else {
                self.aim[SWELL] += drawn * 0.055;
                self.aim[EAR_UP] += drawn * 0.7;
                self.aim[GLOW] += drawn * 0.45;
            }
        }
        if self.hovered {
            self.aim[STRETCH] += 0.018;
            self.aim[EYE_TOP] *= 1.07;
            self.aim[EYE_BOT] *= 1.07;
            if jelly {
                self.aim[SHINE] += 0.1;
            } else {
                self.aim[EAR_UP] += 0.4;
            }
        }
        if self.held {
            self.aim[STRETCH] -= if jelly { 0.12 } else { 0.16 };
            self.aim[EYE_TOP] *= 0.72;
            self.aim[EYE_BOT] *= 0.72;
            if jelly {
                self.aim[SWELL] += 0.03;
            }
        }
    }

    fn wrap(&self, i: usize) -> usize {
        i % JELLY_POINTS
    }

    /// A dent around an angle, in units per second (`jelly.ts:550-558`).
    fn dent(&mut self, angle: f32, strength: f32, width: f32) {
        if self.still || self.opts.wobble <= 0.0 || self.character != AiMascotCharacter::Jelly {
            return;
        }
        let centre = ((angle + PI) / TAU) * JELLY_POINTS as f32;
        for i in 0..JELLY_POINTS {
            let mut d = (i as f32 - centre).abs();
            if d > JELLY_POINTS as f32 / 2.0 {
                d = JELLY_POINTS as f32 - d;
            }
            self.u_speed[i] -= strength * self.opts.wobble * (-((d / width) * (d / width))).exp();
        }
    }

    /// Push the crown and the base apart (positive) or together (`jelly.ts:559-563`).
    fn drive(&mut self, strength: f32) {
        if self.still || self.opts.wobble <= 0.0 || self.character != AiMascotCharacter::Jelly {
            return;
        }
        for i in 0..JELLY_POINTS {
            self.u_speed[i] += strength * self.opts.wobble * self.hull.sin[i];
        }
    }

    /// A standing wobble of the whole body (`jelly.ts:564-569`).
    fn ripple(&mut self, strength: f32, lobes: f32) {
        if self.still || self.opts.wobble <= 0.0 || self.character != AiMascotCharacter::Jelly {
            return;
        }
        for i in 0..JELLY_POINTS {
            self.u_speed[i] += strength * self.opts.wobble * (lobes * self.hull.angle[i]).cos();
        }
    }

    /// Where a finger is pressing, as a bump on the ring (`jelly.ts:586-595`).
    fn press_spot(&mut self, angle: f32) {
        if self.character != AiMascotCharacter::Jelly {
            return;
        }
        let centre = ((angle + PI) / TAU) * JELLY_POINTS as f32;
        for i in 0..JELLY_POINTS {
            let mut d = (i as f32 - centre).abs();
            if d > JELLY_POINTS as f32 / 2.0 {
                d = JELLY_POINTS as f32 - d;
            }
            self.press[i] = (-((d / 2.6) * (d / 2.6))).exp();
        }
    }

    fn step_ring(&mut self, h: f32) {
        let press_force = self.pressed * 320.0;
        let mut sum = 0.0;
        for i in 0..JELLY_POINTS {
            let left = self.u[self.wrap(i + JELLY_POINTS - 1)];
            let right = self.u[self.wrap(i + 1)];
            self.u_speed[i] += (-AI_MASCOT_RING_K * self.u[i] - AI_MASCOT_RING_C * self.u_speed[i]
                + AI_MASCOT_RING_S * (left + right - 2.0 * self.u[i])
                - self.press[i] * press_force)
                * h;
        }
        for i in 0..JELLY_POINTS {
            self.u[i] = (self.u[i] + self.u_speed[i] * h)
                .clamp(-AI_MASCOT_RING_LIMIT, AI_MASCOT_RING_LIMIT);
            sum += self.u[i];
        }
        // A jelly keeps its volume: what sinks in one place swells in another (`jelly.ts:582-584`).
        let mean = sum / JELLY_POINTS as f32;
        for value in &mut self.u {
            *value -= mean;
        }
    }

    /// Where the eyes want to go: the pointer, a thought, or a glance (`jelly.ts:917-947`).
    fn look_around(&mut self, seconds: f32) {
        use key::*;
        let jelly = self.character == AiMascotCharacter::Jelly;
        let free = matches!(self.state, AiMascotState::Idle | AiMascotState::Listening);
        if free
            && self.opts.follow
            && let Some((px_, py_)) = self.pointer
        {
            let distance = (px_ * px_ + py_ * py_).sqrt().max(1.0);
            let pull = (distance / (distance + (self.opts.size * 1.2).max(110.0))) * 1.45;
            let gx = (px_ / distance * pull).clamp(-1.0, 1.0);
            let gy = (py_ / distance * pull).clamp(-1.0, 1.0);
            self.aim[GAZE_X] += gx;
            self.aim[GAZE_Y] += gy;
            self.aim[LEAN] += gx * if jelly { 0.035 } else { 0.03 };
            return;
        }
        if self.state == AiMascotState::Thinking {
            let t = self.time;
            self.aim[GAZE_X] += (t * 0.62).sin() * 0.62 + (t * 1.7).sin() * 0.12;
            self.aim[GAZE_Y] += (t * 0.41).sin() * 0.12;
            self.aim[LEAN] += (t * 0.62).sin() * 0.03;
            return;
        }
        if !free {
            return;
        }
        self.glance_in -= seconds;
        if self.glance_in <= 0.0 {
            self.glancing = !self.glancing;
            // Deterministic instead of the web's random glances (no visual difference worth flaking
            // tests over): a small left/right look, then a rest.
            self.glance_x = if self.glancing { 0.55 } else { 0.0 };
            self.glance_y = if self.glancing { -0.22 } else { 0.0 };
            self.glance_in = if self.glancing { 0.9 } else { 2.6 };
        }
        self.aim[GAZE_X] += self.glance_x;
        self.aim[GAZE_Y] += self.glance_y;
    }

    fn blink_step(&mut self, seconds: f32) {
        if self.blink_at >= 0.0 {
            self.blink_at += seconds / 0.17;
            if self.blink_at >= 1.0 {
                self.blink_at = -1.0;
                self.blink = 0.0;
            } else {
                self.blink = if self.blink_at < 0.38 {
                    smooth(0.0, 0.38, self.blink_at)
                } else {
                    1.0 - smooth(0.38, 1.0, self.blink_at)
                };
            }
            return;
        }
        if !self.opts.blink
            || matches!(
                self.state,
                AiMascotState::Sleeping | AiMascotState::Happy | AiMascotState::Typing
            )
            || self.joy
        {
            return;
        }
        self.blink_in -= seconds;
        if self.blink_in <= 0.0 {
            self.blink_at = 0.0;
            self.blink_in = 2.6;
        }
    }

    fn launch(&mut self, strength: f32) {
        if self.still || self.melt > 0.3 {
            return;
        }
        if self.lift > 0.0 || self.windup > 0.0 {
            self.next_hop = strength;
            return;
        }
        self.windup = if self.character == AiMascotCharacter::Jelly {
            AI_MASCOT_WINDUP
        } else {
            AI_MASCOT_BLOB_WINDUP
        };
        self.power = strength;
    }

    /// A burst of sparkles from the crown (`jelly.ts:886-907`).
    fn burst(&mut self, count: usize, strength: f32) {
        if self.still {
            return;
        }
        let mut made = 0;
        for spark in &mut self.spark {
            if made >= count {
                break;
            }
            if spark.life < 1.0 {
                continue;
            }
            // Deterministic spray instead of the web's random one.
            let step = made as f32;
            let a = -FRAC_PI_2 + (step / count as f32 - 0.5) * 2.7;
            let v = (40.0 + step * 7.0) * strength;
            spark.x = CX + a.cos() * 18.0;
            spark.y = 55.0 + a.sin() * 14.0 - self.lift * 0.3;
            spark.vx = a.cos() * v;
            spark.vy = a.sin() * v - 14.0;
            spark.size = 2.4 + (step % 3.0) * 0.9;
            spark.spin = (step % 5.0 - 2.0) * 55.0;
            spark.turn = step * 13.0;
            spark.span = 0.9 + (step % 4.0) * 0.1;
            spark.life = 0.0;
            made += 1;
        }
        self.sparkling = self.sparkling || made > 0;
    }

    fn physics(&mut self, seconds: f32) {
        let jelly = self.character == AiMascotCharacter::Jelly;
        if self.windup > 0.0 {
            self.windup -= seconds;
            self.aim[key::STRETCH] -= if jelly { 0.18 } else { 0.17 };
            if self.windup <= 0.0 {
                self.lift_speed = AI_MASCOT_JUMP * self.power;
                if jelly {
                    self.speed[key::STRETCH] += 3.0 * self.power * self.opts.wobble;
                    self.drive(70.0 * self.power);
                } else {
                    self.speed[key::STRETCH] += 3.0 * self.power;
                }
                self.lift = 0.001;
            }
        }
        if self.lift > 0.0 {
            self.lift_speed -= AI_MASCOT_GRAVITY * seconds;
            self.lift += self.lift_speed * seconds;
            if !jelly {
                self.speed[key::EAR_UP] -= self.lift_speed * 0.3 * seconds;
            }
            self.aim[key::STRETCH] += self.lift_speed * 0.0006;
            if self.lift <= 0.0 {
                self.lift = 0.0;
                let hit = self.lift_speed.abs();
                if jelly {
                    self.speed[key::STRETCH] -= hit * 0.021 * self.opts.wobble.max(0.4);
                    self.drive(-hit * 0.4);
                    self.ripple(hit * 0.2, 2.0);
                    self.dent(FRAC_PI_2, -hit * 0.14, 3.4);
                } else {
                    self.speed[key::STRETCH] -= hit * 0.021;
                    self.jiggle = 1.0;
                }
                self.lift_speed = 0.0;
                if self.next_hop > 0.0 {
                    let again = self.next_hop;
                    self.next_hop = 0.0;
                    self.launch(again);
                }
            }
        }
        if jelly
            && self.state != AiMascotState::Sleeping
            && self.state != AiMascotState::Typing
            && self.melt < 0.1
            && self.opts.wobble > 0.0
        {
            self.nudge_in -= seconds;
            if self.nudge_in <= 0.0 {
                self.nudge_in = 3.0;
                if self.lift <= 0.0 {
                    self.ripple(
                        14.0,
                        if (self.time * 10.0).sin() > 0.0 {
                            2.0
                        } else {
                            3.0
                        },
                    );
                }
            }
        }
        self.kick *= (-seconds * 3.0).exp();
        self.jiggle *= (-seconds * 3.4).exp();
        if self.sparkling {
            let mut alive = false;
            for spark in &mut self.spark {
                if spark.life >= 1.0 {
                    continue;
                }
                spark.life += seconds / spark.span;
                spark.vy += 130.0 * seconds;
                spark.vx *= (-seconds * 1.6).exp();
                spark.vy *= (-seconds * 1.2).exp();
                spark.x += spark.vx * seconds;
                spark.y += spark.vy * seconds;
                spark.turn += spark.spin * seconds;
                if spark.life < 1.0 {
                    alive = true;
                } else {
                    spark.life = 1.0;
                }
            }
            self.sparkling = alive;
        }
    }

    fn springs(&mut self, seconds: f32) {
        let jelly = self.character == AiMascotCharacter::Jelly;
        let max_step = if jelly { 0.0085 } else { 0.017 };
        let steps = ((seconds / max_step).ceil() as usize).max(1);
        let h = seconds / steps as f32;
        for _ in 0..steps {
            for &k in &KEYS {
                let (stiffness, damping) = if jelly {
                    jelly_spring(k)
                } else {
                    blob_spring(k)
                };
                self.speed[k] +=
                    (stiffness * (self.aim[k] - self.pose[k]) - damping * self.speed[k]) * h;
                self.pose[k] += self.speed[k] * h;
            }
            let goal = if self.state == AiMascotState::Typing {
                1.0
            } else {
                0.0
            };
            self.melt_speed +=
                (AI_MASCOT_MELT_K * (goal - self.melt) - AI_MASCOT_MELT_C * self.melt_speed) * h;
            self.melt = (self.melt + self.melt_speed * h).clamp(0.0, 1.0);
            if jelly {
                let wanted = if self.held { 1.0 } else { 0.0 };
                self.pressed_speed +=
                    (180.0 * (wanted - self.pressed) - 16.0 * self.pressed_speed) * h;
                self.pressed += self.pressed_speed * h;
                self.face_y_speed +=
                    (70.0 * (self.lift - self.face_y) - 9.0 * self.face_y_speed) * h;
                self.face_y += self.face_y_speed * h;
                self.face_x_speed += (70.0 * (-self.pose[key::GAZE_X] * 0.4 - self.face_x)
                    - 10.0 * self.face_x_speed)
                    * h;
                self.face_x += self.face_x_speed * h;
                self.slide_x_speed += (60.0 * (0.0 - self.slide_x) - 6.0 * self.slide_x_speed
                    + self.speed[key::LEAN] * 60.0)
                    * h;
                self.slide_x += self.slide_x_speed * h;
                if self.opts.wobble > 0.0 {
                    self.step_ring(h);
                }
            }
        }
        if jelly && self.opts.wobble <= 0.0 {
            self.u = [0.0; AI_MASCOT_RING_POINTS];
            self.u_speed = [0.0; AI_MASCOT_RING_POINTS];
        }
    }

    // ── Scene ────────────────────────────────────────────────────────────────────────────────
    fn frame(&self) -> Frame {
        use key::*;
        let jelly = self.character == AiMascotCharacter::Jelly;
        let t = if self.still { 2.4 } else { self.time };
        let shrink = smooth(0.02, 0.8, self.melt);
        let spread = smooth(0.1, 1.0, self.melt);
        let solid = 1.0 - shrink;
        let wave = if self.still {
            0.0
        } else {
            self.phase.sin() * self.pose[BREATH]
        };
        let stretch = self.pose[STRETCH] + wave;
        let sx = lerp(1.0, self.pose[SWELL] * (1.0 - stretch * 0.62), solid);
        let sy = lerp(1.0, self.pose[SWELL] * (1.0 + stretch), solid);
        let shear =
            (self.pose[LEAN] + self.pose[GAZE_X] * if jelly { 0.03 } else { 0.035 }) * solid;
        let up = self.lift * solid;
        let ground = if jelly { GROUND } else { BLOB_GROUND };
        let e = CX * (1.0 - sx) + shear * ground;
        let f = ground * (1.0 - sy) - up;
        Frame {
            t,
            shrink,
            spread,
            sx,
            up,
            matrix: Affine::body(sx, sy, shear, e, f),
        }
    }

    pub fn scene(&self, still: bool) -> Scene {
        let jelly = self.character == AiMascotCharacter::Jelly;
        let fr = self.frame();
        let mut scene = Scene {
            features_opacity: 1.0 - smooth(0.0, 0.34, self.melt),
            body_opacity: 1.0 - smooth(0.9, 0.99, self.melt),
            fill_angle: 136.0
                + if jelly {
                    self.flow_t * 46.0
                } else {
                    self.spin_t * 120.0
                },
            ..Scene::default()
        };

        if jelly {
            self.jelly_body(&fr, &mut scene);
        } else {
            self.blob_body(&fr, &mut scene);
        }
        self.dots(&fr, &mut scene);
        self.beads(&fr, &mut scene);
        self.face(&fr, &mut scene);
        self.zeds(&mut scene, still);
        self.stars(&mut scene, still);
        scene
    }

    fn mid_y(&self, fr: &Frame) -> f32 {
        let (cy, dot_y, arc) = if self.character == AiMascotCharacter::Jelly {
            (69.0, AI_MASCOT_DOT_Y, AI_MASCOT_DOT_ARC)
        } else {
            (BLOB_CY, AI_MASCOT_BLOB_DOT_Y, AI_MASCOT_DOT_ARC)
        };
        lerp(cy, dot_y - arc, fr.shrink)
    }

    fn toward_radius(&self) -> f32 {
        if self.character == AiMascotCharacter::Jelly {
            AI_MASCOT_DOT_R * 0.62
        } else {
            AI_MASCOT_BLOB_DOT_R * 0.62
        }
    }

    fn jelly_body(&self, fr: &Frame, scene: &mut Scene) {
        use key::*;
        let cx = CX;
        let kin = if self.still {
            0.0
        } else {
            self.drawn * if self.pose[RING] > 0.3 { 1.5 } else { 0.5 } + self.pose[ALERT] * 0.8
        };
        let n = self.hull.len();
        let middle_y = self.mid_y(fr);
        let mut pts = Vec::with_capacity(n);
        let mut rim_pts: [Vec<PointF>; 3] = [
            Vec::with_capacity(n),
            Vec::with_capacity(n),
            Vec::with_capacity(n),
        ];
        for i in 0..n {
            let a = self.hull.angle[i];
            let mut r =
                self.hull.radius[i] * (1.0 + self.pose[CROWN] * self.hull.top[i]) + self.u[i];
            if kin != 0.0 {
                r += kin
                    * if self.pose[ALERT] > 0.1 {
                        (7.0 * a + fr.t * 41.0).sin()
                    } else {
                        (5.0 * a - fr.t * 8.0).sin()
                    };
            }
            r = lerp(r, self.toward_radius(), fr.shrink);
            let x = cx + self.hull.cos[i] * r * (1.0 + self.pose[FLARE] * self.hull.base[i]);
            let y = middle_y + self.hull.sin[i] * r;
            let mut p = PointF::new(x, y);
            pts.push(fr.matrix.apply(p));
            for (rim, width) in rim_pts.iter_mut().zip([13.0, 6.0, 1.8]) {
                let inset = (r - width * 0.5).max(0.0);
                let x =
                    cx + self.hull.cos[i] * inset * (1.0 + self.pose[FLARE] * self.hull.base[i]);
                let y = middle_y + self.hull.sin[i] * inset;
                p = PointF::new(x, y);
                rim.push(fr.matrix.apply(p));
            }
        }
        let body = catmull(&pts);
        scene.depth_rim = Some((body.clone(), 10.0, 0.16));
        scene.body = Some(body);
        scene.rims = rim_pts
            .into_iter()
            .zip([(13.0, 0.07), (6.0, 0.12), (1.8, 0.34)])
            .map(|(points, (width, alpha))| (catmull(&points), width, alpha))
            .collect();
        self.jelly_light(fr, scene);
    }

    fn jelly_light(&self, fr: &Frame, scene: &mut Scene) {
        use key::*;
        let t = fr.t;
        let still = self.still;
        let affine = fr.matrix;
        // The fill turns and three volumes of colour drift (`jelly.ts:711-726`).
        let flow = if still { 1.2 } else { self.flow_t };
        let gx = self.pose[GAZE_X];
        let gy = self.pose[GAZE_Y];
        let volume_aff = Affine::translate(-gx * 1.1, -gy * 0.9).after(affine);
        for i in 0..3 {
            let k = flow * (0.9 + i as f32 * 0.37) + i as f32 * 2.1;
            let radius = 38.0 - i as f32 * 4.0;
            let local = PointF::new(
                CX + k.cos() * (22.0 - i as f32 * 3.0),
                67.0 + (k * 1.31).sin() * (17.0 - i as f32 * 2.0),
            );
            let centre = volume_aff.apply(local);
            let opacity = 0.58 - i as f32 * 0.1 + self.pose[CORE] * 0.08;
            scene.volumes.push(Radial {
                cx: centre.x,
                cy: centre.y,
                rx: radius * volume_aff.scale_x(),
                ry: radius * 0.82 * volume_aff.scale_y(),
                peak: opacity,
                tone: if i == 0 {
                    Tone::Vol1
                } else if i == 1 {
                    Tone::Vol2
                } else {
                    Tone::Vol3
                },
                falloff: 2.0,
            });
        }
        // The core gently pulses (`jelly.ts:727-732`).
        let flicker = self.pose[ALERT] * (0.3 + 0.3 * (t * 29.0).sin() * (t * 7.3).sin());
        let pulse = if still {
            0.0
        } else {
            (self.phase * 1.5).sin() * 0.06
        };
        let core_local = PointF::new(CX + gx * 1.4, CORE_Y + gy * 1.1);
        let core = affine.apply(core_local);
        scene.core = Some(Radial {
            cx: core.x,
            cy: core.y,
            rx: (18.0 + self.drawn * 9.0 + self.pose[CORE] * 5.0 + pulse * 20.0) * affine.scale_x(),
            ry: (18.0 + self.drawn * 9.0 + self.pose[CORE] * 5.0 + pulse * 20.0) * affine.scale_y(),
            peak: ((self.pose[CORE] * 0.5 + pulse) * (0.55 + 0.45 * self.opts.glow) - flicker)
                .clamp(0.0, 1.0),
            tone: Tone::Core,
            falloff: 1.5,
        });
        // Orbits around the core, the thought's paths (`jelly.ts:734-743`).
        let swirl = smooth(0.0, 1.0, self.pose[SWIRL]);
        for i in 0..2 {
            let centre = affine.apply(PointF::new(CX + gx * 1.2, CORE_Y + gy));
            let rot = (if i == 1 { 18.0 } else { -18.0 }) + (t * 0.7 + i as f32).sin() * 5.0;
            scene.orbits.push(EllipseStroke {
                cx: centre.x,
                cy: centre.y,
                rx: (26.0 - i as f32 * 5.0) * affine.scale_x(),
                ry: (9.0 - i as f32 * 2.0) * affine.scale_y(),
                rot,
                width: 1.2,
                alpha: swirl * (0.32 - i as f32 * 0.12),
                tone: Tone::White,
            });
        }
        // Motes: they rise at rest and orbit while thinking (`jelly.ts:744-766`).
        let faint = smooth(26.0, 54.0, self.opts.size);
        let voice_swell = 1.0 + self.drawn * 0.7;
        for j in 0..AI_MASCOT_MOTES {
            let seed = j as f32 * 2.399;
            let rise =
                fract(t * (0.04 + 0.012 * (j % 3) as f32) + j as f32 / AI_MASCOT_MOTES as f32);
            let dx = CX + (seed + t * 0.4).sin() * (14.0 + 5.0 * (j % 3) as f32);
            let dy = GROUND - 8.0 - rise * 56.0;
            let d_opacity = (rise * PI).sin() * self.pose[RISE];
            let dr = 0.9 + 0.35 * (j % 3) as f32;
            let a = (j as f32 / AI_MASCOT_MOTES as f32) * TAU + t * (1.5 + 0.13 * (j % 3) as f32);
            let radius_x = 14.0 + 6.0 * (j % 3) as f32;
            let ox = CX + a.cos() * radius_x + gx * 1.2;
            let oy = CORE_Y + a.sin() * radius_x * 0.36 + (j as f32 - 3.5) * 0.9;
            let near = (a.sin() + 1.0) / 2.0;
            let o_opacity = 0.3 + 0.7 * near;
            let or = 0.9 + 1.2 * near;
            let local = PointF::new(lerp(dx, ox, swirl), lerp(dy, oy, swirl));
            let p = affine.apply(local);
            scene.motes.push((
                p.x,
                p.y,
                lerp(dr, or, swirl) * voice_swell * affine.scale_x(),
                lerp(d_opacity, o_opacity, swirl) * faint,
            ));
        }
        // Rings of sound: out when it speaks, in when it listens (`jelly.ts:768-779`).
        let inward = self.state == AiMascotState::Listening;
        for i in 0..AI_MASCOT_RINGS {
            let p = fract(t * (0.62 + self.drawn * 0.7) + i as f32 / AI_MASCOT_RINGS as f32);
            // The web clips to the body; here the radius is capped so it does not spill out.
            let r = lerp(10.0, 50.0, if inward { 1.0 - p } else { p }).min(34.0);
            let edge = (p * PI).sin();
            let centre = affine.apply(PointF::new(CX, CORE_Y));
            scene.sounds.push(EllipseStroke {
                cx: centre.x,
                cy: centre.y,
                rx: r * affine.scale_x(),
                ry: r * 0.84 * affine.scale_y(),
                rot: 0.0,
                width: 1.8,
                alpha: self.pose[RING].clamp(0.0, 1.0) * edge * (0.34 + self.drawn * 0.5),
                tone: Tone::White,
            });
        }
        // Light bouncing off the base (`jelly.ts:313`).
        let under_centre = affine.apply(PointF::new(60.0, 97.0));
        scene.under = Some(Radial {
            cx: under_centre.x,
            cy: under_centre.y,
            rx: 34.0 * affine.scale_x(),
            ry: 12.0 * affine.scale_y(),
            peak: 0.62 * 0.85,
            tone: Tone::Lit,
            falloff: 1.6,
        });
        // The highlight that slides as the body tilts (`jelly.ts:781-785`).
        let sheen_x = (-self.pose[LEAN] * 26.0 - gx * 2.6 + self.slide_x).clamp(-9.0, 9.0)
            + if still { 0.0 } else { (t * 0.35).sin() * 1.6 };
        let sheen_y = -gy * 1.6 + if still { 0.0 } else { (t * 0.27).sin() * 0.9 } + fr.up * -0.12;
        let shine_centre = affine.apply(PointF::new(40.0 + sheen_x, 45.0 + sheen_y));
        scene.shine.push(Radial {
            cx: shine_centre.x,
            cy: shine_centre.y,
            rx: 15.0 * affine.scale_x(),
            ry: 6.2 * affine.scale_y(),
            peak: self.pose[SHINE].clamp(0.0, 1.0) * 0.95,
            tone: Tone::White,
            falloff: 1.8,
        });
        let dot_centre = affine.apply(PointF::new(29.0 + sheen_x, 59.0 + sheen_y));
        scene.shine_dot = Some((
            dot_centre.x,
            dot_centre.y,
            2.6 * affine.scale_x(),
            self.pose[SHINE].clamp(0.0, 1.0) * 0.8,
        ));
        scene.alert = self.pose[ALERT];
        scene.dim = self.pose[DIM];
        self.halo_and_shadow(fr, scene, true);
    }

    fn blob_body(&self, fr: &Frame, scene: &mut Scene) {
        use key::*;
        let n = self.hull.len();
        let half_pi = FRAC_PI_2;
        let ear_rise = lerp(
            10.4 + 5.2 * self.pose[EAR_UP],
            0.0,
            smooth(0.0, 0.4, self.melt),
        );
        let ear_width = 0.175 - 0.02 * self.pose[EAR_UP];
        let ear_side = 0.68 + 0.5 * self.pose[EAR_OUT];
        let turn = self.pose[GAZE_X] * 0.12;
        let left = -half_pi - ear_side + turn;
        let right = -half_pi + ear_side + turn;
        let wobble = if self.still {
            0.0
        } else {
            0.28 + self.jiggle * 2.6 + self.drawn * 0.5
        };
        let middle_y = self.mid_y(fr);
        let mut pts = Vec::with_capacity(n);
        for i in 0..n {
            let a = self.hull.angle[i];
            let to_left = (a - left) / ear_width;
            let to_right = (a - right) / ear_width;
            let mut r = self.hull.radius[i]
                + ear_rise * ((-to_left * to_left).exp() + (-to_right * to_right).exp());
            if wobble != 0.0 {
                r += wobble
                    * (0.6 * (2.0 * a + self.time * 2.1).sin()
                        + 0.4 * (3.0 * a - self.time * 1.7).sin());
            }
            r = lerp(r, self.toward_radius(), fr.shrink);
            let local = PointF::new(CX + self.hull.cos[i] * r, middle_y + self.hull.sin[i] * r);
            pts.push(fr.matrix.apply(local));
        }
        let body = catmull(&pts);
        scene.body = Some(body.clone());
        // The blob's inner light: two soft sheens that turn inside the body (`blob.ts:599-605`).
        let spin = self.spin_t * 360.0;
        let sheen1 = rotate_point(PointF::new(84.0, 44.0), CX, BLOB_CY, spin);
        let sheen2 = rotate_point(PointF::new(34.0, 84.0), CX, BLOB_CY, spin);
        for (centre, rx, ry, alpha) in [
            (sheen1, 30.0, 19.0, self.pose[SHEEN]),
            (sheen2, 24.0, 15.0, self.pose[SHEEN] * 0.7),
        ] {
            let p = fr.matrix.apply(centre);
            scene.shine.push(Radial {
                cx: p.x,
                cy: p.y,
                rx: rx * fr.matrix.scale_x(),
                ry: ry * fr.matrix.scale_y(),
                peak: alpha.clamp(0.0, 1.0),
                tone: Tone::White,
                falloff: 1.9,
            });
        }
        // Two white rims inside the outline (`blob.ts:270-271`).
        scene.rims = vec![(body.clone(), 7.0, 0.08), (body, 2.4, 0.16)];
        scene.alert = self.pose[ALERT];
        scene.dim = self.pose[DIM];
        self.halo_and_shadow(fr, scene, false);
    }

    fn halo_and_shadow(&self, fr: &Frame, scene: &mut Scene, jelly: bool) {
        use key::*;
        let air = (fr.up / 26.0).clamp(0.0, 1.0);
        let halo = if jelly {
            (self.pose[GLOW] * self.opts.glow).clamp(0.0, 1.4)
        } else {
            self.pose[GLOW].clamp(0.0, 1.0)
        };
        let pulse = if self.still {
            0.0
        } else {
            (self.phase * 1.5).sin() * 0.025
        };
        let scale = if jelly {
            1.0 + self.drawn * 0.12 + pulse + (halo - 1.0).max(0.0) * 0.12
        } else {
            1.0 + self.drawn * 0.1
        };
        let base = if jelly { 60.0 * 1.18 } else { 60.0 * 1.14 };
        let shift = -fr.up * 0.4;
        // The alpha here is the halo's opacity; the painter multiplies by the palette's 46 / 34 %.
        scene.halo = (60.0, 60.0 + shift, base * scale, halo.clamp(0.0, 1.0));
        let (cx, cy, rx, ry, lift_base) = if jelly {
            (60.0, 83.8, 48.0, 5.4, 0.85)
        } else {
            (60.0, 91.4, 40.8, 4.2, 0.8)
        };
        let shadow_alpha = if jelly {
            (lerp(lift_base, 0.32, air) * (0.55 + 0.45 * self.opts.glow)).clamp(0.0, 1.0)
        } else {
            lerp(lift_base, 0.32, air).clamp(0.0, 1.0)
        };
        scene.shadow = (cx, cy, rx * fr.sx * (1.0 - air * 0.3), ry, shadow_alpha);
    }

    fn dots(&self, fr: &Frame, scene: &mut Scene) {
        let jelly = self.character == AiMascotCharacter::Jelly;
        let (dot_r, dot_gap, dot_y, cy) = if jelly {
            (AI_MASCOT_DOT_R, AI_MASCOT_DOT_GAP, AI_MASCOT_DOT_Y, 69.0)
        } else {
            (
                AI_MASCOT_BLOB_DOT_R,
                AI_MASCOT_BLOB_DOT_GAP,
                AI_MASCOT_BLOB_DOT_Y,
                BLOB_CY,
            )
        };
        for i in 0..3 {
            let side = i as f32 - 1.0;
            let x = lerp(CX + side * 19.0, CX + side * dot_gap, fr.spread);
            let mut y = lerp(
                cy - if side != 0.0 { 3.0 } else { 0.0 },
                dot_y - if side != 0.0 { 0.0 } else { AI_MASCOT_DOT_ARC },
                fr.spread,
            );
            let mut squash = 0.0;
            if !self.still && fr.spread > 0.01 {
                let p = fract(fr.t * AI_MASCOT_DOT_RATE - i as f32 * 0.17);
                let height = if p < 0.6 { ((p / 0.6) * PI).sin() } else { 0.0 };
                y -= height * AI_MASCOT_DOT_HOP * fr.spread * (1.0 + self.kick);
                squash = if p < 0.6 {
                    ((p / 0.6) * PI).cos().abs() * 0.14 * fr.spread
                } else {
                    -0.2 * (-(p - 0.6) * 16.0).exp() * fr.spread
                };
            }
            let r = dot_r * smooth(0.0, 0.3, self.melt);
            scene.dots.push(Dot {
                cx: x,
                cy: y,
                rx: r * (1.0 - squash * 0.7),
                ry: r * (1.0 + squash),
                tone: if i == 0 {
                    Tone::Body1
                } else if i == 1 {
                    Tone::Body2
                } else {
                    Tone::Body3
                },
            });
        }
    }

    fn beads(&self, fr: &Frame, scene: &mut Scene) {
        // Only the jelly has the white bead highlights in its face layer (`jelly.ts:329-332`);
        // the blob's markup has no beads (`blob.ts:276-292`).
        if self.character != AiMascotCharacter::Jelly || self.melt < 0.75 {
            return;
        }
        let shown = smooth(0.75, 1.0, self.melt) * 0.62;
        for i in 0..3 {
            let side = i as f32 - 1.0;
            let (dot_gap, dot_y, dot_r, cy) = if self.character == AiMascotCharacter::Jelly {
                (AI_MASCOT_DOT_GAP, AI_MASCOT_DOT_Y, AI_MASCOT_DOT_R, 69.0)
            } else {
                (
                    AI_MASCOT_BLOB_DOT_GAP,
                    AI_MASCOT_BLOB_DOT_Y,
                    AI_MASCOT_BLOB_DOT_R,
                    BLOB_CY,
                )
            };
            let x = lerp(CX + side * 19.0, CX + side * dot_gap, fr.spread);
            let y = lerp(
                cy - if side != 0.0 { 3.0 } else { 0.0 },
                dot_y - if side != 0.0 { 0.0 } else { AI_MASCOT_DOT_ARC },
                fr.spread,
            );
            let r = dot_r * smooth(0.0, 0.3, self.melt);
            scene
                .beads
                .push((x - r * 0.34, y - r * 0.42, r * 0.3, r * 0.19, shown));
        }
    }

    fn face(&self, fr: &Frame, scene: &mut Scene) {
        use key::*;
        let jelly = self.character == AiMascotCharacter::Jelly;
        let (eye_x0, eye_y0, mouth_y) = if jelly {
            (EYE_X, EYE_LINE_Y, MOUTH_Y)
        } else {
            (BLOB_EYE_X, BLOB_EYE_LINE_Y, BLOB_MOUTH_Y)
        };
        // The face rides the body, lags it and moves more than the light behind it (`jelly.ts:789-795`).
        let lag_y = if jelly { self.face_y - self.lift } else { 0.0 };
        let lag_x = if jelly { self.face_x } else { 0.0 };
        let (gaze_tx, gaze_ty) = if jelly {
            (
                self.pose[GAZE_X] * 2.6 + lag_x,
                self.pose[GAZE_Y] * 1.9 + lag_y * 0.55,
            )
        } else {
            (self.pose[GAZE_X] * 2.3, self.pose[GAZE_Y] * 1.7)
        };
        let inset = lerp(1.0, 0.7, fr.shrink);
        let features = Affine::translate(gaze_tx, gaze_ty)
            .after(fr.matrix)
            .after(Affine::scale_about(inset, CX, eye_y0));
        let close = self.blink.max(smooth(0.0, 0.3, self.melt));
        let gx = self.pose[GAZE_X];
        let gy = self.pose[GAZE_Y];
        let optical = (1.26 - ((self.opts.size - 32.0) / 96.0) * 0.26).clamp(1.0, 1.26);
        let width = self.pose[EYE_W] * optical;
        let top_lid = self.pose[EYE_TOP] * optical * (1.0 - close);
        let bottom_lid = self.pose[EYE_BOT] * optical * (1.0 - close);
        let open = smooth(3.2, 7.0, top_lid.min(bottom_lid) + 1.6) * (1.0 - close);
        let eye_x = eye_x0 + (optical - 1.0) * 4.0;
        let eye_y = eye_y0 + self.pose[EYE_Y] + gy * 2.7;

        for side_index in 0..2 {
            let side = if side_index == 1 { 1.0 } else { -1.0 };
            let x = CX + side * eye_x + gx * 3.4;
            let lens = lens(x, eye_y, width, top_lid, bottom_lid);
            let tilt = side * self.pose[EYE_TILT];
            let eye = transform_rotated(&lens, x, eye_y, tilt, &features);
            scene.eyes.push(eye);
            if jelly {
                // A gem of light low in the eye (`jelly.ts:808-815`).
                let gem_local = PointF::new(x + gx * 0.5, eye_y + bottom_lid * 0.42);
                let gem_rot = rotate_point(gem_local, x, eye_y, tilt);
                let gem = features.apply(gem_rot);
                scene.gems.push(Radial {
                    cx: gem.x,
                    cy: gem.y,
                    rx: width * 0.62 * features.scale_x() + 0.01,
                    ry: bottom_lid.max(0.0) * 0.3 * features.scale_y() + 0.01,
                    peak: open * 0.9,
                    tone: Tone::EyeGlow,
                    falloff: 0.6,
                });
            }
            // The brow (`jelly.ts:816-820`).
            let rise = eye_y
                - top_lid.max(3.0)
                - 5.0
                - if side < 0.0 {
                    self.pose[BROW] * 2.4
                } else {
                    0.0
                };
            let brow_tilt = side * self.pose[EYE_TILT] * 1.4;
            let p0 = features.apply(rotate_point(PointF::new(x - 5.0, rise), x, rise, brow_tilt));
            let p1 = features.apply(rotate_point(PointF::new(x + 5.0, rise), x, rise, brow_tilt));
            scene.brows.push(Brow {
                x0: p0.x,
                y0: p0.y,
                x1: p1.x,
                y1: p1.y,
                alpha: self.pose[BROW],
            });
            // The sparkles inside the eye (`jelly.ts:821-828`, `blob.ts:587-594`).
            let (big_dx, small_dx, big_y, small_y) = if jelly {
                (
                    -1.6 * optical + gx * 1.1,
                    1.9 * optical + gx * 0.7,
                    eye_y - top_lid * 0.46 + gy * 0.8,
                    eye_y + bottom_lid * 0.18 + gy * 0.5,
                )
            } else {
                (
                    -1.7 * optical + gx * 1.1,
                    1.9 * optical + gx * 0.7,
                    eye_y - top_lid * 0.44 + gy * 0.8,
                    eye_y + bottom_lid * 0.4 + gy * 0.5,
                )
            };
            let big = features.apply(PointF::new(x + big_dx, big_y));
            let small = features.apply(PointF::new(x + small_dx, small_y));
            scene
                .sparkles
                .push((big.x, big.y, 2.1 * features.scale_x(), open));
            scene
                .sparkles
                .push((small.x, small.y, 1.0 * features.scale_x(), open * 0.85));
            // Cheeks.
            let cheek = features.apply(PointF::new(
                CX + side * if jelly { 27.0 } else { 29.0 },
                77.0,
            ));
            scene.cheeks.push((
                cheek.x,
                cheek.y,
                if jelly { 7.6 } else { 7.4 } * features.scale_x(),
                if jelly { 4.6 } else { 4.4 } * features.scale_y(),
                self.pose[CHEEK] * if jelly { 0.9 } else { 1.0 },
            ));
        }
        let mouth = lens(
            CX + self.pose[MOUTH_X] + gx * 2.2,
            mouth_y + gy * 1.2,
            self.pose[MOUTH_W],
            self.pose[MOUTH_TOP],
            self.pose[MOUTH_BOT],
        );
        scene.mouth = Some(transform_rotated(&mouth, 0.0, 0.0, 0.0, &features));
    }

    fn zeds(&self, scene: &mut Scene, still: bool) {
        use key::*;
        let asleep = smooth(0.05, 0.16, self.pose[DIM])
            * if still || self.opts.size < 44.0 {
                0.0
            } else {
                1.0
            };
        if asleep <= 0.001 {
            return;
        }
        for i in 0..2 {
            let k = fract(self.time * 0.3 + i as f32 * 0.5);
            scene.zeds.push((
                96.0 + k * 6.0 + i as f32 * 2.0,
                40.0 - k * 26.0,
                0.62 + k * 0.62,
                asleep * (k * PI).sin(),
            ));
        }
    }

    fn stars(&self, scene: &mut Scene, still: bool) {
        let joyful = self.expression_is_happy();
        if still {
            if joyful {
                let spots = [
                    (24.0, 36.0, 3.4),
                    (97.0, 33.0, 4.4),
                    (105.0, 62.0, 2.6),
                    (16.0, 66.0, 2.4),
                ];
                for (i, (x, y, scale)) in spots.iter().enumerate() {
                    scene.stars.push((*x, *y, *scale, 0.0, 0.95, star_tone(i)));
                }
            }
            return;
        }
        for (i, spark) in self.spark.iter().enumerate() {
            if spark.life >= 1.0 {
                continue;
            }
            let k = spark.life;
            let fade = (k.clamp(0.0, 1.0) * PI).sin().powf(0.6);
            let grow = (k.min(1.0) * 1.5 * PI * 0.5).sin();
            scene.stars.push((
                spark.x,
                spark.y,
                spark.size * (0.4 + 0.9 * grow) * (1.0 - k * 0.45),
                spark.turn,
                fade,
                star_tone(i),
            ));
        }
    }
}

fn star_tone(i: usize) -> Tone {
    match i % 4 {
        1 => Tone::Lit,
        2 => Tone::Vol2,
        3 => Tone::Vol3,
        _ => Tone::White,
    }
}

fn transform_rotated(shape: &Cubic, cx: f32, cy: f32, degrees: f32, aff: &Affine) -> Cubic {
    let map = |p: PointF| aff.apply(rotate_point(p, cx, cy, degrees));
    Cubic {
        start: map(shape.start),
        curves: shape
            .curves
            .iter()
            .map(|curve| [map(curve[0]), map(curve[1]), map(curve[2])])
            .collect(),
    }
}

struct Frame {
    t: f32,
    shrink: f32,
    spread: f32,
    sx: f32,
    up: f32,
    matrix: Affine,
}

#[cfg(test)]
mod tests;
