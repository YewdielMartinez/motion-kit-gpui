//! `VoiceAura`: the web `voice-aura` component, a living colour field that rises from the bottom
//! edge of its container (`packages/motion-kit/src/components/voice-aura/`).
//!
//! Five soft blobs and a bright floor drift on their own clock. The voice's level (`0..=1`, given
//! by the app) lifts the field, brightens it, swells each blob from the centre outwards and speeds
//! the clock up. The target level changes at once; the drawing eases toward it every frame (fast
//! attack `0.42`, slower release `0.085`, at the web's 60 fps step, `voice-aura/engine.ts:120-121`
//! and `:334`). States ease their size, spread and tempo (`engine.ts:337-338`) and crossfade the
//! colours over `0.9 s` with the flow curve (`voice-aura.css:19`, `:83-86`).
//!
//! - **States** (`engine.ts:103-108`): `idle` breathes slowly (`engine.ts:266`), `listening`
//!   gathers the blobs into a column, `speaking` spreads them wide with a ripple, `thinking` is a
//!   slow shimmer that travels across them.
//! - **Entrance / exit** (`engine.ts:405-425`): `show()` rises out of the bottom over `0.9 s`
//!   (`ease::POP`); `hide()` sinks it over `0.55 s` (`ease::BLUR_AWAY`). Both retarget from where
//!   the field is painted now, so they can be interrupted.
//! - **Colours**: the theme's accent, plus a green secondary and a near-white (or teal, in light)
//!   tertiary, mirroring the web's default palette (`voice-aura.css:24-50`). `Theme` does not carry
//!   the Material `secondary` / `tertiary` roles, so they are derived (see
//!   [`VoiceAuraColors::themed`]); pass [`VoiceAura::colors`] / [`VoiceAura::state_colors`] for an
//!   exact palette. OLED is monochrome (white on dark, soft grey on light).
//!
//! # GPUI approximations (the web uses CSS features gpui 0.2.2 does not have)
//!
//! - **Radial gradients** (`voice-aura.css:96-104`): gpui only paints solid colours and linear
//!   gradients, so each blob and the floor are painted as concentric elliptical bands whose opacity
//!   follows the CSS stops of the radial gradient (see [`paint_soft_ellipse`]). 24 bands are enough
//!   to read as a soft falloff.
//! - **Blur** (`filter: blur()` on entrance, `engine.ts:273`): there is none; the entrance keeps the
//!   opacity and the 38 % vertical rise and skips the blur.
//! - **Top mask** (`voice-aura.css:33-34`): there is no mask; each blob's alpha is multiplied by
//!   the web mask's alpha at its centre and top edge, which fades the upper part of the field.
//! - **`color-mix(in oklab, ...)`**: mixed component-wise in sRGB (gpui's colour space); the
//!   difference is below what a soft, translucent field shows.
//!
//! # Frames
//!
//! A live background (as on the web): while visible and not under reduced motion it asks for a
//! frame every render, because its clock never rests. Hidden, settled after `hide()`, or under
//! [`motion::reduced_motion`] it asks for nothing ([`assert_idle`](motion::testing::assert_idle)).
//! Reduced motion paints a still gradient whose height follows the level directly
//! (`voice-aura/README.md`, "Accesibilidad").
//!
//! ```ignore
//! use gpui::{div, prelude::*, px};
//! // The container must be positioned and clip its corners (`.relative().overflow_hidden()`).
//! div().relative().overflow_hidden().h(px(320.0)).child(
//!     VoiceAura::new("aura", &theme)
//!         .state(VoiceAuraState::Listening)
//!         .level(0.6)
//!         .height(0.55),
//! )
//! ```

use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Div, ElementId, Hsla, IntoElement, PathBuilder, Pixels, Point, RenderOnce, Rgba,
    StyleRefinement, Styled, Window, canvas, div, point, prelude::*, px, relative,
};
use mk_theme::{Mode, Theme, motion::Ease, rgb};

use crate::color_math::relative_luminance;
use crate::motion::{self, Tween, ease};

/// The field's default height, a fraction of its container (`--mk-voice-aura-height: 55%`,
/// `voice-aura.css:19`).
pub const VOICE_AURA_HEIGHT: f32 = 0.55;
/// Duration of the colour crossfade between states (`--mk-voice-aura-fade: 0.9s`,
/// `voice-aura.css:19`).
pub const VOICE_AURA_COLOR_FADE: Duration = Duration::from_millis(900);
/// Entrance duration (`SHOW = 0.9`, `voice-aura/engine.ts:123`).
pub const VOICE_AURA_SHOW: Duration = Duration::from_millis(900);
/// Exit duration (`HIDE = 0.55`, `voice-aura/engine.ts:124`).
pub const VOICE_AURA_HIDE: Duration = Duration::from_millis(550);
/// Per-frame attack of the drawn level (`ATTACK = 0.42`, `engine.ts:120`).
pub const VOICE_AURA_ATTACK: f32 = 0.42;
/// Per-frame release of the drawn level (`RELEASE = 0.085`, `engine.ts:121`).
pub const VOICE_AURA_RELEASE: f32 = 0.085;
/// Per-frame rate at which a state's look eases into the next (`LOOK_RATE = 0.06`,
/// `engine.ts:122`).
pub const VOICE_AURA_LOOK_RATE: f32 = 0.06;
/// The frame step the web constants assume (`requestAnimationFrame`, 60 fps; the ticker passes
/// `dt = 1` at that rate, `core/loop.ts`).
pub const VOICE_AURA_WEB_FRAME: f32 = 1.0 / 60.0;
/// The web caps its frame delta at three frames (`core/loop.ts`).
pub const VOICE_AURA_MAX_FRAME_DELTA: f32 = 3.0 * VOICE_AURA_WEB_FRAME;
/// Overall opacity on a light surface (`--mk-voice-aura-strength: 0.78`, `voice-aura.css:57-64`).
pub const VOICE_AURA_LIGHT_STRENGTH: f32 = 0.78;
/// The web's radial blob gradient: `radial-gradient(closest-side, …)` (`voice-aura.css:96-104`).
/// `(radius fraction, opacity factor)`.
pub const VOICE_AURA_BLOB_STOPS: [(f32, f32); 4] =
    [(0.0, 1.0), (0.30, 0.72), (0.62, 0.26), (1.0, 0.0)];
/// The floor's radial gradient: `radial-gradient(farthest-side at 50% 100%, …)`
/// (`voice-aura.css:121-128`). `(radius fraction, opacity factor)`.
pub const VOICE_AURA_FLOOR_STOPS: [(f32, f32); 3] = [(0.0, 1.0), (0.46, 0.55), (1.0, 0.0)];

/// The four states of a voice conversation (`VoiceAuraState`, `voice-aura/engine.ts:32`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VoiceAuraState {
    /// Breathing slowly (`engine.ts:104`).
    #[default]
    Idle,
    /// Gathering the blobs into a column, the user's voice (`engine.ts:105`).
    Listening,
    /// Spreading wide with a ripple, the assistant's voice (`engine.ts:106`).
    Speaking,
    /// A slow shimmer travelling across the blobs (`engine.ts:107`).
    Thinking,
}

impl VoiceAuraState {
    /// Every state, in the web demo's order (`apps/playground/src/demos/voice-aura/content.ts:3-8`).
    pub const ALL: [VoiceAuraState; 4] = [
        VoiceAuraState::Idle,
        VoiceAuraState::Listening,
        VoiceAuraState::Thinking,
        VoiceAuraState::Speaking,
    ];

    /// Index into the per-state tables.
    pub const fn index(self) -> usize {
        match self {
            VoiceAuraState::Idle => 0,
            VoiceAuraState::Listening => 1,
            VoiceAuraState::Speaking => 2,
            VoiceAuraState::Thinking => 3,
        }
    }

    /// The status label the web demo shows (`content.ts:11-16`).
    pub fn label(self) -> &'static str {
        match self {
            VoiceAuraState::Idle => "En espera",
            VoiceAuraState::Listening => "Escuchando",
            VoiceAuraState::Speaking => "Hablando",
            VoiceAuraState::Thinking => "Pensando",
        }
    }
}

/// Each state's look; the drawing eases from one to the next (`Look`, `engine.ts:87-108`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceAuraLook {
    /// Field height at level 0, as a fraction of the full height.
    pub base: f32,
    /// Brightness multiplier.
    pub bright: f32,
    /// Horizontal spread of the blobs (`1` = their home).
    pub spread: f32,
    /// Clock rate.
    pub tempo: f32,
    /// Slow breathing of the height.
    pub breathe: f32,
    /// Ripple across the blobs while speaking.
    pub ripple: f32,
    /// Travelling shimmer while thinking.
    pub shimmer: f32,
}

/// The web's look table, verbatim (`LOOKS`, `engine.ts:103-108`), indexed like
/// [`VoiceAuraState::index`].
pub const VOICE_AURA_LOOKS: [VoiceAuraLook; 4] = [
    // idle
    VoiceAuraLook {
        base: 0.5,
        bright: 0.62,
        spread: 1.0,
        tempo: 0.55,
        breathe: 0.08,
        ripple: 0.0,
        shimmer: 0.0,
    },
    // listening
    VoiceAuraLook {
        base: 0.6,
        bright: 0.86,
        spread: 0.55,
        tempo: 1.0,
        breathe: 0.03,
        ripple: 0.0,
        shimmer: 0.0,
    },
    // speaking
    VoiceAuraLook {
        base: 0.66,
        bright: 0.94,
        spread: 1.18,
        tempo: 1.15,
        breathe: 0.03,
        ripple: 1.0,
        shimmer: 0.0,
    },
    // thinking
    VoiceAuraLook {
        base: 0.56,
        bright: 0.76,
        spread: 1.0,
        tempo: 0.75,
        breathe: 0.05,
        ripple: 0.0,
        shimmer: 1.0,
    },
];

/// The look of a state (`LOOKS[state]`, `engine.ts:103-108`).
pub const fn voice_aura_look(state: VoiceAuraState) -> &'static VoiceAuraLook {
    &VOICE_AURA_LOOKS[state.index()]
}

/// One blob: home x (fraction of the width from the centre), size (fractions of the field), colour
/// slot, drift rates and phase (`BLOBS`, `engine.ts:112-118`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceAuraBlob {
    pub x: f32,
    pub w: f32,
    pub h: f32,
    /// `1..=3`.
    pub slot: usize,
    pub alpha: f32,
    pub fx: f32,
    pub fy: f32,
    pub ph: f32,
}

/// The web's five blobs, verbatim (`engine.ts:112-118`).
pub const VOICE_AURA_BLOBS: [VoiceAuraBlob; 5] = [
    VoiceAuraBlob {
        x: -0.34,
        w: 0.62,
        h: 1.5,
        slot: 1,
        alpha: 1.0,
        fx: 0.62,
        fy: 0.81,
        ph: 0.0,
    },
    VoiceAuraBlob {
        x: 0.34,
        w: 0.6,
        h: 1.42,
        slot: 2,
        alpha: 0.92,
        fx: 0.54,
        fy: 0.93,
        ph: 1.7,
    },
    VoiceAuraBlob {
        x: 0.0,
        w: 0.66,
        h: 1.62,
        slot: 3,
        alpha: 0.82,
        fx: 0.43,
        fy: 0.74,
        ph: 3.1,
    },
    VoiceAuraBlob {
        x: -0.12,
        w: 0.44,
        h: 1.2,
        slot: 2,
        alpha: 0.86,
        fx: 0.79,
        fy: 0.66,
        ph: 4.4,
    },
    VoiceAuraBlob {
        x: 0.16,
        w: 0.42,
        h: 1.12,
        slot: 1,
        alpha: 0.76,
        fx: 0.71,
        fy: 1.02,
        ph: 5.6,
    },
];

/// A state's three colours (`--mk-voice-aura-{state}-{1,2,3}`, `voice-aura.css:24-50`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceAuraColors {
    pub primary: Rgba,
    pub secondary: Rgba,
    pub tertiary: Rgba,
}

impl VoiceAuraColors {
    /// Three colours in slot order.
    pub const fn new(primary: Rgba, secondary: Rgba, tertiary: Rgba) -> Self {
        Self {
            primary,
            secondary,
            tertiary,
        }
    }

    /// The colour for a blob slot (`1..=3`).
    pub fn slot(&self, slot: usize) -> Rgba {
        match slot {
            1 => self.primary,
            2 => self.secondary,
            _ => self.tertiary,
        }
    }

    /// Monochrome: white on a dark surface, soft grey on a light one (the web gets this from the
    /// OLED palette's white roles, `tokens.rs` `palettes::OLED`).
    pub fn monochrome(light: bool) -> Self {
        let level = if light { 0.55 } else { 1.0 };
        let grey = Rgba {
            r: level,
            g: level,
            b: level,
            a: 1.0,
        };
        Self::new(grey, grey, grey)
    }

    /// The theme's palette for `state` (`voice-aura.css:24-50`).
    ///
    /// `Theme` carries the Material `primary` / on-primary roles but not `secondary` / `tertiary`.
    /// The web's default palette is green-secondary / white-tertiary in dark and teal-tertiary in
    /// light, so this derives them from the theme's `success` (the green role) and `text` /
    /// `success`+`accent` (the near-white / teal), and then applies the CSS `color-mix` shares.
    /// Pass [`VoiceAura::colors`] or [`VoiceAura::state_colors`] to use an exact palette.
    pub fn themed(theme: &Theme, state: VoiceAuraState) -> Self {
        let c = &theme.colors;
        let light = theme.mode == Mode::Light;
        if theme.mode == Mode::Oled {
            return Self::monochrome(relative_luminance(c.bg) > 0.5);
        }
        let accent = c.accent;
        let secondary = c.success;
        let tertiary = if light {
            // Teal, as the web's light default palette (`#006972`).
            mix(secondary, accent, 0.5)
        } else {
            // Near-white, as the web's dark default palette (`#ffffff`).
            c.text
        };
        let roles = theme.mk_roles();
        let accent_soft = rgb(roles.accent_soft);
        let secondary_soft = rgb(roles.secondary_soft);
        let bg = c.bg;
        match state {
            // `--mk-voice-aura-idle-*` (`voice-aura.css:25-28`).
            VoiceAuraState::Idle => Self::new(accent, tertiary, mix(accent, secondary_soft, 0.45)),
            // `--mk-voice-aura-listening-*` (`voice-aura.css:30-33`).
            VoiceAuraState::Listening => Self::new(accent, secondary, mix(accent, c.text, 0.30)),
            // `--mk-voice-aura-speaking-*` (`voice-aura.css:35-38`).
            VoiceAuraState::Speaking => {
                Self::new(tertiary, accent, mix(tertiary, accent_soft, 0.40))
            }
            // `--mk-voice-aura-thinking-*` (`voice-aura.css:40-43`).
            VoiceAuraState::Thinking => Self::new(
                mix(accent, bg, 0.30),
                mix(tertiary, bg, 0.40),
                secondary_soft,
            ),
        }
    }

    /// Overall opacity the web applies on a light surface (`voice-aura.css:57-64`).
    pub fn strength(theme: &Theme) -> f32 {
        if theme.mode == Mode::Light {
            VOICE_AURA_LIGHT_STRENGTH
        } else {
            1.0
        }
    }
}

/// Component-wise linear mix (`color-mix(in oklab, a (1-t), b t)` approximated in sRGB).
pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

/// The height of the field at `level` (`engine.ts:268`): `min(1.08, base·(1+breathe·breath) +
/// level·(1-base)·reach)`, `reach = 0.45 + 0.55·expressiveness`.
pub fn voice_aura_height(
    look: &VoiceAuraLook,
    level: f32,
    breath: f32,
    expressiveness: f32,
) -> f32 {
    let reach = 0.45 + 0.55 * expressiveness;
    (look.base * (1.0 + look.breathe * breath) + level * (1.0 - look.base) * reach).min(1.08)
}

/// The field's opacity (`engine.ts:269`): `presence · intensity · bright · min(1, 0.78 + 0.32·level)`.
pub fn voice_aura_opacity(look: &VoiceAuraLook, presence: f32, intensity: f32, level: f32) -> f32 {
    presence.clamp(0.0, 1.0) * intensity * look.bright * (0.78 + 0.32 * level).min(1.0)
}

/// One frame of the drawn level: attack while rising, release while falling (`engine.ts:334`),
/// with the web's per-frame constants in continuous time.
pub fn voice_aura_level_step(drawn: f32, target: f32, dt: f32) -> f32 {
    let rate = if target > drawn {
        VOICE_AURA_ATTACK
    } else {
        VOICE_AURA_RELEASE
    };
    let next = drawn + (target - drawn) * frame_ease(dt, rate);
    if (target - next).abs() < 1e-4 {
        target
    } else {
        next
    }
}

/// One frame of the drift clock (`engine.ts:343`):
/// `clock += dt · speed · tempo · (1 + level·(0.6 + 2.4·expressiveness))`.
pub fn voice_aura_clock_step(
    clock: f32,
    dt: f32,
    speed: f32,
    look: &VoiceAuraLook,
    level: f32,
    expressiveness: f32,
) -> f32 {
    clock + dt * speed * look.tempo * (1.0 + level * (0.6 + 2.4 * expressiveness))
}

/// A blob's pose in field fractions, before the field's own scale and entrance rise
/// (`engine.ts:274-289`). `x`/`y` are the centre from the top-left; `y` is measured from the top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceAuraBlobPose {
    pub x: f32,
    pub y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub alpha: f32,
}

/// Blob `index` at `clock` (`engine.ts:274-289`).
pub fn voice_aura_blob_pose(
    look: &VoiceAuraLook,
    index: usize,
    clock: f32,
    level: f32,
    expressiveness: f32,
    reduced: bool,
) -> VoiceAuraBlobPose {
    let blob = &VOICE_AURA_BLOBS[index % VOICE_AURA_BLOBS.len()];
    let i = index as f32;
    let home = blob.x * look.spread;
    let drift_x = if reduced {
        0.0
    } else {
        (clock * blob.fx + blob.ph).sin() * 0.07
            + look.shimmer * 0.05 * (clock * 0.9 + blob.ph).sin()
    };
    let drift_y = if reduced {
        0.0
    } else {
        (clock * blob.fy + blob.ph * 1.3).sin() * 0.05
    };
    let ripple = if reduced {
        1.0
    } else {
        1.0 + look.ripple * 0.4 * (clock * 6.5 + i * 1.4).sin()
    };
    let breathe = if reduced {
        0.0
    } else {
        look.breathe * 0.6 * (clock * 2.2 + blob.ph).sin()
    };
    let swell = 1.0 + level * expressiveness * 0.65 * ripple + breathe;
    let lift = level * expressiveness * 0.14;
    let sheen = if reduced {
        0.0
    } else {
        0.5 - 0.5 * (clock * 2.4 - home * 7.0).cos()
    };
    VoiceAuraBlobPose {
        x: 0.5 + home + drift_x,
        y: 1.0 - (drift_y + lift),
        scale_x: 1.0 + (swell - 1.0) * 0.6,
        scale_y: swell,
        alpha: blob.alpha * (1.0 - look.shimmer * 0.55 * (1.0 - sheen)),
    }
}

/// The web's top mask (`voice-aura.css:33-34`): full up to 42 % of the field's height, 0.55 at
/// 70 %, nothing at the top. `y` is the field fraction from the top.
pub fn voice_aura_mask(y: f32) -> f32 {
    let v = (1.0 - y).clamp(0.0, 1.0);
    if v <= 0.42 {
        1.0
    } else if v <= 0.70 {
        let t = (v - 0.42) / 0.28;
        1.0 + (0.55 - 1.0) * t
    } else {
        let t = ((v - 0.70) / 0.30).clamp(0.0, 1.0);
        0.55 * (1.0 - t)
    }
}

/// `1 - exp(-dt·rate·60)`: the web's per-frame `1 - exp(-dt·rate)` in continuous time.
fn frame_ease(dt: f32, per_frame_rate: f32) -> f32 {
    if dt <= 0.0 {
        0.0
    } else {
        1.0 - (-dt * per_frame_rate / VOICE_AURA_WEB_FRAME).exp()
    }
}

/// Where the field sits, before painting.
#[derive(Clone, Copy, Debug)]
struct FieldFrame {
    presence: f32,
    opacity: f32,
    blobs: [BlobFrame; VOICE_AURA_BLOBS.len()],
    floor: FloorFrame,
}

#[derive(Clone, Copy, Debug)]
struct BlobFrame {
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    alpha: f32,
    color: Rgba,
}

#[derive(Clone, Copy, Debug)]
struct FloorFrame {
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    alpha: f32,
    primary: Rgba,
    secondary: Rgba,
}

/// A live colour field anchored to the bottom of its container. See the [module docs](self).
#[derive(IntoElement)]
pub struct VoiceAura {
    base: Div,
    id: ElementId,
    theme: Theme,
    state: VoiceAuraState,
    level: f32,
    speed: f32,
    expressiveness: f32,
    intensity: f32,
    height: f32,
    visible: bool,
    animate: bool,
    colors: Option<VoiceAuraColors>,
    state_colors: [Option<VoiceAuraColors>; 4],
}

impl VoiceAura {
    /// Creates a hidden-until-shown field for `theme`. The container must be positioned
    /// (`.relative()`), should clip its corners (`.overflow_hidden()`) and must not be given a
    /// background that covers the aura.
    pub fn new(id: impl Into<ElementId>, theme: &Theme) -> Self {
        Self {
            base: div(),
            id: id.into(),
            theme: *theme,
            state: VoiceAuraState::default(),
            level: 0.0,
            speed: 1.0,
            expressiveness: 0.6,
            intensity: 1.0,
            height: VOICE_AURA_HEIGHT,
            visible: true,
            animate: true,
            colors: None,
            state_colors: [None; 4],
        }
    }

    /// The conversation state; a change eases the look and crossfades the colours (`engine.ts:433`).
    pub fn state(mut self, state: VoiceAuraState) -> Self {
        self.state = state;
        self
    }

    /// The voice's level, `0..=1` (`setLevel`, `engine.ts:441`). Non-finite and out-of-range values
    /// clamp like the web.
    pub fn level(mut self, level: f32) -> Self {
        self.level = if level.is_finite() {
            level.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self
    }

    /// Multiplier of the idle drift, `0..=4`, default `1` (`speed`, `engine.ts:175`).
    pub fn speed(mut self, speed: f32) -> Self {
        self.speed = if speed.is_finite() {
            speed.clamp(0.0, 4.0)
        } else {
            1.0
        };
        self
    }

    /// How much the level deforms and swells the field, `0..=1`, default `0.6`
    /// (`expressiveness`, `engine.ts:176`).
    pub fn expressiveness(mut self, expressiveness: f32) -> Self {
        self.expressiveness = if expressiveness.is_finite() {
            expressiveness.clamp(0.0, 1.0)
        } else {
            0.6
        };
        self
    }

    /// Overall opacity, `0..=1`, default `1` (`intensity`, `engine.ts:177`).
    pub fn intensity(mut self, intensity: f32) -> Self {
        self.intensity = if intensity.is_finite() {
            intensity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        self
    }

    /// The field's height as a fraction of its container, default [`VOICE_AURA_HEIGHT`]
    /// (`--mk-voice-aura-height`, `voice-aura.css:19`). The web also takes a CSS length; here it is
    /// a fraction so the field follows its container.
    pub fn height(mut self, height: f32) -> Self {
        self.height = if height.is_finite() {
            height.clamp(0.0, 1.0)
        } else {
            VOICE_AURA_HEIGHT
        };
        self
    }

    /// Whether the field is up. `true` rises it and `false` sinks it (`visible`, `engine.ts:178`).
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// [`VoiceAura::visible`]`(true)` (`show()`, `engine.ts:580`).
    pub fn show(mut self) -> Self {
        self.visible = true;
        self
    }

    /// [`VoiceAura::visible`]`(false)` (`hide()`, `engine.ts:581`).
    pub fn hide(mut self) -> Self {
        self.visible = false;
        self
    }

    /// Whether the field keeps its own live clock. `false` paints a still field (no drift, no
    /// frames) that still follows `state`, `level`, colours and `visible` when the app re-renders;
    /// the cheap way to show several previews. The web's [reduced motion](motion::reduced_motion)
    /// is the same still field, forced by the system. Default `true`.
    pub fn animate(mut self, animate: bool) -> Self {
        self.animate = animate;
        self
    }

    /// The same three colours for every state (`colors`, `engine.ts:51`).
    pub fn colors(mut self, colors: VoiceAuraColors) -> Self {
        self.colors = Some(colors);
        self
    }

    /// Three colours for one state, overriding [`VoiceAura::colors`] and the theme
    /// (`colors: { speaking: [...] }`, `engine.ts:238-241`).
    pub fn state_colors(mut self, state: VoiceAuraState, colors: VoiceAuraColors) -> Self {
        self.state_colors[state.index()] = Some(colors);
        self
    }

    /// The colours `state` will be drawn with.
    pub fn palette_for(&self, state: VoiceAuraState) -> VoiceAuraColors {
        self.state_colors[state.index()]
            .or(self.colors)
            .unwrap_or_else(|| VoiceAuraColors::themed(&self.theme, state))
    }
}

impl Styled for VoiceAura {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

/// One render's worth of drawing state.
struct AuraAnim {
    last_at: Instant,
    clock: f32,
    drawn: f32,
    blob_levels: [f32; VOICE_AURA_BLOBS.len()],
    look: VoiceAuraLook,
    target_colors: VoiceAuraColors,
    color_tweens: [Tween<Rgba>; 3],
    presence: Tween<f32>,
}

impl AuraAnim {
    fn new(
        at: Instant,
        state: VoiceAuraState,
        level: f32,
        visible: bool,
        reduced: bool,
        colors: VoiceAuraColors,
    ) -> Self {
        // First paint: the field at rest (`drawn = target`, `engine.ts:247-250`), hidden unless it
        // has already finished appearing under reduced motion (`engine.ts:564-568`).
        let presence = if reduced {
            if visible { 1.0 } else { 0.0 }
        } else {
            0.0
        };
        Self {
            last_at: at,
            // The web starts at a random phase so several auras do not move in lockstep
            // (`clock = Math.random() * 40`, `engine.ts:252`). A fixed phase keeps tests and captures
            // deterministic; callers that want a different phase can animate `speed`.
            clock: 0.0,
            drawn: level,
            blob_levels: [level; VOICE_AURA_BLOBS.len()],
            look: VOICE_AURA_LOOKS[state.index()],
            target_colors: colors,
            color_tweens: [
                Tween::new(colors.primary),
                Tween::new(colors.secondary),
                Tween::new(colors.tertiary),
            ],
            presence: Tween::new(presence),
        }
    }
}

impl RenderOnce for VoiceAura {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = self.palette_for(self.state);
        let strength = VoiceAuraColors::strength(&self.theme);
        let VoiceAura {
            base,
            id,
            state,
            level,
            speed,
            expressiveness,
            intensity,
            height,
            visible,
            animate,
            ..
        } = self;

        let reduced = motion::reduced_motion();
        let at = motion::now();
        let state_id = ElementId::NamedChild(
            Box::new(id.clone()),
            // `SharedString` is cheap to clone and the keyed state must be stable across renders.
            gpui::SharedString::new_static("voice-aura-state"),
        );
        let state_entity = window.use_keyed_state(state_id, cx, |_, _| {
            AuraAnim::new(at, state, level, visible, reduced || !animate, palette)
        });

        let win: &Window = window;
        let frame = state_entity.update(cx, |anim, _| {
            anim.frame(
                at,
                win,
                reduced,
                state,
                level,
                speed,
                expressiveness,
                intensity,
                visible,
                animate,
                palette,
                strength,
            )
        });

        let canvas_el = canvas(
            move |_bounds, _window, _cx| (),
            move |bounds, (), window, _cx| paint_field(window, bounds, frame),
        )
        .size_full();

        base.id(id)
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(relative(height))
            .overflow_hidden()
            .child(canvas_el)
    }
}

impl AuraAnim {
    #[allow(clippy::too_many_arguments)]
    fn frame(
        &mut self,
        at: Instant,
        window: &Window,
        reduced: bool,
        state: VoiceAuraState,
        level: f32,
        speed: f32,
        expressiveness: f32,
        intensity: f32,
        visible: bool,
        animate: bool,
        colors: VoiceAuraColors,
        strength: f32,
    ) -> FieldFrame {
        // Presence: rise out of the bottom (`show`) or sink (`hide`), retargeting from the value
        // painted now so an interruption never jumps (`engine.ts:405-425`).
        if animate && !reduced {
            self.presence.to_at(
                if visible { 1.0 } else { 0.0 },
                if visible {
                    VOICE_AURA_SHOW
                } else {
                    VOICE_AURA_HIDE
                },
                if visible { ease::POP } else { ease::BLUR_AWAY },
                at,
            );
        } else {
            self.presence.set(if visible { 1.0 } else { 0.0 });
        }
        let presence = self.presence.tick(window);
        let active =
            animate && !reduced && (visible || presence > 0.001 || self.presence.is_running_at(at));

        // Colours crossfade over 0.9 s with the flow curve; while asleep they snap.
        let targets = [colors.primary, colors.secondary, colors.tertiary];
        for (i, target) in targets.into_iter().enumerate() {
            let changed = self.target_colors.slot(i + 1) != target;
            if changed {
                let tween = &mut self.color_tweens[i];
                if active {
                    tween.to_at(target, VOICE_AURA_COLOR_FADE, ease::FLOW, at);
                } else {
                    tween.set(target);
                }
            }
        }
        self.target_colors = colors;
        let drawn_colors: [Rgba; 3] = if active {
            [
                self.color_tweens[0].tick(window),
                self.color_tweens[1].tick(window),
                self.color_tweens[2].tick(window),
            ]
        } else {
            targets
        };

        let goal = VOICE_AURA_LOOKS[state.index()];
        if active {
            let dt = at
                .saturating_duration_since(self.last_at)
                .as_secs_f32()
                .min(VOICE_AURA_MAX_FRAME_DELTA);
            self.clock = voice_aura_clock_step(
                self.clock,
                dt,
                speed,
                &self.look,
                self.drawn,
                expressiveness,
            );
            self.drawn = voice_aura_level_step(self.drawn, level, dt);
            for (i, local) in self.blob_levels.iter_mut().enumerate() {
                // The centre answers first: the swell spreads outward (`engine.ts:339-342`).
                let rate = 0.5 - VOICE_AURA_BLOBS[i].x.abs() * 0.6;
                *local += (self.drawn - *local) * frame_ease(dt, rate);
            }
            let k = frame_ease(dt, VOICE_AURA_LOOK_RATE);
            let current = [
                self.look.base,
                self.look.bright,
                self.look.spread,
                self.look.tempo,
                self.look.breathe,
                self.look.ripple,
                self.look.shimmer,
            ];
            let target = [
                goal.base,
                goal.bright,
                goal.spread,
                goal.tempo,
                goal.breathe,
                goal.ripple,
                goal.shimmer,
            ];
            let eased: [f32; 7] =
                std::array::from_fn(|i| current[i] + (target[i] - current[i]) * k);
            self.look = VoiceAuraLook {
                base: eased[0],
                bright: eased[1],
                spread: eased[2],
                tempo: eased[3],
                breathe: eased[4],
                ripple: eased[5],
                shimmer: eased[6],
            };
            // Live background: the clock never rests, so frames keep coming while visible.
            motion::request_frame(window);
        } else {
            // Asleep: settle on the target (`engine.ts:301-305`), the last state is drawn.
            self.drawn = level;
            self.blob_levels = [level; VOICE_AURA_BLOBS.len()];
            self.look = goal;
        }
        self.last_at = at;

        let still = reduced || !animate;
        let breath = if still { 0.0 } else { (self.clock * 2.2).sin() };
        let field_height = voice_aura_height(&self.look, self.drawn, breath, expressiveness);
        let opacity = voice_aura_opacity(&self.look, presence, intensity, self.drawn) * strength;
        let rise = (1.0 - presence) * 0.38;

        let blobs = std::array::from_fn(|index| {
            let pose = voice_aura_blob_pose(
                &self.look,
                index,
                self.clock,
                self.drawn,
                expressiveness,
                still,
            );
            let blob = &VOICE_AURA_BLOBS[index];
            // The field's own CSS transform (`scaleY` about the bottom edge, then `translateY`
            // `rise`, `engine.ts:271`) applied to the blob's centre and radii.
            let cy = 1.0 - (1.0 - pose.y) * field_height + rise;
            let rx = blob.w * 0.5 * pose.scale_x;
            let ry = blob.h * 0.5 * pose.scale_y * field_height;
            // No mask in gpui: the web mask (`voice-aura.css:33-34`) is folded into the alpha,
            // sampled at the transformed blob's centre. Each band already fades to nothing at the
            // blob's edge, so a hard top edge never shows; a true vertical mask would be nicer.
            let mask = voice_aura_mask(cy);
            BlobFrame {
                cx: pose.x,
                cy,
                rx,
                ry,
                alpha: pose.alpha * opacity * mask,
                color: drawn_colors[blob.slot - 1],
            }
        });

        let floor_scale_x = 0.9 + self.drawn * 0.25 * expressiveness;
        let floor_scale_y = 0.55 + self.drawn * (0.5 + 0.7 * expressiveness);
        let floor_center_y = 1.0 - (0.34 * 0.5) * floor_scale_y;
        let floor = FloorFrame {
            cx: 0.5,
            cy: 1.0 - (1.0 - floor_center_y) * field_height + rise,
            rx: 0.65 * floor_scale_x,
            ry: 0.34 * 0.5 * floor_scale_y * field_height,
            // The floor's opacity and the whole field's (`engine.ts:291-292`).
            alpha: (0.32 + 0.6 * self.drawn).min(1.0) * opacity,
            primary: drawn_colors[0],
            secondary: drawn_colors[1],
        };

        FieldFrame {
            presence,
            opacity,
            blobs,
            floor,
        }
    }
}

/// Paints one field into `bounds` (the canvas fills the aura's box).
fn paint_field(window: &mut Window, bounds: Bounds<Pixels>, frame: FieldFrame) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w <= 0.5 || h <= 0.5 || frame.opacity <= 0.001 || frame.presence <= 0.001 {
        return;
    }
    let left = f32::from(bounds.origin.x);
    let top = f32::from(bounds.origin.y);
    for blob in &frame.blobs {
        let center = point(px(left + blob.cx * w), px(top + blob.cy * h));
        paint_soft_ellipse(
            window,
            center,
            blob.rx * w,
            blob.ry * h,
            blob.color,
            None,
            blob.alpha,
            &VOICE_AURA_BLOB_STOPS,
        );
    }
    let center = point(px(left + frame.floor.cx * w), px(top + frame.floor.cy * h));
    // The floor's gradient goes from the first colour to the second by the 46 % stop, whose
    // opacity is 55 % (`voice-aura.css:121-128`).
    paint_soft_ellipse(
        window,
        center,
        frame.floor.rx * w,
        frame.floor.ry * h,
        frame.floor.primary,
        Some((frame.floor.secondary, 0.46)),
        frame.floor.alpha,
        &VOICE_AURA_FLOOR_STOPS,
    );
}

/// Paints a radial-looking soft ellipse with `color` at `alpha`: concentric elliptical bands whose
/// opacity follows `stops`, outermost first (`(radius fraction, opacity factor)`). The gpui
/// substitute for a CSS `radial-gradient`, which it cannot paint.
#[allow(clippy::too_many_arguments)]
fn paint_soft_ellipse(
    window: &mut Window,
    center: Point<Pixels>,
    rx: f32,
    ry: f32,
    color: Rgba,
    secondary: Option<(Rgba, f32)>,
    alpha: f32,
    stops: &[(f32, f32)],
) {
    if rx <= 0.25 || ry <= 0.25 || alpha <= 0.001 {
        return;
    }
    let bands = (rx.max(ry) / 5.0).clamp(10.0, 24.0) as usize;
    for band in (0..bands).rev() {
        let inner = band as f32 / bands as f32;
        let outer = (band + 1) as f32 / bands as f32;
        let mid = (inner + outer) * 0.5;
        let a = (gradient_alpha(stops, mid) * alpha).clamp(0.0, 1.0);
        if a < 0.002 {
            continue;
        }
        let band_color = match secondary {
            Some((other, fade)) => {
                let t = if fade > 1e-6 {
                    (mid / fade).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                mix(color, other, t)
            }
            None => color,
        };
        let mut builder = PathBuilder::fill();
        let cx = f32::from(center.x);
        let cy = f32::from(center.y);
        ellipse(&mut builder, cx, cy, rx * outer, ry * outer, false);
        if inner > 0.001 {
            ellipse(&mut builder, cx, cy, rx * inner, ry * inner, true);
        }
        if let Ok(path) = builder.build() {
            window.paint_path(path, Hsla::from(band_color).opacity(a));
        }
    }
}

const ELLIPSE_STEPS: usize = 32;

/// Adds an ellipse to `builder`; `reverse` winds the other way so the fill rule leaves a hole.
fn ellipse(builder: &mut PathBuilder, cx: f32, cy: f32, rx: f32, ry: f32, reverse: bool) {
    for step in 0..=ELLIPSE_STEPS {
        let t = step as f32 / ELLIPSE_STEPS as f32;
        let angle = if reverse { -TAU * t } else { TAU * t };
        let p = point(px(cx + rx * angle.cos()), px(cy + ry * angle.sin()));
        if step == 0 {
            builder.move_to(p);
        } else {
            builder.line_to(p);
        }
    }
    builder.close();
}

/// The opacity at radius fraction `r` along a `(radius, opacity)` stop list.
fn gradient_alpha(stops: &[(f32, f32)], r: f32) -> f32 {
    let Some((first_r, first_a)) = stops.first().copied() else {
        return 0.0;
    };
    if r <= first_r {
        return first_a;
    }
    for pair in stops.windows(2) {
        let (r0, a0) = pair[0];
        let (r1, a1) = pair[1];
        if r <= r1 {
            let t = if (r1 - r0).abs() < 1e-6 {
                0.0
            } else {
                (r - r0) / (r1 - r0)
            };
            return a0 + (a1 - a0) * t;
        }
    }
    stops.last().map_or(0.0, |s| s.1)
}

/// The easing curves the web uses for the entrance and exit (`EASE.pop` / `EASE.blurAway`,
/// `core/gsap.ts:62,49`).
pub const VOICE_AURA_SHOW_EASE: Ease = ease::POP;
/// See [`VOICE_AURA_SHOW_EASE`].
pub const VOICE_AURA_HIDE_EASE: Ease = ease::BLUR_AWAY;

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, Window, div, px};
    use mk_theme::Theme;

    use super::*;
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::open_window;

    fn approx(a: f32, b: f32, eps: f32) {
        assert!((a - b).abs() <= eps, "{a} != {b}");
    }

    #[test]
    fn looks_match_the_web() {
        let idle = voice_aura_look(VoiceAuraState::Idle);
        approx(idle.base, 0.5, 1e-6);
        approx(idle.bright, 0.62, 1e-6);
        approx(idle.tempo, 0.55, 1e-6);
        approx(idle.breathe, 0.08, 1e-6);
        let listening = voice_aura_look(VoiceAuraState::Listening);
        approx(listening.spread, 0.55, 1e-6);
        approx(listening.bright, 0.86, 1e-6);
        let speaking = voice_aura_look(VoiceAuraState::Speaking);
        approx(speaking.spread, 1.18, 1e-6);
        approx(speaking.ripple, 1.0, 1e-6);
        let thinking = voice_aura_look(VoiceAuraState::Thinking);
        approx(thinking.shimmer, 1.0, 1e-6);
        approx(thinking.tempo, 0.75, 1e-6);
    }

    #[test]
    fn blob_table_matches_the_web() {
        assert_eq!(VOICE_AURA_BLOBS.len(), 5);
        approx(VOICE_AURA_BLOBS[0].x, -0.34, 1e-6);
        approx(VOICE_AURA_BLOBS[2].w, 0.66, 1e-6);
        approx(VOICE_AURA_BLOBS[4].ph, 5.6, 1e-6);
        assert_eq!(VOICE_AURA_BLOBS[0].slot, 1);
        assert_eq!(VOICE_AURA_BLOBS[2].slot, 3);
    }

    #[test]
    fn attack_is_faster_than_release() {
        let dt = 1.0 / 60.0;
        let rose = voice_aura_level_step(0.0, 1.0, dt);
        let fell = 1.0 - voice_aura_level_step(1.0, 0.0, dt);
        assert!(rose > fell, "attack {rose} should beat release {fell}");
        // And it settles exactly.
        assert_eq!(voice_aura_level_step(1.0, 1.0, dt), 1.0);
        assert_eq!(voice_aura_level_step(0.0, 1.0, 10.0), 1.0);
    }

    #[test]
    fn timings_and_curves_match_the_web() {
        assert_eq!(VOICE_AURA_COLOR_FADE, Duration::from_millis(900));
        assert_eq!(VOICE_AURA_SHOW, Duration::from_millis(900));
        assert_eq!(VOICE_AURA_HIDE, Duration::from_millis(550));
        assert_eq!(VOICE_AURA_SHOW_EASE, ease::POP);
        assert_eq!(VOICE_AURA_HIDE_EASE, ease::BLUR_AWAY);
    }

    #[test]
    fn the_colour_fade_takes_the_web_duration() {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let start = motion::now();
        let mut fade = Tween::new(rgb(0x000000));
        fade.to_at(rgb(0xFFFFFF), VOICE_AURA_COLOR_FADE, ease::FLOW, start);
        advance(Duration::from_millis(450));
        let mid = fade.value_at(motion::now());
        assert!(mid.r > 0.05 && mid.r < 0.999, "mid-fade red = {}", mid.r);
        advance(Duration::from_millis(450));
        assert_eq!(fade.value_at(motion::now()), rgb(0xFFFFFF));
    }

    #[test]
    fn height_and_opacity_follow_the_engine() {
        let look = voice_aura_look(VoiceAuraState::Speaking);
        // At level 0 with no breath: base.
        approx(voice_aura_height(look, 0.0, 0.0, 0.6), 0.66, 1e-6);
        // At level 1 the reach (0.45 + 0.55·0.6 = 0.78) fills the rest, clamped at 1.08.
        let full = voice_aura_height(look, 1.0, 0.0, 1.0);
        approx(full, (0.66_f32 + 0.34 * 1.0_f32).min(1.08_f32), 1e-6);
        approx(voice_aura_opacity(look, 1.0, 1.0, 1.0), 0.94, 1e-6);
        approx(voice_aura_opacity(look, 1.0, 1.0, 1.0) * 0.0, 0.0, 1e-6);
    }

    #[test]
    fn blob_pose_matches_the_engine() {
        let look = voice_aura_look(VoiceAuraState::Listening);
        let pose = voice_aura_blob_pose(look, 0, 0.0, 0.5, 0.6, true);
        // Reduced: no drift, ripple 1; sway = 1 + .5·.6·.65.
        approx(pose.x, 0.5 - 0.34 * 0.55, 1e-6);
        approx(pose.y, 1.0 - 0.5 * 0.6 * 0.14, 1e-6);
        approx(pose.scale_y, 1.0 + 0.5 * 0.6 * 0.65, 1e-6);
        approx(pose.scale_x, 1.0 + (pose.scale_y - 1.0) * 0.6, 1e-6);
        // Listening has no shimmer.
        approx(pose.alpha, 1.0, 1e-6);
    }

    #[test]
    fn thinking_shimmer_varies_with_the_travelling_band() {
        let look = voice_aura_look(VoiceAuraState::Thinking);
        let a = voice_aura_blob_pose(look, 0, 0.0, 0.0, 0.6, false);
        let b = voice_aura_blob_pose(look, 0, 1.0, 0.0, 0.6, false);
        assert!(a.alpha >= 0.45 && a.alpha <= 1.0);
        assert!((a.alpha - b.alpha).abs() > 1e-4);
    }

    #[test]
    fn oled_is_monochrome() {
        for state in VoiceAuraState::ALL {
            let colors = VoiceAuraColors::themed(&Theme::oled(), state);
            approx(colors.primary.r, colors.primary.g, 1e-6);
            approx(colors.primary.g, colors.primary.b, 1e-6);
            approx(colors.primary.r, colors.secondary.r, 1e-6);
            approx(colors.primary.r, colors.tertiary.r, 1e-6);
            assert!(colors.primary.r > 0.9, "OLED should be white");
        }
        let light = VoiceAuraColors::monochrome(true);
        approx(light.primary.r, 0.55, 1e-6);
        assert!(light.primary.r < VoiceAuraColors::monochrome(false).primary.r);
    }

    #[test]
    fn themed_states_use_the_theme_roles() {
        let theme = Theme::dark();
        let idle = VoiceAuraColors::themed(&theme, VoiceAuraState::Idle);
        assert_eq!(idle.primary, theme.colors.accent);
        assert_eq!(idle.secondary, theme.colors.text);
        let listening = VoiceAuraColors::themed(&theme, VoiceAuraState::Listening);
        assert_eq!(listening.secondary, theme.colors.success);
        // Overrides win, per state over all.
        let red = rgb(0xFF0000);
        let blue = rgb(0x0000FF);
        let custom = VoiceAura::new("aura-colors", &theme)
            .colors(VoiceAuraColors::new(red, red, red))
            .state_colors(
                VoiceAuraState::Speaking,
                VoiceAuraColors::new(blue, blue, blue),
            );
        assert_eq!(custom.palette_for(VoiceAuraState::Idle).primary, red);
        assert_eq!(custom.palette_for(VoiceAuraState::Speaking).primary, blue);
    }

    struct AuraHost {
        visible: bool,
        state: VoiceAuraState,
        animate: bool,
    }

    impl Render for AuraHost {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            div()
                .relative()
                .w(px(360.0))
                .h(px(280.0))
                .overflow_hidden()
                .child(
                    VoiceAura::new("aura-test", &theme)
                        .state(self.state)
                        .level(0.6)
                        .visible(self.visible)
                        .animate(self.animate),
                )
        }
    }

    #[gpui::test]
    fn a_visible_aura_asks_for_frames(cx: &mut gpui::TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_, vcx) = open_window(cx, |_, _| AuraHost {
            visible: true,
            state: VoiceAuraState::Listening,
            animate: true,
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "a live field must ask for frames");
    }

    #[gpui::test]
    fn hidden_aura_is_idle(cx: &mut gpui::TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_, vcx) = open_window(cx, |_, _| AuraHost {
            visible: false,
            state: VoiceAuraState::Idle,
            animate: true,
        });
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_paints_still_and_asks_nothing(cx: &mut gpui::TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (_, vcx) = open_window(cx, |_, _| AuraHost {
            visible: true,
            state: VoiceAuraState::Speaking,
            animate: true,
        });
        assert_idle(vcx);
    }

    #[gpui::test]
    fn a_static_aura_asks_for_nothing(cx: &mut gpui::TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_, vcx) = open_window(cx, |_, _| AuraHost {
            visible: true,
            state: VoiceAuraState::Speaking,
            animate: false,
        });
        assert_idle(vcx);
    }

    #[gpui::test]
    fn hiding_settles_to_zero_frames(cx: &mut gpui::TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| AuraHost {
            visible: true,
            state: VoiceAuraState::Listening,
            animate: true,
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);
        vcx.update(|_, cx| {
            view.update(cx, |host, cx| {
                host.visible = false;
                cx.notify();
            });
        });
        settle(vcx);
        assert_idle(vcx);
    }
}
