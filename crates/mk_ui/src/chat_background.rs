//! `ChatBackground`: the living background of the chat, a `canvas` that fills its (positioned)
//! parent. The web `chat-background` (`components/chat-background/`: `engine.ts`,
//! `chat-background.css`, `audio.ts`, `element.ts`, `react.tsx` and their playground demo).
//!
//! The default `Blobs` look: two 800 px radial gradients (`primary-container` and
//! `tertiary-container`, saturated 150 %) that orbit the centre, 10 s and 15 s a turn, with a grain
//! on top (`chat-background.css:42-56,69-104,164-172`). Energy (0…1, e.g. the microphone's) speeds
//! the orbits up (`10 − 3.5·e` s and `15 − 4.5·e` s), brightens them (`.5 + .15·e`) and grows them
//! (`(1 + .1·e)·scale`) (`engine.ts:513-526`). `busy(true)` pushes it to energy 1.6 and scale 1.8
//! in 0.8 s `power2.out` and back in 0.6 s `power2.inOut` (`engine.ts:656-674`,
//! `core/timing.ts:onboarding`).
//!
//! Every web option is here: `variant`, `preset`, `colors` / `color(slot, …)`, `blobs`, `size`,
//! `blur`, `intensity`, `speed`, `grain` / `grain_strength`, `background`, `interactive`, `paused`,
//! `energy`, `scale`, plus the CSS customisation layer the demo exposes: `saturate`, `opacity`,
//! `lean`, `pattern_gap`, `pattern_size`, `pattern_color`, `surface`, `fade_duration` and
//! `change_duration` (`README.md:32-49,71-91`, `apps/playground/src/demos/chat-background/`).
//! [`ChatBackground::options`] applies a whole [`ChatBackgroundOptions`] and
//! [`ChatBackground::resolved`] reports what is in effect (`engine.ts:81-92,306-326`).
//!
//! # What GPUI cannot do, and how it is approximated
//!
//! - **Radial gradients**: gpui 0.2.2 paints solid or linear-only. Here each radial gradient is a
//!   stack of 64 concentric filled ellipses whose *composite* alpha follows the CSS ramp (solid
//!   until `--mk-chat-hold`, transparent at 70 / 72 / 100 %), so there is no visible ring or outer
//!   border (`chat-background.css:93,113,126`); see [`band_alpha`].
//! - **Grain**: the web uses an SVG `feTurbulence` with `mix-blend-mode: overlay`
//!   (`chat-background.css:164-172`). GPUI has neither turbulence nor blend modes, and
//!   `Window::paint_image` needs an `image::Frame` from a crate that is not a dependency of
//!   `mk_ui` (adding it is outside this lote's file scope). The stand-in is a fine, seeded,
//!   pseudo-random scatter of specks — uniform positions, not a grid — in the text colour at
//!   `grain_strength`.
//! - **Dots / grid mask**: the web masks the pattern with an elliptical `radial-gradient`
//!   (`chat-background.css:135-155`). The speckle/segment alpha is scaled by the same ellipse
//!   falloff, sampled per element.
//! - **`saturate(150%)`** is the Filter Effects colour matrix (`chat-background.css:49`), not an
//!   HSL tweak; see [`saturate`].
//! - **Transitions**: colour, softness, grain, fill and surface interpolate over
//!   `change_duration`; the layer opacity (energy, intensity) over `fade_duration`
//!   (`chat-background.css:95-98,179-191`). Speed/energy re-time the orbits without restarting
//!   them (the web's `playbackRate`, `engine.ts:387-392`): the phase is integrated frame by frame.
//! - **Interactive lean** listens to pointer moves over the background element itself (the web
//!   listens on the parent), so it only reacts on the background's exposed area.
//!
//! # Motion (an explicit exception to "0 frames at rest")
//!
//! The web background animates forever; so does this one **while [`ChatBackground::animate`] is on
//! (the default) and it is not paused/reduced**: it asks for frames every render and advances the
//! orbit phases. `paused(true)`, `animate(false)` or reduced motion paints a still composition and
//! asks for **zero** frames ([`motion::testing::assert_idle`]) — also `speed == 0` (the web stops
//! the orbits at playbackRate 0) and once a `busy` transition has settled. A live backdrop is the
//! one thing that has no end the component could wait for; `paused` is the web's switch for it.

use std::cell::Cell;
use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ElementId, IntoElement, PathBuilder, Pixels, RenderOnce, Rgba, SharedString,
    Styled, Window, canvas, div, fill, point, prelude::*, px, size,
};
use mk_theme::{M3Roles, Theme, rgb};

use crate::motion::{self, Tween, ease, gsap};

// ---------------------------------------------------------------------------------------------
// Web constants (`components/chat-background/*`, paths relative to `packages/motion-kit/src/`)

/// Diameter of a blob at `size = 800`; `size` is applied through the scale, as in the web
/// (`engine.ts:108`; `.mk-chat-background__layer { width: var(--mk-chat-blob-diameter) }`,
/// `chat-background.css:91`).
pub const CHAT_BACKGROUND_BASE_SIZE: f32 = 800.0;
/// Default saturation of the stage's `saturate()` filter, as a factor (`150%`,
/// `chat-background.css:49`; `README.md:81`).
pub const CHAT_BACKGROUND_SATURATE: f32 = 1.5;
/// Default saturation *option* in percent (`--mk-chat-saturate`, `customize.ts:31`).
pub const CHAT_BACKGROUND_SATURATE_PERCENT: f32 = 150.0;
/// Whole-background opacity (`--mk-chat-background-opacity` default `1`, `chat-background.css:24`).
pub const CHAT_BACKGROUND_OPACITY: f32 = 1.0;
/// Grain opacity (`--mk-chat-grain` default `.3`, `chat-background.css:170`).
pub const CHAT_BACKGROUND_GRAIN: f32 = 0.3;
/// Pattern gap of the dots / grid (`--mk-chat-pattern-gap` default `22px`,
/// `chat-background.css:139,152`).
pub const CHAT_BACKGROUND_PATTERN_GAP: f32 = 22.0;
/// Radius of a dot (`--mk-chat-pattern-size` default `1.1px`, `chat-background.css:147`).
pub const CHAT_BACKGROUND_PATTERN_SIZE: f32 = 1.1;
/// Dot colour alpha (`color-mix(in srgb, var(--mk-text) 34%, transparent)`, `chat-background.css:147`).
pub const CHAT_BACKGROUND_DOT_ALPHA: f32 = 0.34;
/// Grid line colour alpha (`color-mix(in srgb, var(--mk-text) 13%, transparent)`,
/// `chat-background.css:151`).
pub const CHAT_BACKGROUND_GRID_ALPHA: f32 = 0.13;
/// Pattern opacity (`calc(0.55 + var(--mk-chat-energy) * 0.25)`, `chat-background.css:140`).
const PATTERN_OPACITY_BASE: f32 = 0.55;
const PATTERN_OPACITY_ENERGY: f32 = 0.25;
/// How far `interactive` leans (`--mk-chat-lean` default `28px`, `chat-background.css:100-101`).
pub const CHAT_BACKGROUND_LEAN: f32 = 28.0;
/// Layer opacity at rest and per unit of energy (`paint(): 0.5 + 0.15·e`, `engine.ts:517`).
pub const CHAT_BACKGROUND_BLOB_OPACITY: f32 = 0.5;
pub const CHAT_BACKGROUND_BLOB_OPACITY_ENERGY: f32 = 0.15;
/// How much energy grows the layers (`paint(): (1 + 0.1·e)·scale`, `engine.ts:518`).
pub const CHAT_BACKGROUND_SCALE_ENERGY: f32 = 0.1;
/// Onboarding "busy" target energy and scale (`engine.ts:656-674`).
pub const CHAT_BACKGROUND_BUSY_ENERGY: f32 = 1.6;
pub const CHAT_BACKGROUND_BUSY_SCALE: f32 = 1.8;
/// Onboarding "busy" in / out durations (`core/timing.ts:onboarding`).
pub const CHAT_BACKGROUND_BUSY_ON: Duration = Duration::from_millis(800);
pub const CHAT_BACKGROUND_BUSY_OFF: Duration = Duration::from_millis(600);
/// Layer opacity transition (`--mk-chat-fade` default `1s`, `chat-background.css:96`).
pub const CHAT_BACKGROUND_FADE: Duration = Duration::from_millis(1000);
/// Colour / softness / grain / fill transition (`--mk-chat-change` default `0.7s`,
/// `chat-background.css:96-98,38`).
pub const CHAT_BACKGROUND_CHANGE: Duration = Duration::from_millis(700);
/// The web caps the orbit playback rate at 12 (`rateOf`, `engine.ts:387-392`).
const MAX_PLAYBACK_RATE: f32 = 12.0;

/// Concentric ellipses that approximate one radial gradient (see the module note). ≥ 48 so a big
/// blob has no visible step (`customize.ts`/reference screenshots); 64 leaves margin.
const RADIAL_STEPS: usize = 64;
/// Segments of one painted ellipse.
const ELLIPSE_SEGMENTS: usize = 64;
/// Circle radial gradients in the web are `farthest-corner`: the 100 % radius of a square layer is
/// half its side times √2 (`.layer background: radial-gradient(circle at center, …)`,
/// `chat-background.css:93,126`). Applying it keeps the visible blob the same size as the web.
const CIRCLE_RADIUS: f32 = std::f32::consts::SQRT_2;
/// Average area per grain speck and a hard cap for very large backgrounds.
const GRAIN_AREA_PER_SPECK: f32 = 16.0;
const GRAIN_MAX_SPECKLES: usize = 8000;
/// Alpha share of the grain strength (the web's turbulence sits at 55 % alpha under `overlay`).
const GRAIN_ALPHA_SHARE: f32 = 0.5;
/// Easing of the pointer lean, and how long it follows (`engine.ts:stepLean` lerps .09 per frame;
/// here a short `SWATCH` glide).
const LEAN_FOLLOW: Duration = Duration::from_millis(220);

/// The six looks (`type ChatBackgroundVariant`, `engine.ts:29,94`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatBackgroundVariant {
    /// Two soft spots orbiting the centre (the default).
    Blobs,
    /// Wide soft bands drifting across, slowly tilting.
    Aurora,
    /// Large gradient fields anchored around the surface that float in place.
    Mesh,
    /// Quiet dots over low glows.
    Dots,
    /// Quiet grid over low glows.
    Grid,
    /// A tonal surface with one glow that breathes with energy.
    Plain,
}

impl ChatBackgroundVariant {
    /// Every variant, in the web order (`CHAT_BACKGROUND_VARIANTS`, `engine.ts:94`).
    pub const ALL: [Self; 6] = [
        Self::Blobs,
        Self::Aurora,
        Self::Mesh,
        Self::Dots,
        Self::Grid,
        Self::Plain,
    ];

    /// Layers a variant starts with when nothing says otherwise (`VARIANT_COUNT`, `engine.ts:107`).
    pub const fn count(self) -> usize {
        match self {
            Self::Blobs | Self::Dots | Self::Grid => 2,
            Self::Aurora => 3,
            Self::Mesh => 4,
            Self::Plain => 1,
        }
    }
}

/// The named option combinations (`type ChatBackgroundPreset`, `engine.ts:30,99-105`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatBackgroundPreset {
    /// Soft blobs, slow and dim.
    Calm,
    /// Bigger, faster, more saturated blobs.
    Vivid,
    /// Aurora bands over the darkest surface.
    Night,
    /// Dots over the low surface.
    Paper,
    /// A grid over the darkest surface.
    Studio,
}

impl ChatBackgroundPreset {
    /// Every preset, in the web order (`CHAT_BACKGROUND_PRESETS`, `engine.ts:99-105`).
    pub const ALL: [Self; 5] = [
        Self::Calm,
        Self::Vivid,
        Self::Night,
        Self::Paper,
        Self::Studio,
    ];

    /// The options this preset sets (defaults, then the explicit values, win over them; every
    /// number is `engine.ts:99-105`). Colours are the M3 roles the web names, from
    /// [`Theme::m3_roles`].
    fn define(self, theme: &Theme) -> PresetDef {
        let r = theme.m3_roles();
        match self {
            // `calm: { blobs: 3, speed: .55, intensity: .85, grainStrength: .22 }`
            Self::Calm => PresetDef {
                variant: ChatBackgroundVariant::Blobs,
                blobs: 3,
                size: None,
                speed: 0.55,
                intensity: 0.85,
                grain_strength: 0.22,
                background: None,
                colors: Some(vec![
                    rgb(r.primary_container),
                    rgb(r.tertiary_container),
                    rgb(r.secondary_container),
                ]),
            },
            // `vivid: { blobs: 4, size: 900, speed: 1.6, intensity: 1.5, grainStrength: .28 }`
            Self::Vivid => PresetDef {
                variant: ChatBackgroundVariant::Blobs,
                blobs: 4,
                size: Some(900.0),
                speed: 1.6,
                intensity: 1.5,
                grain_strength: 0.28,
                background: None,
                colors: Some(vec![
                    rgb(r.primary),
                    rgb(r.tertiary),
                    rgb(r.secondary),
                    rgb(r.primary_container),
                ]),
            },
            // `night: { variant: 'aurora', blobs: 3, speed: .7, intensity: 1.1, grainStrength: .34 }`
            Self::Night => PresetDef {
                variant: ChatBackgroundVariant::Aurora,
                blobs: 3,
                size: None,
                speed: 0.7,
                intensity: 1.1,
                grain_strength: 0.34,
                background: Some(rgb(r.surface_container_lowest)),
                colors: Some(vec![rgb(r.primary), rgb(r.tertiary), rgb(r.secondary)]),
            },
            // `paper: { variant: 'dots', blobs: 2, speed: .6, intensity: .8, grainStrength: .5 }`
            Self::Paper => PresetDef {
                variant: ChatBackgroundVariant::Dots,
                blobs: 2,
                size: None,
                speed: 0.6,
                intensity: 0.8,
                grain_strength: 0.5,
                background: Some(rgb(r.surface_container_low)),
                colors: Some(vec![rgb(r.primary_container), rgb(r.tertiary_container)]),
            },
            // `studio: { variant: 'grid', blobs: 2, speed: .5, intensity: .7, grainStrength: .18 }`
            Self::Studio => PresetDef {
                variant: ChatBackgroundVariant::Grid,
                blobs: 2,
                size: None,
                speed: 0.5,
                intensity: 0.7,
                grain_strength: 0.18,
                background: Some(rgb(r.surface_container_lowest)),
                colors: Some(vec![rgb(r.primary_container), rgb(r.secondary_container)]),
            },
        }
    }
}

struct PresetDef {
    variant: ChatBackgroundVariant,
    blobs: usize,
    size: Option<f32>,
    speed: f32,
    intensity: f32,
    grain_strength: f32,
    background: Option<Rgba>,
    colors: Option<Vec<Rgba>>,
}

/// One entry of the orbit table (`ORBITS`, `engine.ts:128-134`): start angle (deg), radius (px),
/// direction (±1), seconds a turn, how much energy shortens it, size and lean depth.
#[derive(Clone, Copy)]
struct Orbit {
    a: f32,
    r: f32,
    dir: f32,
    p: f32,
    k: f32,
    s: f32,
    d: f32,
}

const ORBITS: [Orbit; 5] = [
    Orbit {
        a: 0.0,
        r: 150.0,
        dir: 1.0,
        p: 10.0,
        k: 0.35,
        s: 1.0,
        d: 1.0,
    },
    Orbit {
        a: -90.0,
        r: 120.0,
        dir: -1.0,
        p: 15.0,
        k: 0.3,
        s: 1.0,
        d: 0.6,
    },
    Orbit {
        a: 135.0,
        r: 210.0,
        dir: 1.0,
        p: 19.0,
        k: 0.3,
        s: 0.9,
        d: 1.4,
    },
    Orbit {
        a: 45.0,
        r: 100.0,
        dir: -1.0,
        p: 13.0,
        k: 0.35,
        s: 1.05,
        d: 0.8,
    },
    Orbit {
        a: -160.0,
        r: 180.0,
        dir: 1.0,
        p: 23.0,
        k: 0.3,
        s: 0.8,
        d: 1.2,
    },
];

/// One aurora band (`BANDS`, `engine.ts:136-142`): top %, base angle, seconds a pass, energy
/// factor, size, lean depth.
#[derive(Clone, Copy)]
struct Band {
    top: f32,
    a: f32,
    p: f32,
    k: f32,
    s: f32,
    d: f32,
}

const BANDS: [Band; 5] = [
    Band {
        top: 6.0,
        a: -14.0,
        p: 26.0,
        k: 0.3,
        s: 1.0,
        d: 0.6,
    },
    Band {
        top: 30.0,
        a: 8.0,
        p: 34.0,
        k: 0.3,
        s: 1.05,
        d: 1.0,
    },
    Band {
        top: 52.0,
        a: -6.0,
        p: 30.0,
        k: 0.3,
        s: 0.95,
        d: 0.8,
    },
    Band {
        top: 70.0,
        a: 12.0,
        p: 40.0,
        k: 0.3,
        s: 1.0,
        d: 1.3,
    },
    Band {
        top: 18.0,
        a: -22.0,
        p: 44.0,
        k: 0.3,
        s: 0.9,
        d: 1.1,
    },
];

/// One mesh field (`POINTS`, `engine.ts:143-150`): left %, top %, drift (px), seconds a pass,
/// energy factor, size, lean depth.
#[derive(Clone, Copy)]
struct MeshPoint {
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
    p: f32,
    k: f32,
    s: f32,
    d: f32,
}

const POINTS: [MeshPoint; 5] = [
    MeshPoint {
        x: 20.0,
        y: 18.0,
        dx: 70.0,
        dy: 50.0,
        p: 17.0,
        k: 0.3,
        s: 1.0,
        d: 1.0,
    },
    MeshPoint {
        x: 82.0,
        y: 22.0,
        dx: -60.0,
        dy: 60.0,
        p: 21.0,
        k: 0.3,
        s: 0.95,
        d: 0.7,
    },
    MeshPoint {
        x: 74.0,
        y: 86.0,
        dx: -70.0,
        dy: -45.0,
        p: 19.0,
        k: 0.3,
        s: 1.05,
        d: 1.3,
    },
    MeshPoint {
        x: 16.0,
        y: 80.0,
        dx: 55.0,
        dy: -60.0,
        p: 23.0,
        k: 0.3,
        s: 1.0,
        d: 0.9,
    },
    MeshPoint {
        x: 50.0,
        y: 52.0,
        dx: 40.0,
        dy: 40.0,
        p: 27.0,
        k: 0.3,
        s: 0.8,
        d: 0.5,
    },
];

// ---------------------------------------------------------------------------------------------
// Pure helpers (unit tested)

/// The `saturate()` filter as the Filter Effects colour matrix (`chat-background.css:49`,
/// https://drafts.fxtf.org/filter-effects/#feColorMatrixElement). `factor` 1 leaves the colour
/// alone, 0 is grayscale; the alpha is untouched. Applied to straight sRGB channels like a CSS
/// filter function.
pub fn saturate(color: Rgba, factor: f32) -> Rgba {
    if !factor.is_finite() || (factor - 1.0).abs() < 1e-6 {
        return color;
    }
    let s = factor.max(0.0);
    let (r, g, b) = (color.r, color.g, color.b);
    let m = |rr: f32, rg: f32, rb: f32, gr: f32, gg: f32, gb: f32, br: f32, bg: f32, bb: f32| {
        let out_r = rr * r + rg * g + rb * b;
        let out_g = gr * r + gg * g + gb * b;
        let out_b = br * r + bg * g + bb * b;
        (
            out_r.clamp(0.0, 1.0),
            out_g.clamp(0.0, 1.0),
            out_b.clamp(0.0, 1.0),
        )
    };
    let (r, g, b) = m(
        0.213 + 0.787 * s,
        0.715 - 0.715 * s,
        0.072 - 0.072 * s,
        0.213 - 0.213 * s,
        0.715 + 0.285 * s,
        0.072 - 0.072 * s,
        0.213 - 0.213 * s,
        0.715 - 0.715 * s,
        0.072 + 0.928 * s,
    );
    Rgba {
        r,
        g,
        b,
        a: color.a,
    }
}

/// Seconds of one orbit pass at `energy`: `max(1, base·(1 − k·e))` shortened by `speed`
/// (`rateOf` with the playback-rate cap, `engine.ts:387-392`). `INFINITY` while `speed == 0`.
pub fn orbit_seconds(base: f32, k: f32, energy: f32, speed: f32) -> f32 {
    if speed <= 0.0 {
        return f32::INFINITY;
    }
    let shortened = (base * (1.0 - k * energy.max(0.0))).max(1.0);
    let rate = (speed * base / shortened).min(MAX_PLAYBACK_RATE);
    base / rate
}

/// The layer opacity `(0.5 + 0.15·e)·intensity` (`paint()`, `engine.ts:517`).
pub fn layer_opacity(energy: f32, intensity: f32) -> f32 {
    (CHAT_BACKGROUND_BLOB_OPACITY + CHAT_BACKGROUND_BLOB_OPACITY_ENERGY * energy.max(0.0))
        * intensity
}

/// The layer scale `(1 + 0.1·e)·scale·(size / 800)` (`paint()`, `engine.ts:518`).
pub fn layer_scale(energy: f32, scale: f32, size: f32) -> f32 {
    (1.0 + CHAT_BACKGROUND_SCALE_ENERGY * energy.max(0.0))
        * scale
        * (size / CHAT_BACKGROUND_BASE_SIZE)
}

/// The `busy()` progress `0..=1` at `at`: `0.8 s` `power2.out` going busy, `0.6 s` `power2.inOut`
/// coming back (`engine.ts:656-674`, `core/timing.ts:onboarding`). `1.0` at once under reduced
/// motion or once settled.
pub fn busy_progress(started_at: Instant, going_busy: bool, at: Instant) -> f32 {
    let dur = if going_busy {
        CHAT_BACKGROUND_BUSY_ON
    } else {
        CHAT_BACKGROUND_BUSY_OFF
    };
    let t = motion::progress(started_at, dur, at);
    if going_busy {
        gsap::POWER2_OUT.solve(t)
    } else {
        gsap::POWER2_IN_OUT.solve(t)
    }
}

/// The CSS radial ramp sampled at `t` (a fraction of the gradient radius): solid until `hold`,
/// transparent from `end` (`radial-gradient(circle …, color var(--hold), transparent 70%)`,
/// `chat-background.css:93`).
fn css_radial_ramp(t: f32, hold: f32, end: f32) -> f32 {
    if end <= hold {
        return if t <= hold { 1.0 } else { 0.0 };
    }
    if t <= hold {
        1.0
    } else if t >= end {
        0.0
    } else {
        1.0 - (t - hold) / (end - hold)
    }
}

/// One ring of the approximating stack: `(radius fraction, per-ring alpha)`. The rings go from
/// `end` (the outer transparent edge) inward to `hold` (the solid core). `alpha` is the total
/// composite opacity of the gradient. The per-ring alpha is chosen so that the *product* of the
/// overlapping fills at radius `f` equals `alpha · ramp(f)` (see [`saturate`]'s neighbours in the
/// module note); this is what removes the visible steps and the outer border.
fn band_alpha(k: usize, steps: usize, hold: f32, end: f32, alpha: f32) -> (f32, f32) {
    let denom = steps.saturating_sub(1).max(1) as f32;
    let t = k as f32 / denom;
    let f = end + (hold - end) * t;
    let c = alpha * css_radial_ramp(f, hold, end);
    let c_prev = if k == 0 {
        0.0
    } else {
        let t_prev = (k - 1) as f32 / denom;
        let f_prev = end + (hold - end) * t_prev;
        alpha * css_radial_ramp(f_prev, hold, end)
    };
    let a = if c <= c_prev + 1e-6 {
        0.0
    } else if 1.0 - c_prev <= 1e-6 {
        1.0
    } else {
        (1.0 - (1.0 - c) / (1.0 - c_prev)).clamp(0.0, 1.0)
    };
    (f, a)
}

/// The composite opacity the [`band_alpha`] stack paints at normalised radius `r` (0 centre, 1 the
/// gradient radius). Used by the tests to check the ramp; the painter walks the same rings.
#[cfg(test)]
fn composite_at(r: f32, hold: f32, end: f32, steps: usize, alpha: f32) -> f32 {
    let mut product = 1.0;
    for k in 0..steps {
        let (f, a) = band_alpha(k, steps, hold, end, alpha);
        if f >= r - 1e-6 {
            product *= 1.0 - a;
        }
    }
    1.0 - product
}

/// The four colours a variant falls back to when nothing sets any (`chat-background.css:42-56`):
/// blobs / dots / grid / mesh / plain use `primary-container`, `tertiary-container`, then repeat;
/// aurora uses `primary`, `tertiary`, `secondary` and its fourth slot falls back to the second
/// (`tertiary`).
fn default_slots(roles: &M3Roles, variant: ChatBackgroundVariant) -> [Rgba; 4] {
    match variant {
        ChatBackgroundVariant::Aurora => [
            rgb(roles.primary),
            rgb(roles.tertiary),
            rgb(roles.secondary),
            rgb(roles.tertiary),
        ],
        _ => [
            rgb(roles.primary_container),
            rgb(roles.tertiary_container),
            rgb(roles.primary_container),
            rgb(roles.tertiary_container),
        ],
    }
}

/// A `0..1 → 0..1 → 0` triangle over two passes (Web Animations `direction: alternate`).
fn alternate(cycle: f32) -> f32 {
    let seg = cycle.rem_euclid(2.0);
    if seg <= 1.0 { seg } else { 2.0 - seg }
}

const TRANSPARENT: Rgba = Rgba {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.0,
};

// ---------------------------------------------------------------------------------------------
// Options

/// Every option of the background, for [`ChatBackground::options`]. All fields are `Option`; the
/// web defaults are used for the ones left `None` (`engine.ts:32-62,306-326`, `README.md:32-49`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatBackgroundOptions {
    /// Energy, 0…1 (busy reaches 1.6) (`energy`).
    pub energy: Option<f32>,
    /// Extra scale of the layers (`scale`).
    pub scale: Option<f32>,
    /// The look; explicit wins over `preset` (`variant`).
    pub variant: Option<ChatBackgroundVariant>,
    /// Named combination (`preset`).
    pub preset: Option<ChatBackgroundPreset>,
    /// One to four colours; fewer repeat by order (`colors`).
    pub colors: Option<Vec<Rgba>>,
    /// Per-slot colours, 1…4 (`--mk-chat-blob-1..4`); a set slot wins over `colors` / `preset`.
    pub slot_colors: [Option<Rgba>; 4],
    /// Layers, 1…5 (`blobs`; 2…5 documented).
    pub blobs: Option<usize>,
    /// Blob diameter in px, 200…2000 (`size`).
    pub size: Option<f32>,
    /// Edge softness, 0…1 (`blur`).
    pub blur: Option<f32>,
    /// Layer opacity multiplier, 0…2 (`intensity`).
    pub intensity: Option<f32>,
    /// Motion speed multiplier, 0…4, 0 stops it (`speed`).
    pub speed: Option<f32>,
    /// Grain on top (`grain`).
    pub grain: Option<bool>,
    /// Grain opacity, 0…1 (`grain_strength`).
    pub grain_strength: Option<f32>,
    /// Fill under the layers (`background`).
    pub background: Option<Rgba>,
    /// The composition leans towards the pointer (`interactive`).
    pub interactive: Option<bool>,
    /// Stops the motion; the composition stays (`paused`, `engine.ts:60-61`).
    pub paused: Option<bool>,
    /// Saturation of the layers in percent (`--mk-chat-saturate`, default 150).
    pub saturate: Option<f32>,
    /// Whole-background opacity, 0…1 (`--mk-chat-background-opacity`, default 1).
    pub opacity: Option<f32>,
    /// Pointer lean distance in px (`--mk-chat-lean`, default 28).
    pub lean: Option<f32>,
    /// Pattern gap in px (`--mk-chat-pattern-gap`, default 22).
    pub pattern_gap: Option<f32>,
    /// Dot radius in px (`--mk-chat-pattern-size`, default 1.1).
    pub pattern_size: Option<f32>,
    /// Pattern colour (`--mk-chat-pattern-color`; default text at 34 % / 13 %).
    pub pattern_color: Option<Rgba>,
    /// Fill of the `plain` variant (`--mk-chat-surface`, default `--mk-surface-2`).
    pub surface: Option<Rgba>,
    /// Layer opacity transition (`--mk-chat-fade`, default 1 s).
    pub fade_duration: Option<Duration>,
    /// Colour / softness / grain / fill transition (`--mk-chat-change`, default 0.7 s).
    pub change_duration: Option<Duration>,
}

/// The options in effect, as [`ChatBackground::resolved`] reports them (`engine.ts:64-79,90-92`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChatBackgroundResolved {
    pub variant: ChatBackgroundVariant,
    pub preset: Option<ChatBackgroundPreset>,
    pub blobs: usize,
    pub size: f32,
    pub blur: f32,
    pub intensity: f32,
    pub speed: f32,
    pub grain: bool,
    pub grain_strength: f32,
    pub background: Option<Rgba>,
    pub interactive: bool,
    pub paused: bool,
    /// The four effective layer colours (theme / preset / `colors` / per-slot, saturated).
    pub colors: [Rgba; 4],
    /// Saturation option in percent.
    pub saturate: f32,
    pub opacity: f32,
    pub lean: f32,
    pub pattern_gap: f32,
    pub pattern_size: f32,
    pub pattern_color: Option<Rgba>,
    pub surface: Rgba,
    pub fade_duration: Duration,
    pub change_duration: Duration,
    pub energy: f32,
    pub scale: f32,
}

// ---------------------------------------------------------------------------------------------
// Resolved options

#[derive(Clone, Copy, Debug)]
struct Resolved {
    variant: ChatBackgroundVariant,
    blobs: usize,
    size: f32,
    blur: f32,
    intensity: f32,
    speed: f32,
    grain: bool,
    grain_strength: f32,
    background: Option<Rgba>,
    colors: [Rgba; 4],
    saturate_percent: f32,
    opacity: f32,
    lean: f32,
    pattern_gap: f32,
    pattern_size: f32,
    pattern_color: Option<Rgba>,
    surface: Rgba,
    fade_duration: Duration,
    change_duration: Duration,
    paused: bool,
    interactive: bool,
}

/// The chat background element. Build it with [`ChatBackground::new`] and the setters (every web
/// option lives here), then place it first inside a positioned container:
///
/// ```ignore
/// div()
///     .relative()
///     .h(px(288.0))
///     .child(ChatBackground::new("chat-bg", &theme).energy(0.4))
///     .child(/* el chat, encima */)
/// ```
///
/// Decorative: it takes no pointer input (except the best-effort `interactive` lean).
#[derive(IntoElement)]
pub struct ChatBackground {
    id: SharedString,
    theme: Theme,
    energy: f32,
    scale: f32,
    variant: Option<ChatBackgroundVariant>,
    preset: Option<ChatBackgroundPreset>,
    colors: Option<Vec<Rgba>>,
    slot_colors: [Option<Rgba>; 4],
    blobs: Option<usize>,
    size: Option<f32>,
    blur: Option<f32>,
    intensity: Option<f32>,
    speed: Option<f32>,
    grain: Option<bool>,
    grain_strength: Option<f32>,
    background: Option<Rgba>,
    interactive: bool,
    animate: bool,
    paused: bool,
    busy: Option<bool>,
    saturate: Option<f32>,
    opacity: Option<f32>,
    lean: Option<f32>,
    pattern_gap: Option<f32>,
    pattern_size: Option<f32>,
    pattern_color: Option<Rgba>,
    surface: Option<Rgba>,
    fade_duration: Option<Duration>,
    change_duration: Option<Duration>,
}

impl ChatBackground {
    /// A background with the web defaults: `blobs`, 2 layers, 800 px, speed 1, intensity 1, grain
    /// on at 0.3, energy 0, scale 1, animating.
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            energy: 0.0,
            scale: 1.0,
            variant: None,
            preset: None,
            colors: None,
            slot_colors: [None; 4],
            blobs: None,
            size: None,
            blur: None,
            intensity: None,
            speed: None,
            grain: None,
            grain_strength: None,
            background: None,
            interactive: false,
            animate: true,
            paused: false,
            busy: None,
            saturate: None,
            opacity: None,
            lean: None,
            pattern_gap: None,
            pattern_size: None,
            pattern_color: None,
            surface: None,
            fade_duration: None,
            change_duration: None,
        }
    }

    /// The energy `0..=1` (the microphone's, e.g.; `busy` reaches 1.6). Drives the orbits' speed,
    /// their opacity and their size (`engine.ts:513-526`).
    pub fn energy(mut self, energy: f32) -> Self {
        self.energy = energy;
        self
    }

    /// Extra scale of the layers; `busy(true)` takes it to 1.8 (`engine.ts:518,656-674`).
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    /// The look; explicit wins over a [`ChatBackground::preset`].
    pub fn variant(mut self, variant: ChatBackgroundVariant) -> Self {
        self.variant = Some(variant);
        self
    }

    /// A named combination of options; anything set explicitly wins over it
    /// (`engine.ts:99-105,306-326`).
    pub fn preset(mut self, preset: ChatBackgroundPreset) -> Self {
        self.preset = Some(preset);
        self
    }

    /// One to four colours; fewer repeat by order (`engine.ts:250,599-605`).
    pub fn colors(mut self, colors: impl IntoIterator<Item = Rgba>) -> Self {
        let list: Vec<Rgba> = colors.into_iter().collect();
        self.colors = if list.is_empty() { None } else { Some(list) };
        self
    }

    /// Fixes one layer's colour (`1..=4`, the web's `--mk-chat-blob-1..4`; `engine.ts:600-604`).
    /// Slots left unset follow the theme / preset / [`ChatBackground::colors`].
    pub fn color(mut self, slot: usize, color: Rgba) -> Self {
        let index = slot.clamp(1, 4) - 1;
        self.slot_colors[index] = Some(color);
        self
    }

    /// Layers, 2…5 (clamped; `plain` is always 1). Default depends on the variant
    /// (`VARIANT_COUNT`, `engine.ts:107`).
    pub fn blobs(mut self, blobs: usize) -> Self {
        self.blobs = Some(blobs);
        self
    }

    /// Diameter of a blob in px (`size` option, 200…2000; the other variants scale with it).
    pub fn size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }

    /// Softness of the edge, 0 (crisp) … 1 (as soft as it gets). It is the gradient's plateau
    /// (`--mk-chat-hold`), not a blur filter (`engine.ts:610-613`).
    pub fn blur(mut self, blur: f32) -> Self {
        self.blur = Some(blur);
        self
    }

    /// Opacity multiplier of the layers, 0…2 (`intensity` option).
    pub fn intensity(mut self, intensity: f32) -> Self {
        self.intensity = Some(intensity);
        self
    }

    /// Speed multiplier of the motion, 0…4 (0 stops it) (`speed` option).
    pub fn speed(mut self, speed: f32) -> Self {
        self.speed = Some(speed);
        self
    }

    /// Grain on top (default on, `grain` option).
    pub fn grain(mut self, grain: bool) -> Self {
        self.grain = Some(grain);
        self
    }

    /// Grain opacity, 0…1 (default 0.3, `grain-strength`).
    pub fn grain_strength(mut self, strength: f32) -> Self {
        self.grain_strength = Some(strength);
        self
    }

    /// Fill under the layers (`background` option, `engine.ts:606-609`).
    pub fn background(mut self, background: Rgba) -> Self {
        self.background = Some(background);
        self
    }

    /// The composition leans towards the pointer (`interactive` option). Best effort: it listens on
    /// the background itself, so it reacts over the area the chat content leaves exposed.
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    /// Whether the background moves at all. On by default, as in the web; `false` paints the still
    /// composition and asks for no frames (see the module note). Reduced motion has the same
    /// effect.
    pub fn animate(mut self, animate: bool) -> Self {
        self.animate = animate;
        self
    }

    /// Stops the motion and keeps the composition where it is (`paused` option, `engine.ts:60-61`).
    /// Unlike [`ChatBackground::animate`]`(false)` (which is the desktop-only still switch), this is
    /// the web setting; both ask for zero frames while on.
    pub fn paused(mut self, paused: bool) -> Self {
        self.paused = paused;
        self
    }

    /// The onboarding "busy" state: energy 1.6 / scale 1.8 in 0.8 s `power2.out`, and back in 0.6 s
    /// `power2.inOut` (`engine.ts:656-674`). Omit it to drive `energy` / `scale` directly.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = Some(busy);
        self
    }

    /// Saturation of the layers in percent (default 150, `--mk-chat-saturate`, `customize.ts:31`).
    /// It is the CSS `saturate()` filter; `plain` ignores it (`chat-background.css:62-67`).
    pub fn saturate(mut self, percent: f32) -> Self {
        self.saturate = Some(percent);
        self
    }

    /// Opacity of the whole background, 0…1 (`--mk-chat-background-opacity`, `chat-background.css:24`).
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = Some(opacity);
        self
    }

    /// How far `interactive` leans, in px (default 28, `--mk-chat-lean`, `chat-background.css:100`).
    pub fn lean(mut self, lean: f32) -> Self {
        self.lean = Some(lean);
        self
    }

    /// Gap of the dots / grid in px (default 22, `--mk-chat-pattern-gap`).
    pub fn pattern_gap(mut self, gap: f32) -> Self {
        self.pattern_gap = Some(gap);
        self
    }

    /// Radius of each dot in px (default 1.1, `--mk-chat-pattern-size`).
    pub fn pattern_size(mut self, size: f32) -> Self {
        self.pattern_size = Some(size);
        self
    }

    /// Colour of the dots / grid (`--mk-chat-pattern-color`; by default the theme's text at 34 %
    /// for dots and 13 % for the grid, `chat-background.css:147-151`).
    pub fn pattern_color(mut self, color: Rgba) -> Self {
        self.pattern_color = Some(color);
        self
    }

    /// Fill of the `plain` variant (default `--mk-surface-2`,
    /// `chat-background.css:62-67`, `tokens.css:166`).
    pub fn surface(mut self, surface: Rgba) -> Self {
        self.surface = Some(surface);
        self
    }

    /// Layer opacity transition, i.e. how energy / intensity fades (`--mk-chat-fade`, default 1 s).
    pub fn fade_duration(mut self, duration: Duration) -> Self {
        self.fade_duration = Some(duration);
        self
    }

    /// Colour / softness / grain / fill transition (`--mk-chat-change`, default 0.7 s).
    pub fn change_duration(mut self, duration: Duration) -> Self {
        self.change_duration = Some(duration);
        self
    }

    /// Applies a whole [`ChatBackgroundOptions`]; every `Some` field is taken, the rest untouched.
    pub fn options(mut self, options: ChatBackgroundOptions) -> Self {
        let ChatBackgroundOptions {
            energy,
            scale,
            variant,
            preset,
            colors,
            slot_colors,
            blobs,
            size,
            blur,
            intensity,
            speed,
            grain,
            grain_strength,
            background,
            interactive,
            paused,
            saturate,
            opacity,
            lean,
            pattern_gap,
            pattern_size,
            pattern_color,
            surface,
            fade_duration,
            change_duration,
        } = options;
        if let Some(v) = energy {
            self.energy = v;
        }
        if let Some(v) = scale {
            self.scale = v;
        }
        if let Some(v) = variant {
            self.variant = Some(v);
        }
        if let Some(v) = preset {
            self.preset = Some(v);
        }
        if let Some(v) = colors {
            self.colors = if v.is_empty() { None } else { Some(v) };
        }
        for (i, color) in slot_colors.into_iter().enumerate() {
            if let Some(color) = color {
                self.slot_colors[i] = Some(color);
            }
        }
        if let Some(v) = blobs {
            self.blobs = Some(v);
        }
        if let Some(v) = size {
            self.size = Some(v);
        }
        if let Some(v) = blur {
            self.blur = Some(v);
        }
        if let Some(v) = intensity {
            self.intensity = Some(v);
        }
        if let Some(v) = speed {
            self.speed = Some(v);
        }
        if let Some(v) = grain {
            self.grain = Some(v);
        }
        if let Some(v) = grain_strength {
            self.grain_strength = Some(v);
        }
        if let Some(v) = background {
            self.background = Some(v);
        }
        if let Some(v) = interactive {
            self.interactive = v;
        }
        if let Some(v) = paused {
            self.paused = v;
        }
        if let Some(v) = saturate {
            self.saturate = Some(v);
        }
        if let Some(v) = opacity {
            self.opacity = Some(v);
        }
        if let Some(v) = lean {
            self.lean = Some(v);
        }
        if let Some(v) = pattern_gap {
            self.pattern_gap = Some(v);
        }
        if let Some(v) = pattern_size {
            self.pattern_size = Some(v);
        }
        if let Some(v) = pattern_color {
            self.pattern_color = Some(v);
        }
        if let Some(v) = surface {
            self.surface = Some(v);
        }
        if let Some(v) = fade_duration {
            self.fade_duration = Some(v);
        }
        if let Some(v) = change_duration {
            self.change_duration = Some(v);
        }
        self
    }

    /// The options in effect (defaults, preset and explicit values merged; the web's
    /// `instance.options`, `engine.ts:64-79,681-683`).
    pub fn resolved(&self) -> ChatBackgroundResolved {
        let r = self.resolve();
        ChatBackgroundResolved {
            variant: r.variant,
            preset: self.preset,
            blobs: r.blobs,
            size: r.size,
            blur: r.blur,
            intensity: r.intensity,
            speed: r.speed,
            grain: r.grain,
            grain_strength: r.grain_strength,
            background: r.background,
            interactive: r.interactive,
            paused: r.paused,
            colors: r.colors,
            saturate: r.saturate_percent,
            opacity: r.opacity,
            lean: r.lean,
            pattern_gap: r.pattern_gap,
            pattern_size: r.pattern_size,
            pattern_color: r.pattern_color,
            surface: r.surface,
            fade_duration: r.fade_duration,
            change_duration: r.change_duration,
            energy: self.energy,
            scale: self.scale,
        }
    }

    fn resolve(&self) -> Resolved {
        let preset = self.preset.map(|p| p.define(&self.theme));
        let variant = self
            .variant
            .or_else(|| preset.as_ref().map(|p| p.variant))
            .unwrap_or(ChatBackgroundVariant::Blobs);
        let preset_blobs = preset.as_ref().map(|p| p.blobs);
        let blobs = if variant == ChatBackgroundVariant::Plain {
            1
        } else {
            self.blobs
                .or(preset_blobs)
                .unwrap_or_else(|| variant.count())
                .clamp(2, 5)
        };
        let size = self
            .size
            .or_else(|| preset.as_ref().and_then(|p| p.size))
            .unwrap_or(CHAT_BACKGROUND_BASE_SIZE)
            .clamp(200.0, 2000.0);
        let speed = self
            .speed
            .or_else(|| preset.as_ref().map(|p| p.speed))
            .unwrap_or(1.0)
            .clamp(0.0, 4.0);
        let intensity = self
            .intensity
            .or_else(|| preset.as_ref().map(|p| p.intensity))
            .unwrap_or(1.0)
            .clamp(0.0, 2.0);
        let blur = self.blur.unwrap_or(1.0).clamp(0.0, 1.0);
        let grain = self.grain.unwrap_or(true);
        let grain_strength = self
            .grain_strength
            .or_else(|| preset.as_ref().map(|p| p.grain_strength))
            .unwrap_or(CHAT_BACKGROUND_GRAIN)
            .clamp(0.0, 1.0);
        let background = self
            .background
            .or_else(|| preset.as_ref().and_then(|p| p.background));
        let roles = self.theme.m3_roles();
        let base: [Rgba; 4] = match self
            .colors
            .clone()
            .or_else(|| preset.as_ref().and_then(|p| p.colors.clone()))
        {
            Some(list) if !list.is_empty() => std::array::from_fn(|i| list[i % list.len()]),
            _ => default_slots(&roles, variant),
        };
        let saturate_percent = self
            .saturate
            .unwrap_or(CHAT_BACKGROUND_SATURATE_PERCENT)
            .clamp(0.0, 1000.0);
        // `plain` sets `filter: none` on its stage, so its colours are not saturated
        // (`chat-background.css:62-67`).
        let factor = if variant == ChatBackgroundVariant::Plain {
            1.0
        } else {
            saturate_percent / 100.0
        };
        let colors: [Rgba; 4] =
            std::array::from_fn(|i| saturate(self.slot_colors[i].unwrap_or(base[i]), factor));
        let surface = self
            .surface
            .unwrap_or_else(|| rgb(roles.surface_container_low));
        Resolved {
            variant,
            blobs,
            size,
            blur,
            intensity,
            speed,
            grain,
            grain_strength,
            background,
            colors,
            saturate_percent,
            opacity: self
                .opacity
                .unwrap_or(CHAT_BACKGROUND_OPACITY)
                .clamp(0.0, 1.0),
            lean: self.lean.unwrap_or(CHAT_BACKGROUND_LEAN).clamp(0.0, 200.0),
            pattern_gap: self
                .pattern_gap
                .unwrap_or(CHAT_BACKGROUND_PATTERN_GAP)
                .clamp(1.0, 200.0),
            pattern_size: self
                .pattern_size
                .unwrap_or(CHAT_BACKGROUND_PATTERN_SIZE)
                .clamp(0.0, 100.0),
            pattern_color: self.pattern_color,
            surface,
            fade_duration: self.fade_duration.unwrap_or(CHAT_BACKGROUND_FADE),
            change_duration: self.change_duration.unwrap_or(CHAT_BACKGROUND_CHANGE),
            paused: self.paused,
            interactive: self.interactive,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Per-window state (the orbital clock, the busy transition, the pointer lean, the live tweens)

struct ChatState {
    /// Orbit phase of each of the five slots, in cycles (`0..1`). Integrated frame by frame so a
    /// speed / energy change re-times the orbit without restarting it (the web's `playbackRate`).
    phase: [f32; 5],
    last: Instant,
    shown_energy: f32,
    shown_scale: f32,
    busy_target: bool,
    busy_going: bool,
    busy_start: Option<Instant>,
    busy_from_energy: f32,
    busy_from_scale: f32,
    lean_x: Tween<f32>,
    lean_y: Tween<f32>,
    colors: [Tween<Rgba>; 4],
    size: Tween<f32>,
    blur: Tween<f32>,
    background: Tween<Rgba>,
    surface: Tween<Rgba>,
    grain: Tween<f32>,
    layer_alpha: Tween<f32>,
    plain_alpha: Tween<f32>,
}

impl ChatState {
    fn new(at: Instant, cfg: &Resolved, energy: f32, scale: f32) -> Self {
        Self {
            phase: [0.0; 5],
            last: at,
            shown_energy: energy,
            shown_scale: scale,
            busy_target: false,
            busy_going: false,
            busy_start: None,
            busy_from_energy: energy,
            busy_from_scale: scale,
            lean_x: Tween::new(0.0),
            lean_y: Tween::new(0.0),
            colors: cfg.colors.map(Tween::new),
            size: Tween::new(cfg.size),
            blur: Tween::new(cfg.blur),
            background: Tween::new(cfg.background.unwrap_or(TRANSPARENT)),
            surface: Tween::new(cfg.surface),
            grain: Tween::new(if cfg.grain { cfg.grain_strength } else { 0.0 }),
            layer_alpha: Tween::new(layer_opacity(energy, cfg.intensity)),
            plain_alpha: Tween::new(
                energy.clamp(0.0, CHAT_BACKGROUND_BUSY_ENERGY) * 0.5 * cfg.intensity,
            ),
        }
    }

    /// Advances the clocks: always records `at` (so a pause does not produce a jump on resume) and
    /// integrates the orbit phases when `moving`.
    fn tick_clock(
        &mut self,
        variant: ChatBackgroundVariant,
        energy: f32,
        speed: f32,
        at: Instant,
        moving: bool,
    ) {
        let dt = at
            .saturating_duration_since(self.last)
            .as_secs_f32()
            .min(0.1);
        self.last = at;
        if !moving || speed <= 0.0 {
            return;
        }
        for i in 0..5 {
            let (p, k) = match variant {
                ChatBackgroundVariant::Aurora => (BANDS[i].p, BANDS[i].k),
                ChatBackgroundVariant::Mesh => (POINTS[i].p, POINTS[i].k),
                ChatBackgroundVariant::Plain => (12.0, 0.3),
                _ => (ORBITS[i].p, ORBITS[i].k),
            };
            let period = orbit_seconds(p, k, energy, speed);
            if period.is_finite() && period > 0.0 {
                self.phase[i] = (self.phase[i] + dt / period).rem_euclid(1.0);
            }
        }
    }

    /// The onboarding busy tween; returns the energy / scale painted now and whether it is moving.
    fn update_busy(
        &mut self,
        request: Option<bool>,
        external_energy: f32,
        external_scale: f32,
        at: Instant,
        animates: bool,
    ) -> (f32, f32, bool) {
        if let Some(request) = request
            && self.busy_target != request
        {
            self.busy_from_energy = self.shown_energy;
            self.busy_from_scale = self.shown_scale;
            self.busy_target = request;
            self.busy_going = request;
            self.busy_start = Some(at);
        }
        let mut running = false;
        let (energy, scale) = if let Some(start) = self.busy_start {
            let going = self.busy_going;
            // Leaving busy returns to the energy / scale the host passes (the web tweens back to
            // 0 and waits for the next `setEnergy`; a declarative builder already carries it).
            let target_energy = if going {
                CHAT_BACKGROUND_BUSY_ENERGY
            } else {
                external_energy
            };
            let target_scale = if going {
                CHAT_BACKGROUND_BUSY_SCALE
            } else {
                external_scale
            };
            if animates {
                let p = busy_progress(start, going, at);
                let dur = if going {
                    CHAT_BACKGROUND_BUSY_ON
                } else {
                    CHAT_BACKGROUND_BUSY_OFF
                };
                if at.saturating_duration_since(start) >= dur {
                    self.busy_start = None;
                } else {
                    running = true;
                }
                (
                    self.busy_from_energy + (target_energy - self.busy_from_energy) * p,
                    self.busy_from_scale + (target_scale - self.busy_from_scale) * p,
                )
            } else {
                self.busy_start = None;
                (target_energy, target_scale)
            }
        } else if request == Some(true) && self.busy_target {
            // Settled `busy`: hold its target (the web leaves `state.energy` at 1.6).
            (CHAT_BACKGROUND_BUSY_ENERGY, CHAT_BACKGROUND_BUSY_SCALE)
        } else {
            (external_energy, external_scale)
        };
        self.shown_energy = energy;
        self.shown_scale = scale;
        (energy, scale, running)
    }

    /// Retargets the live tweens. `transition` is false while paused / reduced, where the web's
    /// transitions would not run either (we snap so the still composition is up to date).
    fn retarget(&mut self, cfg: &Resolved, energy: f32, at: Instant, transition: bool) {
        let change = cfg.change_duration;
        let fade = cfg.fade_duration;
        let background = cfg.background.unwrap_or(TRANSPARENT);
        let grain = if cfg.grain { cfg.grain_strength } else { 0.0 };
        let layer_alpha = layer_opacity(energy, cfg.intensity);
        let plain_alpha = energy.clamp(0.0, CHAT_BACKGROUND_BUSY_ENERGY) * 0.5 * cfg.intensity;
        if transition {
            for (tween, target) in self.colors.iter_mut().zip(cfg.colors) {
                tween.to_at(target, change, ease::FLOW, at);
            }
            // `size` uses the web's 0.7 s `swatch` tween (`engine.ts:619-623`); the default
            // `change_duration` is that same 0.7 s.
            self.size.to_at(cfg.size, change, ease::SWATCH, at);
            self.blur.to_at(cfg.blur, change, ease::FLOW, at);
            self.background.to_at(background, change, ease::FLOW, at);
            self.surface.to_at(cfg.surface, change, ease::FLOW, at);
            self.grain.to_at(grain, change, ease::FLOW, at);
            self.layer_alpha.to_at(layer_alpha, fade, ease::FLOW, at);
            self.plain_alpha.to_at(plain_alpha, fade, ease::FLOW, at);
        } else {
            for (tween, target) in self.colors.iter_mut().zip(cfg.colors) {
                tween.set(target);
            }
            self.size.set(cfg.size);
            self.blur.set(cfg.blur);
            self.background.set(background);
            self.surface.set(cfg.surface);
            self.grain.set(grain);
            self.layer_alpha.set(layer_alpha);
            self.plain_alpha.set(plain_alpha);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Painting

/// Everything one frame of the canvas needs (moved into the paint closure).
#[derive(Clone, Copy)]
struct StageData {
    variant: ChatBackgroundVariant,
    energy: f32,
    variant_energy: f32,
    /// Composite layer opacity `(0.5 + 0.15·e)·intensity` (tweened over `fade_duration`).
    alpha_base: f32,
    /// `plain`'s own glow opacity (`energy · 0.5 · intensity`, tweened too).
    plain_alpha: f32,
    base_scale: f32,
    size: f32,
    hold: f32,
    colors: [Rgba; 4],
    blobs: usize,
    phase: [f32; 5],
    /// Pointer lean, normalised `-1..=1`.
    lean: (f32, f32),
    /// Pointer lean distance in px (`--mk-chat-lean`).
    lean_px: f32,
    background: Rgba,
    grain: f32,
    text: Rgba,
    surface: Rgba,
    pattern_gap: f32,
    pattern_size: f32,
    pattern_color: Option<Rgba>,
}

/// One radial gradient approximated by concentric ellipses (see the module note).
#[derive(Clone, Copy)]
struct Radial {
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    angle: f32,
    color: Rgba,
    alpha: f32,
    /// Fraction of the radius that stays at full alpha (`--mk-chat-hold`).
    hold: f32,
    /// Fraction of the radius where the gradient reaches transparent (0.70 / 0.72 / 1.0).
    end: f32,
}

fn paint_stage(window: &mut Window, bounds: Bounds<Pixels>, d: &StageData) {
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    if d.background.a > 0.001 {
        window.paint_quad(fill(bounds, d.background));
    }
    match d.variant {
        ChatBackgroundVariant::Plain => paint_plain(window, ox, oy, w, h, d),
        ChatBackgroundVariant::Aurora => paint_aurora(window, ox, oy, w, h, d),
        ChatBackgroundVariant::Mesh => paint_mesh(window, ox, oy, w, h, d),
        ChatBackgroundVariant::Blobs => paint_orbits(window, ox, oy, w, h, d, 1.0),
        ChatBackgroundVariant::Dots => {
            paint_orbits(window, ox, oy, w, h, d, 0.8);
            paint_dots(window, ox, oy, w, h, d);
        }
        ChatBackgroundVariant::Grid => {
            paint_orbits(window, ox, oy, w, h, d, 0.8);
            paint_grid(window, ox, oy, w, h, d);
        }
    }
    if d.grain > 0.001 {
        paint_grain(window, ox, oy, w, h, d.text, d.grain);
    }
}

fn scale_prop(d: &StageData) -> f32 {
    layer_scale(d.energy, d.base_scale, d.size)
}

fn alpha_of(d: &StageData, factor: f32) -> f32 {
    d.alpha_base.max(0.0) * factor
}

/// Blobs / dots / grid glows: `ORBITS` rotate around the stage centre.
fn paint_orbits(window: &mut Window, ox: f32, oy: f32, w: f32, h: f32, d: &StageData, factor: f32) {
    let scale = scale_prop(d);
    let alpha = alpha_of(d, factor);
    if alpha <= 0.002 {
        return;
    }
    let radius = CHAT_BACKGROUND_BASE_SIZE * 0.5 * scale * CIRCLE_RADIUS;
    for i in 0..d.blobs {
        let o = ORBITS[i % ORBITS.len()];
        let angle = o.a * (TAU / 360.0) + o.dir * TAU * d.phase[i % 5];
        let cx = ox + w * 0.5 + o.r * angle.cos() + d.lean.0 * d.lean_px * o.d;
        let cy = oy + h * 0.5 + o.r * angle.sin() + d.lean.1 * d.lean_px * o.d;
        paint_radial(
            window,
            Radial {
                cx,
                cy,
                rx: radius * o.s,
                ry: radius * o.s,
                angle: 0.0,
                color: d.colors[i % 4],
                alpha,
                hold: d.hold,
                end: 0.70,
            },
        );
    }
}

/// Aurora: wide bands drifting and tilting (`planOf` + `.stage[data-mk-variant='aurora']`,
/// `engine.ts:155-167`, `chat-background.css:106-117`).
fn paint_aurora(window: &mut Window, ox: f32, oy: f32, w: f32, h: f32, d: &StageData) {
    let scale = scale_prop(d);
    let alpha = alpha_of(d, 1.05);
    if alpha <= 0.002 {
        return;
    }
    let band_h = 0.42 * h;
    for i in 0..d.blobs {
        let b = BANDS[i % BANDS.len()];
        let phi = ease::IN_OUT.solve(alternate(d.phase[i % 5]));
        let cx = ox + w * 0.5 + d.lean.0 * d.lean_px * b.d + (-0.14 + 0.28 * phi) * 1.5 * w;
        let cy = oy + (b.top / 100.0) * h + band_h * 0.5 + d.lean.1 * d.lean_px * b.d;
        let rx = (0.75 * w) * scale * b.s;
        let ry = (band_h * 0.5) * (scale + d.variant_energy * 0.2) * b.s * (0.9 + 0.22 * phi);
        let angle = ((b.a - 3.0) + 6.0 * phi) * (TAU / 360.0);
        paint_radial(
            window,
            Radial {
                cx,
                cy,
                rx,
                ry,
                angle,
                color: d.colors[i % 4],
                alpha,
                hold: d.hold,
                end: 1.0,
            },
        );
    }
}

/// Mesh: big fields anchored around the surface that float in place (`planOf` mesh branch,
/// `engine.ts:168-179`, `chat-background.css:58-60,119-128`).
fn paint_mesh(window: &mut Window, ox: f32, oy: f32, w: f32, h: f32, d: &StageData) {
    // `.stage[data-mk-variant='mesh']` background gradient.
    paint_radial(
        window,
        Radial {
            cx: ox + w * 0.5,
            cy: oy,
            rx: 1.2 * w,
            ry: 1.0 * h,
            angle: 0.0,
            color: d.colors[0],
            alpha: 0.22,
            hold: 0.0,
            end: 0.80,
        },
    );
    let scale = scale_prop(d);
    let alpha = alpha_of(d, 1.05);
    if alpha <= 0.002 {
        return;
    }
    let base_radius = CHAT_BACKGROUND_BASE_SIZE * 0.9 * 0.5 * CIRCLE_RADIUS;
    for i in 0..d.blobs {
        let m = POINTS[i % POINTS.len()];
        let phi = ease::IN_OUT.solve(alternate(d.phase[i % 5]));
        let drift = |start: f32, end: f32| start + (end - start) * phi;
        let cx = ox + w * (m.x / 100.0) + drift(-m.dx, m.dx) + d.lean.0 * d.lean_px * m.d;
        let cy = oy + h * (m.y / 100.0) + drift(-m.dy, m.dy) + d.lean.1 * d.lean_px * m.d;
        let radius = base_radius * scale * m.s * (0.94 + 0.16 * phi);
        paint_radial(
            window,
            Radial {
                cx,
                cy,
                rx: radius,
                ry: radius,
                angle: 0.0,
                color: d.colors[i % 4],
                alpha,
                hold: d.hold,
                end: 0.72,
            },
        );
    }
}

/// Plain: a tonal surface with one glow that breathes with energy (`chat-background.css:62-67,157-162`).
fn paint_plain(window: &mut Window, ox: f32, oy: f32, w: f32, h: f32, d: &StageData) {
    window.paint_quad(fill(
        Bounds::new(point(px(ox), px(oy)), size(px(w), px(h))),
        d.surface,
    ));
    // `radial-gradient(110% 80% at 50% -10%, color-mix(c1 22%, transparent), transparent 75%)`.
    paint_radial(
        window,
        Radial {
            cx: ox + w * 0.5,
            cy: oy - h * 0.10,
            rx: 1.1 * w,
            ry: 0.8 * h,
            angle: 0.0,
            color: d.colors[0],
            alpha: 0.22,
            hold: 0.0,
            end: 0.75,
        },
    );
    let scale = scale_prop(d);
    let phi = ease::IN_OUT.solve(alternate(d.phase[0]));
    let radius = CHAT_BACKGROUND_BASE_SIZE * 0.5 * scale * CIRCLE_RADIUS * (0.92 + 0.16 * phi);
    let alpha = d.plain_alpha;
    paint_radial(
        window,
        Radial {
            cx: ox + w * 0.5 + d.lean.0 * d.lean_px * 0.5,
            cy: oy + h * 0.5 + d.lean.1 * d.lean_px * 0.5,
            rx: radius,
            ry: radius,
            angle: 0.0,
            color: d.colors[0],
            alpha,
            hold: d.hold,
            end: 0.70,
        },
    );
}

/// The colour and alpha of a pattern element: the explicit `--mk-chat-pattern-color`, or the text
/// colour at the dots / grid default alpha (`chat-background.css:146-155`).
fn pattern_color(d: &StageData, default_alpha: f32) -> Rgba {
    match d.pattern_color {
        Some(color) => color,
        None => {
            let mut color = d.text;
            color.a = default_alpha;
            color
        }
    }
}

/// Dots: one speckle per `pattern-gap` cell, faded by the elliptical mask
/// (`.pattern[data-pattern='dots']`, `chat-background.css:146-148`).
fn paint_dots(window: &mut Window, ox: f32, oy: f32, w: f32, h: f32, d: &StageData) {
    let gap = d.pattern_gap.max(1.0);
    let opacity = PATTERN_OPACITY_BASE + PATTERN_OPACITY_ENERGY * d.variant_energy;
    let color = pattern_color(d, CHAT_BACKGROUND_DOT_ALPHA);
    if color.a * opacity <= 0.001 {
        return;
    }
    let shift_x = d.lean.0 * d.lean_px * 0.3;
    let shift_y = d.lean.1 * d.lean_px * 0.3;
    let cols = (w / gap).ceil() as usize + 1;
    let rows = (h / gap).ceil() as usize + 1;
    let off_x = (w % gap) * 0.5;
    let off_y = (h % gap) * 0.5;
    for row in 0..rows {
        let y = off_y + row as f32 * gap;
        for col in 0..cols {
            let x = off_x + col as f32 * gap;
            let mask = pattern_mask(x, y, w, h);
            if mask <= 0.001 {
                continue;
            }
            let mut paint = color;
            paint.a = color.a * opacity * mask;
            crate::paint::paint_disc(
                window,
                ox + x + shift_x,
                oy + y + shift_y,
                d.pattern_size,
                paint,
            );
        }
    }
}

/// Grid: 1 px lines every `1.4 · pattern-gap`, each short segment faded by the elliptical mask
/// (`.pattern[data-pattern='grid']`, `chat-background.css:150-155`).
fn paint_grid(window: &mut Window, ox: f32, oy: f32, w: f32, h: f32, d: &StageData) {
    let gap = d.pattern_gap.max(1.0) * 1.4;
    let opacity = PATTERN_OPACITY_BASE + PATTERN_OPACITY_ENERGY * d.variant_energy;
    let color = pattern_color(d, CHAT_BACKGROUND_GRID_ALPHA);
    if color.a * opacity <= 0.001 {
        return;
    }
    let shift_x = d.lean.0 * d.lean_px * 0.3;
    let shift_y = d.lean.1 * d.lean_px * 0.3;
    let seg = 14.0;
    let line = |x0: f32, y0: f32, x1: f32, y1: f32, mid: (f32, f32), window: &mut Window| {
        let mask = pattern_mask(mid.0, mid.1, w, h);
        if mask <= 0.001 {
            return;
        }
        let mut paint = color;
        paint.a = color.a * opacity * mask;
        let bounds = Bounds::new(
            point(px(ox + x0.min(x1) + shift_x), px(oy + y0.min(y1) + shift_y)),
            size(px((x1 - x0).abs().max(1.0)), px((y1 - y0).abs().max(1.0))),
        );
        window.paint_quad(fill(bounds, paint));
    };
    let cols = (w / gap).ceil() as usize + 1;
    let off_x = (w % gap) * 0.5;
    for col in 0..cols {
        let x = off_x + col as f32 * gap;
        let mut y = 0.0;
        while y < h {
            let y1 = (y + seg).min(h);
            line(x, y, x, y1, (x, (y + y1) * 0.5), window);
            y = y1;
        }
    }
    let rows = (h / gap).ceil() as usize + 1;
    let off_y = (h % gap) * 0.5;
    for row in 0..rows {
        let y = off_y + row as f32 * gap;
        let mut x = 0.0;
        while x < w {
            let x1 = (x + seg).min(w);
            line(x, y, x1, y, ((x + x1) * 0.5, y), window);
            x = x1;
        }
    }
}

/// The elliptical mask of the pattern (`radial-gradient(ellipse 90% 80% at 50% 45%, #000 25%,
/// transparent 100%)`, `chat-background.css:141-142`). `0..=1`.
fn pattern_mask(x: f32, y: f32, w: f32, h: f32) -> f32 {
    if w <= 0.0 || h <= 0.0 {
        return 0.0;
    }
    let nx = (x - w * 0.5) / (0.9 * w);
    let ny = (y - h * 0.45) / (0.8 * h);
    let d = (nx * nx + ny * ny).sqrt();
    if d <= 0.25 {
        1.0
    } else if d >= 1.0 {
        0.0
    } else {
        1.0 - (d - 0.25) / 0.75
    }
}

/// The grain: a seeded, uniform scatter of fine specks in the text colour (`feTurbulence` +
/// `overlay` stand-in, see the module note). Positions come from a hash, so there is no regular
/// grid; the count follows the area.
fn paint_grain(window: &mut Window, ox: f32, oy: f32, w: f32, h: f32, text: Rgba, strength: f32) {
    if strength <= 0.001 || w <= 0.0 || h <= 0.0 {
        return;
    }
    let mut color = text;
    color.a *= strength * GRAIN_ALPHA_SHARE;
    if color.a <= 0.001 {
        return;
    }
    let count = ((w * h / GRAIN_AREA_PER_SPECK) as usize + 1).min(GRAIN_MAX_SPECKLES);
    let mut builder = PathBuilder::fill();
    for i in 0..count {
        let hx = hash_spot(i as u32, 0x9E37_79B1);
        let hy = hash_spot(i as u32, 0x85EB_CA77);
        let hs = hash_spot(i as u32, 0xC2B2_AE3D);
        let x = (hx >> 8) as f32 / ((u32::MAX >> 8) as f32) * w;
        let y = (hy >> 8) as f32 / ((u32::MAX >> 8) as f32) * h;
        let side = 0.6 + (hs & 0xFF) as f32 / 255.0 * 0.9;
        let (x0, y0) = (ox + x, oy + y);
        let (x1, y1) = (x0 + side, y0 + side);
        builder.move_to(point(px(x0), px(y0)));
        builder.line_to(point(px(x1), px(y0)));
        builder.line_to(point(px(x1), px(y1)));
        builder.line_to(point(px(x0), px(y1)));
        builder.close();
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

/// A 32-bit integer hash of `n` salted with `salt` (the fixed seed of the grain).
fn hash_spot(n: u32, salt: u32) -> u32 {
    let mut h = n.wrapping_mul(0x9E37_79B1) ^ salt.wrapping_mul(0x85EB_CA77);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2_AE3D);
    h ^ (h >> 16)
}

fn paint_radial(window: &mut Window, r: Radial) {
    let strength = r.alpha.clamp(0.0, 1.0) * r.color.a.clamp(0.0, 1.0);
    if strength <= 0.002 || r.rx <= 0.5 || r.ry <= 0.5 {
        return;
    }
    let steps = RADIAL_STEPS.max(1);
    let hold = r.hold.clamp(0.0, 0.999);
    let end = r.end.clamp(hold + 0.001, 1.0);
    for k in 0..steps {
        let (f, a) = band_alpha(k, steps, hold, end, strength);
        if a <= 0.001 {
            continue;
        }
        let mut color = r.color;
        color.a = a;
        draw_ellipse(window, r.cx, r.cy, r.rx * f, r.ry * f, r.angle, color);
    }
}

fn draw_ellipse(window: &mut Window, cx: f32, cy: f32, rx: f32, ry: f32, angle: f32, color: Rgba) {
    if rx <= 0.5 || ry <= 0.5 {
        return;
    }
    let steps = if rx.max(ry) > 4.0 {
        ELLIPSE_SEGMENTS
    } else {
        12
    };
    let (sin, cos) = angle.sin_cos();
    let mut builder = PathBuilder::fill();
    for s in 0..steps {
        let t = TAU * (s as f32 / steps as f32);
        let (ex, ey) = (rx * t.cos(), ry * t.sin());
        let x = cx + ex * cos - ey * sin;
        let y = cy + ex * sin + ey * cos;
        let p = point(px(x), px(y));
        if s == 0 {
            builder.move_to(p);
        } else {
            builder.line_to(p);
        }
    }
    builder.close();
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

// ---------------------------------------------------------------------------------------------

impl RenderOnce for ChatBackground {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let now = motion::now();
        let reduced = motion::reduced_motion();
        let cfg = self.resolve();
        let theme = self.theme;
        let external_energy = self.energy;
        let external_scale = self.scale;
        let interactive = self.interactive;
        let busy_request = self.busy;
        let moving = self.animate && !reduced && !cfg.paused;

        let key = ElementId::NamedChild(
            Box::new(ElementId::Name(self.id)),
            SharedString::new_static("mk-chat-background-state"),
        );
        let state = window.use_keyed_state(key, cx, |_, _| {
            ChatState::new(now, &cfg, external_energy, external_scale)
        });

        let busy_running = {
            let mut running = false;
            state.update(cx, |s, _| {
                let (energy, _scale, busy) =
                    s.update_busy(busy_request, external_energy, external_scale, now, moving);
                s.tick_clock(cfg.variant, energy, cfg.speed, now, moving);
                s.retarget(&cfg, energy, now, moving);
                if !moving || !interactive {
                    s.lean_x.set(0.0);
                    s.lean_y.set(0.0);
                }
                running = busy;
            });
            running
        };

        if moving && (cfg.speed > 0.0 || busy_running) {
            motion::request_frame(window);
        }

        let roles = theme.m3_roles();

        let data = {
            let s = state.read(cx);
            let colors = [
                s.colors[0].tick(window),
                s.colors[1].tick(window),
                s.colors[2].tick(window),
                s.colors[3].tick(window),
            ];
            let size = s.size.tick(window);
            let blur = s.blur.tick(window);
            let background = s.background.tick(window);
            let surface = s.surface.tick(window);
            let grain = s.grain.tick(window);
            let alpha_base = s.layer_alpha.tick(window);
            let plain_alpha = s.plain_alpha.tick(window);
            let lean = if moving && interactive {
                (s.lean_x.tick(window), s.lean_y.tick(window))
            } else {
                (0.0, 0.0)
            };
            let energy = s.shown_energy;
            let base_scale = s.shown_scale;
            StageData {
                variant: cfg.variant,
                energy,
                variant_energy: energy.clamp(0.0, CHAT_BACKGROUND_BUSY_ENERGY),
                alpha_base,
                plain_alpha,
                base_scale,
                size,
                hold: ((1.0 - blur).clamp(0.0, 1.0) * 0.595),
                colors,
                blobs: cfg.blobs,
                phase: s.phase,
                lean,
                lean_px: cfg.lean,
                background,
                grain,
                text: rgb(roles.on_surface),
                surface,
                pattern_gap: cfg.pattern_gap,
                pattern_size: cfg.pattern_size,
                pattern_color: cfg.pattern_color,
            }
        };

        let bounds_cell = Rc::new(Cell::new(Bounds::<Pixels>::default()));

        let mut root = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .overflow_hidden()
            .opacity(cfg.opacity);

        if moving && interactive {
            let st = state.clone();
            let bc = bounds_cell.clone();
            root = root.on_mouse_move(move |event, window, cx| {
                let b = bc.get();
                let w = f32::from(b.size.width);
                let h = f32::from(b.size.height);
                if w <= 0.0 || h <= 0.0 {
                    return;
                }
                let nx = ((f32::from(event.position.x) - f32::from(b.origin.x)) / w * 2.0 - 1.0)
                    .clamp(-1.0, 1.0);
                let ny = ((f32::from(event.position.y) - f32::from(b.origin.y)) / h * 2.0 - 1.0)
                    .clamp(-1.0, 1.0);
                st.update(cx, |s, _| {
                    s.lean_x.to(nx, LEAN_FOLLOW, ease::SWATCH);
                    s.lean_y.to(ny, LEAN_FOLLOW, ease::SWATCH);
                });
                window.refresh();
            });
        }

        let measure = bounds_cell;
        root.child(
            canvas(
                move |_, _, _| {},
                move |bounds: Bounds<Pixels>, (), window: &mut Window, _cx: &mut App| {
                    measure.set(bounds);
                    paint_stage(window, bounds, &data);
                },
            )
            .size_full(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell as StdCell;
    use std::rc::Rc as StdRc;

    use gpui::{Context, Entity, IntoElement, Render, VisualTestContext, div, px};

    use crate::motion::testing as mtest;
    use crate::testing;

    #[test]
    fn orbit_seconds_matches_the_web_formulas() {
        // `10 − 3.5·e` and `15 − 4.5·e` at rest / full energy (`engine.ts:513-526`).
        assert!((orbit_seconds(10.0, 0.35, 0.0, 1.0) - 10.0).abs() < 1e-4);
        assert!((orbit_seconds(10.0, 0.35, 1.0, 1.0) - 6.5).abs() < 1e-4);
        assert!((orbit_seconds(15.0, 0.3, 1.0, 1.0) - 10.5).abs() < 1e-4);
        // `speed` divides the pass.
        assert!((orbit_seconds(10.0, 0.35, 0.0, 2.0) - 5.0).abs() < 1e-4);
        // The effective period never drops below 1 s before the speed divide.
        assert!((orbit_seconds(1.0, 0.0, 0.0, 1.0) - 1.0).abs() < 1e-4);
        // Speed 0 stops the motion.
        assert!(orbit_seconds(10.0, 0.35, 0.0, 0.0).is_infinite());
    }

    #[test]
    fn layer_opacity_and_scale_follow_energy() {
        assert!((layer_opacity(0.0, 1.0) - 0.5).abs() < 1e-4);
        assert!((layer_opacity(1.0, 1.0) - 0.65).abs() < 1e-4);
        assert!((layer_opacity(1.0, 1.5) - 0.975).abs() < 1e-4);

        assert!((layer_scale(0.0, 1.0, CHAT_BACKGROUND_BASE_SIZE) - 1.0).abs() < 1e-4);
        assert!((layer_scale(1.0, 1.0, CHAT_BACKGROUND_BASE_SIZE) - 1.1).abs() < 1e-4);
        // `size` enters through the scale, like the web's `view.size / BASE_SIZE`.
        assert!((layer_scale(0.0, 1.0, 900.0) - 1.125).abs() < 1e-4);
        // Busy energy (1.6) keeps growing the layers.
        assert!((layer_scale(1.6, 1.8, CHAT_BACKGROUND_BASE_SIZE) - 2.088).abs() < 1e-4);
    }

    #[test]
    fn busy_progress_uses_power2_out_and_settles() {
        let t0 = Instant::now();
        assert!((busy_progress(t0, true, t0) - 0.0).abs() < 1e-4);
        let end = t0 + CHAT_BACKGROUND_BUSY_ON;
        assert!((busy_progress(t0, true, end) - 1.0).abs() < 1e-4);
        // power2.out is ahead of linear halfway through.
        let half = t0 + CHAT_BACKGROUND_BUSY_ON / 2;
        assert!(busy_progress(t0, true, half) > 0.5);
        // Coming back uses the shorter 0.6 s power2.inOut and reaches 1 too.
        let off_end = t0 + CHAT_BACKGROUND_BUSY_OFF;
        assert!((busy_progress(t0, false, off_end) - 1.0).abs() < 1e-4);
        assert!(busy_progress(t0, false, t0 + CHAT_BACKGROUND_BUSY_OFF / 2) > 0.4);
    }

    /// The Filter Effects saturation matrix (not HSL): grey stays grey, a tinted colour spreads
    /// its channels, `s = 1` is the identity and the alpha is untouched.
    #[test]
    fn saturate_uses_the_filter_matrix() {
        let grey = mk_theme::rgb(0x808080);
        let out = saturate(grey, CHAT_BACKGROUND_SATURATE);
        assert!((out.r - out.g).abs() < 1e-4 && (out.g - out.b).abs() < 1e-4);
        let identity = saturate(mk_theme::rgb(0x4A6A8A), 1.0);
        let tinted = mk_theme::rgb(0x4A6A8A);
        assert!((identity.r - tinted.r).abs() < 1e-6);
        let out = saturate(tinted, CHAT_BACKGROUND_SATURATE);
        // Red channel moves away from the mean (saturation raised).
        let mean = (tinted.r + tinted.g + tinted.b) / 3.0;
        assert!(
            (out.r - mean).abs() > (tinted.r - mean).abs(),
            "saturation should spread the channels"
        );
        // The spec matrix for a fully saturated red at 150 %.
        let red = saturate(
            Rgba {
                r: 1.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            1.5,
        );
        assert!((red.r - 1.0).abs() < 1e-4);
        assert!((red.g - 0.0).abs() < 1e-4);
        let with_alpha = Rgba { a: 0.4, ..tinted };
        assert!((saturate(with_alpha, CHAT_BACKGROUND_SATURATE).a - 0.4).abs() < 1e-4);
        // 0 is grayscale.
        let gray = saturate(tinted, 0.0);
        let luma = 0.2126 * tinted.r + 0.7152 * tinted.g + 0.0722 * tinted.b;
        assert!((gray.r - luma).abs() < 1e-4 && (gray.b - luma).abs() < 1e-4);
    }

    #[test]
    fn radial_profile_matches_the_css_ramp() {
        for (hold, end) in [(0.0_f32, 0.70_f32), (0.595, 0.70), (0.0, 1.0), (0.4, 0.72)] {
            for alpha in [1.0_f32, 0.65, 0.3] {
                for i in 0..=20 {
                    let r = i as f32 / 20.0;
                    let painted = composite_at(r, hold, end, RADIAL_STEPS, alpha);
                    let expected = alpha * css_radial_ramp(r, hold, end);
                    assert!(
                        (painted - expected).abs() < 0.03,
                        "hold {hold} end {end} alpha {alpha} r {r}: {painted} vs {expected}"
                    );
                }
            }
        }
        // The outer edge is fully transparent: no border.
        assert!(composite_at(1.0, 0.0, 0.70, RADIAL_STEPS, 1.0).abs() < 1e-4);
    }

    #[test]
    fn resolve_defaults_and_variant_counts() {
        let theme = Theme::dark();
        let cfg = ChatBackground::new("x", &theme).resolve();
        assert_eq!(cfg.variant, ChatBackgroundVariant::Blobs);
        assert_eq!(cfg.blobs, 2);
        assert_eq!(cfg.colors.len(), 4);
        // The default colours are the exact web palette roles (the docs site sets
        // `data-mk-theme="oled"`, `css/themes/oled.css`).
        let roles = theme.m3_roles();
        let expected = saturate(rgb(roles.primary_container), CHAT_BACKGROUND_SATURATE);
        assert_eq!(cfg.colors[0], expected);
        assert_eq!(cfg.colors[2], expected, "fewer colours repeat by order");
        let tertiary = saturate(rgb(roles.tertiary_container), CHAT_BACKGROUND_SATURATE);
        assert_eq!(cfg.colors[1], tertiary);
        assert_ne!(cfg.colors[0], cfg.colors[1], "tertiary is a different hue");

        for variant in ChatBackgroundVariant::ALL {
            let cfg = ChatBackground::new("x", &theme).variant(variant).resolve();
            assert_eq!(cfg.blobs, variant.count(), "{variant:?} layer count");
        }
        // `plain` ignores `blobs` and the saturation filter.
        let cfg = ChatBackground::new("x", &theme)
            .variant(ChatBackgroundVariant::Plain)
            .blobs(4)
            .resolve();
        assert_eq!(cfg.blobs, 1);
        assert_eq!(cfg.colors[0], rgb(roles.primary_container));

        // Aurora's default slots: primary, tertiary, secondary, tertiary (`css:52-56`).
        let aurora = ChatBackground::new("x", &theme)
            .variant(ChatBackgroundVariant::Aurora)
            .resolve();
        assert_eq!(
            aurora.colors[0],
            saturate(rgb(roles.primary), CHAT_BACKGROUND_SATURATE)
        );
        assert_eq!(
            aurora.colors[1],
            saturate(rgb(roles.tertiary), CHAT_BACKGROUND_SATURATE)
        );
        assert_eq!(
            aurora.colors[2],
            saturate(rgb(roles.secondary), CHAT_BACKGROUND_SATURATE)
        );
        assert_eq!(
            aurora.colors[3],
            saturate(rgb(roles.tertiary), CHAT_BACKGROUND_SATURATE)
        );
    }

    #[test]
    fn resolve_presets_and_explicit_wins() {
        let theme = Theme::dark();
        let night = ChatBackground::new("x", &theme)
            .preset(ChatBackgroundPreset::Night)
            .resolve();
        assert_eq!(night.variant, ChatBackgroundVariant::Aurora);
        assert_eq!(night.blobs, 3);
        assert!((night.speed - 0.7).abs() < 1e-4);
        assert!(night.background.is_some());

        let calm = ChatBackground::new("x", &theme)
            .preset(ChatBackgroundPreset::Calm)
            .resolve();
        assert_eq!(calm.blobs, 3);
        assert!((calm.speed - 0.55).abs() < 1e-4);
        assert!((calm.intensity - 0.85).abs() < 1e-4);

        // An explicit value wins over the preset.
        let overridden = ChatBackground::new("x", &theme)
            .preset(ChatBackgroundPreset::Night)
            .variant(ChatBackgroundVariant::Mesh)
            .speed(2.0)
            .resolve();
        assert_eq!(overridden.variant, ChatBackgroundVariant::Mesh);
        assert!((overridden.speed - 2.0).abs() < 1e-4);

        // An explicit colour wins over the preset for the same slot, and re-saturates it.
        let red = Rgba {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
        let custom = ChatBackground::new("x", &theme)
            .preset(ChatBackgroundPreset::Night)
            .colors([red])
            .resolve();
        assert_eq!(
            custom.colors[0],
            saturate(red, CHAT_BACKGROUND_SATURATE),
            "explicit colours win over the preset"
        );
        // The preset's second slot is gone: an explicit list governs all slots.
        assert_eq!(
            custom.colors[1],
            saturate(red, CHAT_BACKGROUND_SATURATE),
            "fewer colours repeat by order"
        );
    }

    #[test]
    fn color_by_slot_overrides_only_that_layer() {
        let theme = Theme::dark();
        let roles = theme.m3_roles();
        let green = Rgba {
            r: 0.0,
            g: 1.0,
            b: 0.0,
            a: 1.0,
        };
        let cfg = ChatBackground::new("x", &theme)
            .preset(ChatBackgroundPreset::Calm)
            .color(2, green)
            .resolve();
        assert_eq!(cfg.colors[1], saturate(green, CHAT_BACKGROUND_SATURATE));
        // The other slots keep following the preset.
        assert_eq!(
            cfg.colors[0],
            saturate(rgb(roles.primary_container), CHAT_BACKGROUND_SATURATE)
        );
        assert_eq!(
            cfg.colors[2],
            saturate(rgb(roles.secondary_container), CHAT_BACKGROUND_SATURATE)
        );
        // The slot is clamped to 1..=4.
        let clamped = ChatBackground::new("x", &theme).color(99, green).resolve();
        assert_eq!(clamped.colors[3], saturate(green, CHAT_BACKGROUND_SATURATE));
    }

    #[test]
    fn new_css_options_default_and_clamp() {
        let theme = Theme::dark();
        let d = ChatBackground::new("x", &theme).resolve();
        assert!((d.saturate_percent - 150.0).abs() < 1e-4);
        assert!((d.opacity - 1.0).abs() < 1e-4);
        assert!((d.lean - 28.0).abs() < 1e-4);
        assert!((d.pattern_gap - 22.0).abs() < 1e-4);
        assert!((d.pattern_size - 1.1).abs() < 1e-4);
        assert_eq!(d.pattern_color, None);
        assert_eq!(d.surface, rgb(theme.m3_roles().surface_container_low));
        assert_eq!(d.fade_duration, CHAT_BACKGROUND_FADE);
        assert_eq!(d.change_duration, CHAT_BACKGROUND_CHANGE);
        assert!(!d.paused);

        let d = ChatBackground::new("x", &theme)
            .saturate(5000.0)
            .opacity(-1.0)
            .lean(-5.0)
            .pattern_gap(0.0)
            .pattern_size(-2.0)
            .resolve();
        assert!((d.saturate_percent - 1000.0).abs() < 1e-4);
        assert!((d.opacity - 0.0).abs() < 1e-4);
        assert!((d.lean - 0.0).abs() < 1e-4);
        assert!((d.pattern_gap - 1.0).abs() < 1e-4);
        assert!((d.pattern_size - 0.0).abs() < 1e-4);
    }

    #[test]
    fn resolve_clamps_the_web_ranges() {
        let theme = Theme::dark();
        let cfg = ChatBackground::new("x", &theme)
            .size(5000.0)
            .blur(2.0)
            .intensity(9.0)
            .speed(-1.0)
            .grain_strength(3.0)
            .blobs(999)
            .resolve();
        assert!((cfg.size - 2000.0).abs() < 1e-4);
        assert!((cfg.blur - 1.0).abs() < 1e-4);
        assert!((cfg.intensity - 2.0).abs() < 1e-4);
        assert!((cfg.speed - 0.0).abs() < 1e-4);
        assert!((cfg.grain_strength - 1.0).abs() < 1e-4);
        assert_eq!(cfg.blobs, 5);
    }

    #[test]
    fn resolved_reports_the_options_in_effect() {
        let theme = Theme::dark();
        let options = ChatBackgroundOptions {
            variant: Some(ChatBackgroundVariant::Grid),
            speed: Some(0.5),
            grain: Some(false),
            paused: Some(true),
            pattern_gap: Some(30.0),
            ..Default::default()
        };
        let resolved = ChatBackground::new("x", &theme).options(options).resolved();
        assert_eq!(resolved.variant, ChatBackgroundVariant::Grid);
        assert!((resolved.speed - 0.5).abs() < 1e-4);
        assert!(!resolved.grain);
        assert!(resolved.paused);
        assert!((resolved.pattern_gap - 30.0).abs() < 1e-4);
        // Preset and explicit merge like the web's `resolveChatBackground`.
        let resolved = ChatBackground::new("x", &theme)
            .preset(ChatBackgroundPreset::Studio)
            .resolved();
        assert_eq!(resolved.preset, Some(ChatBackgroundPreset::Studio));
        assert_eq!(resolved.variant, ChatBackgroundVariant::Grid);
        assert_eq!(resolved.blobs, 2);
    }

    #[test]
    fn live_colour_changes_cross_fade_without_jumping() {
        let theme = Theme::dark();
        let red = Rgba {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
        let blue = Rgba {
            r: 0.0,
            g: 0.0,
            b: 1.0,
            a: 1.0,
        };
        let first = ChatBackground::new("x", &theme).colors([red]).resolve();
        let second = ChatBackground::new("x", &theme).colors([blue]).resolve();
        let t0 = Instant::now();
        let mut state = ChatState::new(t0, &first, 0.0, 1.0);
        state.retarget(&second, 0.0, t0, true);
        let mid = state.colors[0].value_at(t0 + second.change_duration / 2);
        let saturated_red = first.colors[0];
        let saturated_blue = second.colors[0];
        assert_ne!(mid, saturated_red, "the change did not start from red");
        assert_ne!(mid, saturated_blue, "the change jumped straight to blue");
        assert!(
            mid.r < saturated_red.r && mid.b > saturated_red.b,
            "halfway between red and blue: {mid:?}"
        );
        // At the end of the transition it is exactly the target.
        let end = state.colors[0].value_at(t0 + second.change_duration);
        assert_eq!(end, saturated_blue);
    }

    struct Host {
        build: Box<dyn Fn() -> ChatBackground>,
    }

    impl Render for Host {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let bg = (self.build)().into_any_element();
            div().relative().w(px(320.0)).h(px(180.0)).child(bg)
        }
    }

    fn open_host(
        cx: &mut testing::TestAppContext,
        build: impl Fn() -> ChatBackground + 'static,
    ) -> (Entity<Host>, &mut VisualTestContext) {
        testing::open_window(cx, |_, _| Host {
            build: Box::new(build),
        })
    }

    #[gpui::test]
    fn animate_false_is_idle(cx: &mut testing::TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let (_h, vcx) = open_host(cx, move || {
            ChatBackground::new("cbg", &t).animate(false).energy(0.5)
        });
        mtest::render_frame(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn paused_is_idle(cx: &mut testing::TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let (_h, vcx) = open_host(cx, move || ChatBackground::new("cbg", &t).paused(true));
        mtest::render_frame(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_is_idle_even_when_animating(cx: &mut testing::TestAppContext) {
        let _clock = mtest::freeze_clock();
        let _reduced = mtest::reduced_motion_override(true);
        let t = Theme::dark();
        let (_h, vcx) = open_host(cx, move || ChatBackground::new("cbg", &t));
        mtest::render_frame(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn speed_zero_is_idle(cx: &mut testing::TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let (_h, vcx) = open_host(cx, move || ChatBackground::new("cbg", &t).speed(0.0));
        mtest::render_frame(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn animating_asks_for_frames(cx: &mut testing::TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let (_h, vcx) = open_host(cx, move || ChatBackground::new("cbg", &t));
        mtest::render_frame(vcx);
        let probe = mtest::FrameProbe::start();
        mtest::render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "a live background animates while animate(true)"
        );
    }

    #[gpui::test]
    fn busy_snaps_when_animation_is_off_and_is_idle(cx: &mut testing::TestAppContext) {
        let _clock = mtest::freeze_clock();
        let t = Theme::dark();
        let busy = StdRc::new(StdCell::new(true));
        let b = busy.clone();
        let (_h, vcx) = open_host(cx, move || {
            ChatBackground::new("cbg", &t).animate(false).busy(b.get())
        });
        mtest::render_frame(vcx);
        mtest::assert_idle(vcx);
        busy.set(false);
        mtest::render_frame(vcx);
        mtest::assert_idle(vcx);
    }
}
