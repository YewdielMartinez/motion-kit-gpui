//! `AiMascot`: a living assistant presence with two characters, the web `ai-mascot` component
//! (`packages/motion-kit/src/components/ai-mascot/`).
//!
//! - **`jelly`** (default) is a piece of gelatin (`jelly.ts`): a 32-point ring of springs for an
//!   outline, so a poke, a hop or a change of mood travels through it like a wave; squash/stretch,
//!   a core that glows, light that drifts inside, motes, rings of sound, a face on its own plane
//!   that lags the body, blinks, glances and sparkles.
//! - **`blob`** is the mochi with two ear nubs (`blob.ts`): a super-ellipse body with gaussian ears,
//!   a turning sheen, the same face and moods.
//! - **States** (`types.ts:3`): idle, listening, thinking, typing (three beads), speaking, happy,
//!   error, sleeping. Each is a target pose; every number of the pose is a damped spring, so a
//!   change retargets from wherever the character is and never restarts (README.md:5).
//! - **Voice:** [`AiMascot::level`] is a `0..=1` level the host feeds (the web's `setLevel`);
//!   [`AiMascot::simulate_voice`] stands in for the playground's made-up speech envelope.
//! - **Interactive:** [`AiMascot::interactive`] turns it into a button: it squashes under the
//!   pointer, dents where it is touched, hops, smiles, sparkles and fires
//!   [`AiMascot::on_poke`] / on `Enter` / `Space`.
//!
//! # Rendering
//!
//! It is painted on a GPUI `canvas` from a [`pose`] scene. GPUI has no radial gradients, no
//! arbitrary-path clipping and no blur, so [`paint`] documents each approximation (banded radials,
//! edge-darkening instead of a clip, a two-stop body gradient, no goo necks). The geometry (the
//! Catmull-Rom outline, the "lens" eyes/mouth, every spring and every timing) is the web's.
//!
//! # Frames
//!
//! Like the web, the mascot has life of its own (breathing, blinking, drifting light), so while
//! [`AiMascot::animate`] is on and motion is not reduced it asks for a frame every frame. That is
//! the documented exception of the kit's "0 frames at rest": a living character is never at rest.
//! With `animate(false)` or reduced motion it is a still pose, drawn at once, and asks for nothing
//! (`motion::testing::assert_idle`, feature `test-support`).
//!
//! # Pointer
//!
//! The web binds the window pointer so the eyes can follow it anywhere. A desktop component only
//! sees the pointer over itself, so [`AiMascot::follow`] follows it within the mascot and glances
//! on its own otherwise.
//!
//! ```ignore
//! AiMascot::new("assistant", &theme)
//!     .state(if busy { AiMascotState::Thinking } else { AiMascotState::Idle })
//!     .palette(AiMascotPalette::Aurora)
//!     .level(audio_level)
//!     .size(96.0)
//!     .interactive(true)
//!     .on_poke(move |_, cx| { /* say hi */ })
//! ```

mod paint;
mod palette;
mod pose;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    App, Bounds, ClickEvent, Div, ElementId, IntoElement, ParentElement, Pixels, RenderOnce,
    SharedString, StyleRefinement, Styled, Window, canvas, div, prelude::*, px,
};
use mk_theme::{Radius, Rgba, Theme};

use crate::focus;
use crate::motion;

use self::paint::paint_scene;
use self::palette::resolve;
use self::pose::{Anim, AnimOptions};

pub use self::pose::{
    AI_MASCOT_BLOB_BODY_SPRING, AI_MASCOT_BLOB_EARS_SPRING, AI_MASCOT_BLOB_EYES_SPRING,
    AI_MASCOT_BLOB_FACE_SPRING, AI_MASCOT_BLOB_JELLY_SPRING, AI_MASCOT_BLOB_LIGHT_SPRING,
    AI_MASCOT_BLOB_LIPS_SPRING, AI_MASCOT_DOT_ARC, AI_MASCOT_DOT_GAP, AI_MASCOT_DOT_HOP,
    AI_MASCOT_DOT_R, AI_MASCOT_DOT_RATE, AI_MASCOT_DOT_Y, AI_MASCOT_GRAVITY,
    AI_MASCOT_JELLY_BODY_SPRING, AI_MASCOT_JELLY_EYES_SPRING, AI_MASCOT_JELLY_FACE_SPRING,
    AI_MASCOT_JELLY_LIGHT_SPRING, AI_MASCOT_JELLY_LIPS_SPRING, AI_MASCOT_JELLY_SPRING,
    AI_MASCOT_JUMP, AI_MASCOT_MELT_C, AI_MASCOT_MELT_K, AI_MASCOT_MOTES, AI_MASCOT_RING_C,
    AI_MASCOT_RING_K, AI_MASCOT_RING_LIMIT, AI_MASCOT_RING_POINTS, AI_MASCOT_RING_S,
    AI_MASCOT_RINGS, AI_MASCOT_SPARKS, AI_MASCOT_WINDUP,
};

/// The moods of the assistant (`AiMascotState`, `types.ts:3`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AiMascotState {
    /// Breathes, blinks and follows the pointer (default).
    #[default]
    Idle,
    /// Leans in, wide eyes, sound rings arriving.
    Listening,
    /// Looks up and away, the core burns, the motes orbit.
    Thinking,
    /// Melts into three bouncing beads.
    Typing,
    /// Pulses with the voice, opens the mouth, sends rings.
    Speaking,
    /// Hops, smiles and sparkles.
    Happy,
    /// Shivers, tints and worries.
    Error,
    /// Settles flat, dims and breathes slowly.
    Sleeping,
}

impl AiMascotState {
    /// Every state, in the web's order (`AI_MASCOT_STATES`, `types.ts:60`).
    pub const ALL: [AiMascotState; 8] = [
        AiMascotState::Idle,
        AiMascotState::Listening,
        AiMascotState::Thinking,
        AiMascotState::Typing,
        AiMascotState::Speaking,
        AiMascotState::Happy,
        AiMascotState::Error,
        AiMascotState::Sleeping,
    ];

    /// The accessible name (`LABELS`, `types.ts:64-73`).
    pub fn label(self) -> &'static str {
        match self {
            AiMascotState::Idle => "Asistente en reposo",
            AiMascotState::Listening => "Asistente escuchando",
            AiMascotState::Thinking => "Asistente pensando",
            AiMascotState::Typing => "Asistente escribiendo",
            AiMascotState::Speaking => "Asistente hablando",
            AiMascotState::Happy => "Asistente contento",
            AiMascotState::Error => "Asistente con un problema",
            AiMascotState::Sleeping => "Asistente dormido",
        }
    }

    /// The short status shown next to the mascot (`STATUS`,
    /// `apps/playground/src/demos/ai-mascot/content.ts:17-26`).
    pub fn status(self) -> &'static str {
        match self {
            AiMascotState::Idle => "En reposo",
            AiMascotState::Listening => "Te escucha",
            AiMascotState::Thinking => "Pensando",
            AiMascotState::Typing => "Escribiendo",
            AiMascotState::Speaking => "Hablando",
            AiMascotState::Happy => "Contenta",
            AiMascotState::Error => "Algo falló",
            AiMascotState::Sleeping => "Dormida",
        }
    }

    /// The stable identifier (`data-mk-state`, the gallery's page keys).
    pub fn slug(self) -> &'static str {
        match self {
            AiMascotState::Idle => "idle",
            AiMascotState::Listening => "listening",
            AiMascotState::Thinking => "thinking",
            AiMascotState::Typing => "typing",
            AiMascotState::Speaking => "speaking",
            AiMascotState::Happy => "happy",
            AiMascotState::Error => "error",
            AiMascotState::Sleeping => "sleeping",
        }
    }
}

/// The character to draw (`AiMascotCharacter`, `types.ts:7`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AiMascotCharacter {
    /// A living piece of gelatin; the default (`jelly`).
    #[default]
    Jelly,
    /// The soft mochi with ears (`blob`).
    Blob,
}

impl AiMascotCharacter {
    pub const ALL: [AiMascotCharacter; 2] = [AiMascotCharacter::Jelly, AiMascotCharacter::Blob];

    pub fn slug(self) -> &'static str {
        match self {
            AiMascotCharacter::Jelly => "jelly",
            AiMascotCharacter::Blob => "blob",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AiMascotCharacter::Jelly => "Gelatina",
            AiMascotCharacter::Blob => "Mochi",
        }
    }
}

/// The named colour sets (`AiMascotPalette`, `types.ts:11`, `ai-mascot.css:123-159`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiMascotPalette {
    Aurora,
    Candy,
    Citrus,
    Ocean,
    Ember,
    /// The theme's chart colours (`--mk-chart-1`, `-7`, `-5`).
    Theme,
}

impl AiMascotPalette {
    pub const ALL: [AiMascotPalette; 6] = [
        AiMascotPalette::Aurora,
        AiMascotPalette::Candy,
        AiMascotPalette::Citrus,
        AiMascotPalette::Ocean,
        AiMascotPalette::Ember,
        AiMascotPalette::Theme,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            AiMascotPalette::Aurora => "aurora",
            AiMascotPalette::Candy => "candy",
            AiMascotPalette::Citrus => "citrus",
            AiMascotPalette::Ocean => "ocean",
            AiMascotPalette::Ember => "ember",
            AiMascotPalette::Theme => "theme",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AiMascotPalette::Aurora => "Aurora",
            AiMascotPalette::Candy => "Caramelo",
            AiMascotPalette::Citrus => "Cítrico",
            AiMascotPalette::Ocean => "Océano",
            AiMascotPalette::Ember => "Brasa",
            AiMascotPalette::Theme => "Tema",
        }
    }
}

/// Called when the mascot is poked (pointer, `Enter` or `Space`).
pub type PokeFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// The per-instance animation state (physics, springs, particles).
struct MascotAnim {
    character: AiMascotCharacter,
    engine: Option<Anim>,
    last_at: Instant,
    last_level: f32,
    last_animate: bool,
    press_at: f32,
}

impl MascotAnim {
    fn new(character: AiMascotCharacter, at: Instant) -> Self {
        Self {
            character,
            engine: None,
            last_at: at,
            last_level: f32::NAN,
            last_animate: true,
            press_at: -std::f32::consts::FRAC_PI_2,
        }
    }
}

/// A living assistant presence. See the [module docs](self).
#[derive(IntoElement)]
pub struct AiMascot {
    base: Div,
    id: ElementId,
    theme: Theme,
    state: AiMascotState,
    character: AiMascotCharacter,
    palette: Option<AiMascotPalette>,
    colors: Vec<Rgba>,
    level: f32,
    size: f32,
    wobble: f32,
    glow: f32,
    speed: f32,
    animate: bool,
    follow: bool,
    blink: bool,
    interactive: bool,
    focusable: bool,
    simulate_voice: bool,
    on_poke: Option<PokeFn>,
}

impl AiMascot {
    /// The default jelly (`state idle`, `aurora`, 96 px, breathing, not interactive).
    pub fn new(id: impl Into<ElementId>, theme: &Theme) -> Self {
        Self {
            base: div(),
            id: id.into(),
            theme: *theme,
            state: AiMascotState::Idle,
            character: AiMascotCharacter::Jelly,
            palette: None,
            colors: Vec::new(),
            level: 0.0,
            size: 96.0,
            wobble: 1.0,
            glow: 1.0,
            speed: 1.0,
            animate: true,
            follow: true,
            blink: true,
            interactive: false,
            focusable: true,
            simulate_voice: false,
            on_poke: None,
        }
    }

    #[must_use]
    pub fn state(mut self, state: AiMascotState) -> Self {
        self.state = state;
        self
    }

    /// `jelly` (default) or `blob`; changes in place, keeping the state and the level.
    #[must_use]
    pub fn character(mut self, character: AiMascotCharacter) -> Self {
        self.character = character;
        self
    }

    /// A named palette; `None` goes back to the character's default (aurora / theme).
    #[must_use]
    pub fn palette(mut self, palette: Option<AiMascotPalette>) -> Self {
        self.palette = palette;
        self
    }

    /// Up to three body colours; they win over the palette and cycle if fewer are given.
    #[must_use]
    pub fn colors(mut self, colors: impl IntoIterator<Item = Rgba>) -> Self {
        self.colors = colors.into_iter().collect();
        self
    }

    /// The voice's level, `0..=1` (`setLevel`; fine to pass every frame).
    #[must_use]
    pub fn level(mut self, level: f32) -> Self {
        self.level = if level.is_finite() {
            level.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self
    }

    /// Width and height in px, `24..=200` in practice (default 96, `--mk-ai-mascot-size`).
    #[must_use]
    pub fn size(mut self, size: f32) -> Self {
        self.size = size.clamp(8.0, 512.0);
        self
    }

    /// How much the jelly jiggles, `0..=2` (`wobble`; 0 = a still body). Jelly only.
    #[must_use]
    pub fn wobble(mut self, wobble: f32) -> Self {
        self.wobble = wobble.clamp(0.0, 2.0);
        self
    }

    /// Intensity of the halo and the light inside, `0..=2` (`glow`). Jelly only.
    #[must_use]
    pub fn glow(mut self, glow: f32) -> Self {
        self.glow = glow.clamp(0.0, 2.0);
        self
    }

    /// Tempo of its life, `0.25..=3` (`speed`). Jelly only.
    #[must_use]
    pub fn speed(mut self, speed: f32) -> Self {
        self.speed = speed.clamp(0.25, 3.0);
        self
    }

    /// Whether it lives on its own (breathing, blinking). `false` = a still pose, no frames.
    /// Reduced motion always behaves as `false`.
    #[must_use]
    pub fn animate(mut self, animate: bool) -> Self {
        self.animate = animate;
        self
    }

    /// The eyes follow the pointer while it is over the mascot, in idle and listening.
    #[must_use]
    pub fn follow(mut self, follow: bool) -> Self {
        self.follow = follow;
        self
    }

    /// Natural blinks.
    #[must_use]
    pub fn blink(mut self, blink: bool) -> Self {
        self.blink = blink;
        self
    }

    /// A button that reacts to press, click and keyboard (`role=button` on the web).
    #[must_use]
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    /// Keyboard focus (tab stop and ring); on by default when interactive.
    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// A stand-in for the playground's `speak()` envelope when no [`AiMascot::level`] is fed.
    #[must_use]
    pub fn simulate_voice(mut self, simulate: bool) -> Self {
        self.simulate_voice = simulate;
        self
    }

    /// Called on a pointer click, `Enter` or `Space`.
    #[must_use]
    pub fn on_poke(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_poke = Some(Rc::new(f));
        self
    }

    fn options(&self) -> AnimOptions {
        AnimOptions {
            wobble: self.wobble,
            glow: self.glow,
            speed: self.speed,
            follow: self.follow,
            blink: self.blink,
            size: self.size,
            simulate_voice: self.simulate_voice,
        }
    }
}

impl Styled for AiMascot {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for AiMascot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let options = self.options();
        let AiMascot {
            base,
            id,
            theme,
            state,
            character,
            palette,
            colors,
            level,
            size,
            animate,
            interactive,
            focusable,
            on_poke,
            ..
        } = self;
        let reduced = motion::reduced_motion();
        let still = reduced || !animate;
        let follow = options.follow;
        let colors_resolved = resolve(character, palette, &colors, &theme);
        let at = motion::now();

        let state_id = ElementId::NamedChild(
            Box::new(id.clone()),
            SharedString::new_static("ai-mascot-anim"),
        );
        let anim_state =
            window.use_keyed_state(state_id, cx, |_, _| MascotAnim::new(character, at));
        let bounds_cell: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::new(Cell::new(None));
        let bounds_for_canvas = bounds_cell.clone();

        let (scene, running) = anim_state.update(cx, |st, _| {
            let rebuild = st.character != character || st.engine.is_none();
            if rebuild {
                st.character = character;
                st.engine = Some(Anim::new(character, state, level, options));
                st.last_at = at;
                st.last_level = level;
            }
            let Some(anim) = st.engine.as_mut() else {
                return (paint::Scene::default(), false);
            };
            anim.set_options(options);
            anim.set_still(still);
            if (level - st.last_level).abs() > 1e-6 {
                anim.set_level(level);
                st.last_level = level;
            }
            anim.set_state(state);
            let dt = at
                .saturating_duration_since(st.last_at)
                .as_secs_f32()
                .min(0.2);
            if still {
                if st.last_animate {
                    st.last_at = at;
                }
                anim.settle();
            } else {
                anim.tick(dt, false);
            }
            st.last_animate = !still;
            st.last_at = at;
            let scene = anim.scene(still);
            (scene, !still)
        });
        if running {
            motion::request_frame(window);
        }

        // The canvas: the prepaint records the bounds so pointer handlers can read a local point.
        let canvas_scene = scene;
        let colors_for_canvas = colors_resolved;
        let drawing = canvas(
            move |bounds, _, _| {
                bounds_for_canvas.set(Some(bounds));
            },
            move |bounds, (), window, _| {
                paint_scene(&canvas_scene, bounds, &colors_for_canvas, window);
            },
        )
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full();

        let mut el = div()
            .id(id.clone())
            .relative()
            .flex_none()
            .w(px(size))
            .h(px(size))
            .rounded(px(Radius::FULL))
            .when(interactive, |d| d.cursor_pointer())
            .child(drawing);

        // The eyes follow the pointer even when the mascot is not a button (the web binds the
        // window pointer for any mascot with `follow`); the hover squash is for buttons only.
        let hover_state = anim_state.clone();
        el = el.on_hover(move |hovered, window, cx| {
            let hovered = *hovered;
            hover_state.update(cx, |st, _| {
                if let Some(anim) = st.engine.as_mut() {
                    if interactive {
                        anim.set_hovered(hovered);
                    }
                    if !hovered {
                        anim.set_pointer(None);
                    }
                }
            });
            window.refresh();
        });

        if follow {
            let move_state = anim_state.clone();
            let move_bounds = bounds_cell.clone();
            let size_for_move = size;
            el = el.on_mouse_move(move |event, window, cx| {
                if let Some(bounds) = move_bounds.get() {
                    let w = f32::from(bounds.size.width).max(1.0);
                    let h = f32::from(bounds.size.height).max(1.0);
                    let dx = (f32::from(event.position.x) - f32::from(bounds.origin.x)) - w / 2.0;
                    let dy = (f32::from(event.position.y) - f32::from(bounds.origin.y)) - h / 2.0;
                    let scale = w.max(h) / size_for_move;
                    move_state.update(cx, |st, _| {
                        if let Some(anim) = st.engine.as_mut() {
                            anim.set_pointer(Some((dx * scale, dy * scale)));
                        }
                    });
                }
                window.refresh();
            });
        }

        if interactive {
            let down_state = anim_state.clone();
            let down_bounds = bounds_cell;
            el = el.on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
                let angle = if let Some(bounds) = down_bounds.get() {
                    let w = f32::from(bounds.size.width).max(1.0);
                    let h = f32::from(bounds.size.height).max(1.0);
                    let vx =
                        ((f32::from(event.position.x) - f32::from(bounds.origin.x)) / w) * 120.0;
                    let vy =
                        ((f32::from(event.position.y) - f32::from(bounds.origin.y)) / h) * 120.0;
                    let cy = if character == AiMascotCharacter::Jelly {
                        69.0
                    } else {
                        62.0
                    };
                    let mut angle = (vy - cy).atan2(vx - 60.0);
                    if !angle.is_finite() {
                        angle = -std::f32::consts::FRAC_PI_2;
                    }
                    angle
                } else {
                    -std::f32::consts::FRAC_PI_2
                };
                down_state.update(cx, |st, _| {
                    st.press_at = angle;
                    if let Some(anim) = st.engine.as_mut() {
                        anim.press_down(angle);
                    }
                });
                window.refresh();
            });

            let up_state = anim_state.clone();
            el = el.on_mouse_up(gpui::MouseButton::Left, move |_, window, cx| {
                up_state.update(cx, |st, _| {
                    if let Some(anim) = st.engine.as_mut() {
                        anim.set_held(false);
                    }
                });
                window.refresh();
            });
            let out_state = anim_state.clone();
            el = el.on_mouse_up_out(gpui::MouseButton::Left, move |_, window, cx| {
                out_state.update(cx, |st, _| {
                    if let Some(anim) = st.engine.as_mut() {
                        anim.set_held(false);
                    }
                });
                window.refresh();
            });

            let click_state = anim_state.clone();
            let click_poke = on_poke.clone();
            el = el.on_click(move |event: &ClickEvent, window, cx| {
                let angle = match event {
                    ClickEvent::Keyboard(_) => -std::f32::consts::FRAC_PI_2,
                    ClickEvent::Mouse(_) => click_state.read(cx).press_at,
                };
                click_state.update(cx, |st, _| {
                    if let Some(anim) = st.engine.as_mut() {
                        anim.poke(angle);
                    }
                });
                if let Some(f) = &click_poke {
                    f(window, cx);
                }
                window.refresh();
            });
        }

        let focus_handle = (interactive && focusable).then(|| focus::handle(window, cx, &id));
        el = focus::wire(el, focus_handle, &id, size / 2.0, theme.focus_ring());
        base.child(el)
    }
}

#[cfg(test)]
mod tests;
