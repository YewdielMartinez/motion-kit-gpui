//! `AgentDots`: the web `voice-dots` component, four round dots that breathe, listen, think and
//! speak (`packages/motion-kit/src/components/voice-dots/`).
//!
//! The web drives each dot's height with a per-frame spring that rises fast and falls slower
//! (`stiffness 0.5` up / `0.18` down, velocity `* 0.6`, `voice-dots/engine.ts:155-158`). Here that
//! becomes one [`SpringValue`] per dot, retargeted every frame with the continuous equivalent of
//! those 60 fps constants (`RISE_SPRING` / `FALL_SPRING`): `k = damping · stiffness / Δt²`,
//! `c = (1 − damping) / Δt`, `Δt = 1/60 s`. Positions ease with the web's `1 − e^{-0.35 dt}`
//! (`engine.ts:133`, `21 s⁻¹` in continuous time).
//!
//! - **States:** `idle` breathes one dot after another (`1 + 0.18 · max(0, sin(3.2 t − 0.7 i))`,
//!   `engine.ts:139-141`); `listening` stretches each dot with its band of the voice (`size + level ·
//!   3.2 size`, `:142-143`); `thinking` gathers them into a turning ring (`:144-149`); `speaking`
//!   rides a travelling wave, using the given levels or the web's demo `0.55` (`:150-154`).
//! - **Simulated input:** [`AgentDots::simulate_listening`] mirrors the playground demo
//!   (`ControlShowcase.tsx:23`): `0.12 + 0.7 · |sin(t / 420 ms + i)|` on each dot.
//! - **Colour:** the text colour (55 % while idle) or the six chart colours (`voice-dots.css:32-53`).
//! - **Zero frames at rest / reduced motion:** the activity loop asks for frames only while painted;
//!   under [`motion::reduced_motion`] the dots stay at `size`, the colour carries the state
//!   (`voice-dots.css:56-63`) and no frames are asked.
//!
//! ```ignore
//! AgentDots::new("voice", &theme)
//!     .state(AgentDotsState::Listening)
//!     .count(4)
//!     .size(15.0)
//!     .simulate_listening(true)
//! ```

use std::f32::consts::TAU;
use std::time::Instant;

use gpui::{
    App, Div, ElementId, Hsla, IntoElement, RenderOnce, Rgba, SharedString, StyleRefinement,
    Styled, Window, div, prelude::*, px,
};
use mk_theme::{Radius, Theme, motion::Spring};

use crate::motion::{self, SpringValue};

/// Dot size in px (`--mk-voice-size`, `voice-dots.css:5`; the playground uses 15).
pub const AGENT_DOTS_SIZE: f32 = 12.0;
/// Gap between dots (`gap: calc(var(--mk-voice-size) * 0.9)`, `voice-dots.css:16`).
pub const AGENT_DOTS_GAP_RATIO: f32 = 0.9;
/// The web clamps the count to `3…6` (`voice-dots/engine.ts:57`).
pub const AGENT_DOTS_MIN: usize = 3;
/// See [`AGENT_DOTS_MIN`].
pub const AGENT_DOTS_MAX: usize = 6;
/// `--mk-voice-size * 8` (`voice-dots.css:9`).
pub const AGENT_DOTS_MIN_WIDTH: f32 = 8.0;
/// `--mk-voice-size * 4.6` (`voice-dots.css:10`).
pub const AGENT_DOTS_HEIGHT: f32 = 4.6;
/// The web's per-frame rise stiffness (`voice-dots/engine.ts:156`).
pub const AGENT_DOTS_WEB_RISE_STIFFNESS: f32 = 0.5;
/// The web's per-frame fall stiffness (`voice-dots/engine.ts:156`).
pub const AGENT_DOTS_WEB_FALL_STIFFNESS: f32 = 0.18;
/// The web's per-frame velocity retention (`voice-dots/engine.ts:157`).
pub const AGENT_DOTS_WEB_DAMPING: f32 = 0.6;
/// The frame step the web constants assume (`requestAnimationFrame`, 60 fps).
pub const AGENT_DOTS_WEB_FRAME: f32 = 1.0 / 60.0;

/// Continuous spring matching the web's per-frame rise constants (`voice-dots/engine.ts:156-158`).
pub const AGENT_DOTS_RISE_SPRING: Spring = Spring::new(
    AGENT_DOTS_WEB_DAMPING * AGENT_DOTS_WEB_RISE_STIFFNESS
        / (AGENT_DOTS_WEB_FRAME * AGENT_DOTS_WEB_FRAME),
    (1.0 - AGENT_DOTS_WEB_DAMPING) / AGENT_DOTS_WEB_FRAME,
);
/// Continuous spring matching the web's per-frame fall constants.
pub const AGENT_DOTS_FALL_SPRING: Spring = Spring::new(
    AGENT_DOTS_WEB_DAMPING * AGENT_DOTS_WEB_FALL_STIFFNESS
        / (AGENT_DOTS_WEB_FRAME * AGENT_DOTS_WEB_FRAME),
    (1.0 - AGENT_DOTS_WEB_DAMPING) / AGENT_DOTS_WEB_FRAME,
);

/// Chart colours the web uses for `colorful` (`voice-dots.css:36-53`).
const CHART_COLORS: [u32; 6] = [0x2A78D6, 0xE34948, 0xEDA100, 0x1BAF7A, 0x6250D6, 0xEB6834];

/// The four states of a voice conversation (`VoiceState`, `voice-dots/engine.ts:21`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AgentDotsState {
    /// Breathing, one dot after another (`engine.ts:139-141`).
    #[default]
    Idle,
    /// Each dot follows a band of the voice (`engine.ts:142-143`).
    Listening,
    /// The dots gather into a turning ring (`engine.ts:144-149`).
    Thinking,
    /// They ride a travelling wave (`engine.ts:150-154`).
    Speaking,
}

impl AgentDotsState {
    /// The web's accessible status text (`voice-dots/engine.ts:47`).
    pub fn label(self) -> &'static str {
        match self {
            AgentDotsState::Idle => "Asistente en espera",
            AgentDotsState::Listening => "Escuchando…",
            AgentDotsState::Thinking => "Pensando…",
            AgentDotsState::Speaking => "Hablando…",
        }
    }
}

/// Position and height of dot `index` at `time_s`, before the spring (`voice-dots/engine.ts:134-155`).
///
/// `level` is the voice's level for that dot (`0..=1`). When `simulate` is set and there is no
/// level, listening uses the playground's sine (`ControlShowcase.tsx:23`); speaking falls back to
/// the web's demo `0.55`.
pub fn agent_dot_pose(
    state: AgentDotsState,
    index: usize,
    count: usize,
    size: f32,
    time_s: f32,
    level: Option<f32>,
    simulate: bool,
) -> (f32, f32, f32) {
    let i = index as f32;
    match state {
        AgentDotsState::Idle => {
            let s = (time_s * 3.2 - i * 0.7).sin().max(0.0);
            (size * (1.0 + 0.18 * s), 0.0, -2.0 * s)
        }
        AgentDotsState::Listening => {
            let level = level.unwrap_or_else(|| {
                if simulate {
                    let ms = f64::from(time_s) * 1000.0;
                    (0.12 + 0.7 * (ms / 420.0 + f64::from(i)).sin().abs()) as f32
                } else {
                    0.0
                }
            });
            (size + level.clamp(0.0, 1.0) * size * 3.2, 0.0, 0.0)
        }
        AgentDotsState::Thinking => {
            let angle = time_s * 4.0 + (i / count as f32) * TAU;
            let ring = size * 1.2;
            let home = (i - (count as f32 - 1.0) / 2.0) * (size + size * AGENT_DOTS_GAP_RATIO);
            (size, angle.cos() * ring - home, angle.sin() * ring)
        }
        AgentDotsState::Speaking => {
            let wave = 0.5 + 0.5 * (time_s * 9.0 - i * 0.9).sin();
            let voice = level.unwrap_or(0.55).clamp(0.0, 1.0);
            (size + wave * voice * size * 2.4, 0.0, 0.0)
        }
    }
}

/// The playground's simulated listening level (`ControlShowcase.tsx:23`).
pub fn simulated_level(time_s: f32, index: usize) -> f32 {
    let ms = f64::from(time_s) * 1000.0;
    (0.12 + 0.7 * (ms / 420.0 + f64::from(index as f32)).sin().abs()) as f32
}

/// Dots that breathe, listen, think and speak; see the [module docs](self).
#[derive(IntoElement)]
pub struct AgentDots {
    base: Div,
    id: ElementId,
    theme: Theme,
    state: AgentDotsState,
    count: usize,
    size: f32,
    colorful: bool,
    levels: Vec<f32>,
    simulate: bool,
}

impl AgentDots {
    pub fn new(id: impl Into<ElementId>, theme: &Theme) -> Self {
        Self {
            base: div(),
            id: id.into(),
            theme: *theme,
            state: AgentDotsState::Idle,
            count: 4,
            size: AGENT_DOTS_SIZE,
            colorful: false,
            levels: Vec::new(),
            simulate: false,
        }
    }

    pub fn state(mut self, state: AgentDotsState) -> Self {
        self.state = state;
        self
    }

    /// Dots, clamped to `3…6` (`voice-dots/engine.ts:57`).
    pub fn count(mut self, count: usize) -> Self {
        self.count = count.clamp(AGENT_DOTS_MIN, AGENT_DOTS_MAX);
        self
    }

    /// Dot size in px (`--mk-voice-size`, `voice-dots.css:5`).
    pub fn size(mut self, size: f32) -> Self {
        self.size = size.max(4.0);
        self
    }

    /// The chart colours instead of the text colour (`voice-dots.css:32-53`).
    pub fn colorful(mut self, colorful: bool) -> Self {
        self.colorful = colorful;
        self
    }

    /// One level for all dots, `0..=1`.
    pub fn level(mut self, level: f32) -> Self {
        self.levels = vec![level];
        self
    }

    /// One level per dot, `0..=1` (`setLevel`, `voice-dots/engine.ts:194-200`).
    pub fn levels(mut self, levels: impl IntoIterator<Item = f32>) -> Self {
        self.levels = levels.into_iter().collect();
        self
    }

    /// Use the playground's simulated listening input (`ControlShowcase.tsx:23`).
    pub fn simulate_listening(mut self, simulate: bool) -> Self {
        self.simulate = simulate;
        self
    }
}

impl Styled for AgentDots {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

struct DotSpring {
    height: SpringValue,
    x: f32,
    y: f32,
}

struct DotsAnim {
    initialized: bool,
    start: Instant,
    last_at: Instant,
    dots: Vec<DotSpring>,
}

impl Default for DotsAnim {
    fn default() -> Self {
        let now = motion::now();
        Self {
            initialized: false,
            start: now,
            last_at: now,
            dots: Vec::new(),
        }
    }
}

#[derive(Clone, Copy)]
struct DotVisual {
    height: f32,
    x: f32,
    y: f32,
}

fn chart_color(index: usize) -> Rgba {
    mk_theme::rgb(CHART_COLORS[index % CHART_COLORS.len()])
}

impl RenderOnce for AgentDots {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let AgentDots {
            base,
            id,
            theme,
            state,
            count,
            size,
            colorful,
            levels,
            simulate,
        } = self;
        let c = theme.colors;
        let at = motion::now();
        let reduced = motion::reduced_motion();
        let gap = size * AGENT_DOTS_GAP_RATIO;
        let row_width = (count as f32 * size + (count.saturating_sub(1)) as f32 * gap)
            .max(size * AGENT_DOTS_MIN_WIDTH);

        let state_id = ElementId::NamedChild(
            Box::new(id.clone()),
            SharedString::new_static("agent-dots-state"),
        );
        let state_entity = window.use_keyed_state(state_id, cx, |_, _| DotsAnim::default());
        let win: &Window = window;
        let visuals = state_entity.update(cx, |anim, _| {
            if !anim.initialized {
                anim.initialized = true;
                anim.start = at;
                anim.last_at = at;
                anim.dots = (0..count)
                    .map(|_| DotSpring {
                        height: SpringValue::new(size, AGENT_DOTS_RISE_SPRING)
                            .with_rest(0.01, 0.05),
                        x: 0.0,
                        y: 0.0,
                    })
                    .collect();
            }
            if anim.dots.len() != count {
                anim.dots = (0..count)
                    .map(|_| DotSpring {
                        height: SpringValue::new(size, AGENT_DOTS_RISE_SPRING)
                            .with_rest(0.01, 0.05),
                        x: 0.0,
                        y: 0.0,
                    })
                    .collect();
            }
            let dt = at
                .saturating_duration_since(anim.last_at)
                .as_secs_f32()
                .min(0.25);
            anim.last_at = at;
            // The web's `k = 1 - exp(-0.35 dt)` at 60 fps is ~21 s^-1 in continuous time.
            let k = if dt > 0.0 {
                1.0 - (-21.0 * dt).exp()
            } else {
                0.0
            };
            let time_s = at.saturating_duration_since(anim.start).as_secs_f32();

            anim.dots
                .iter_mut()
                .enumerate()
                .map(|(index, dot)| {
                    let level = levels
                        .get(index % levels.len().max(1))
                        .copied()
                        .or_else(|| levels.first().copied());
                    let (target_h, target_x, target_y) = if reduced {
                        (size, 0.0, 0.0)
                    } else {
                        agent_dot_pose(state, index, count, size, time_s, level, simulate)
                    };
                    let spring = if target_h > dot.height.value() {
                        AGENT_DOTS_RISE_SPRING
                    } else {
                        AGENT_DOTS_FALL_SPRING
                    };
                    dot.height.set_spring(spring);
                    dot.height.set_target_at(target_h, at);
                    let height = dot.height.tick(win).max(size * 0.8);
                    dot.x += (target_x - dot.x) * k;
                    dot.y += (target_y - dot.y) * k;
                    DotVisual {
                        height,
                        x: dot.x,
                        y: dot.y,
                    }
                })
                .collect::<Vec<_>>()
        });

        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(gap))
            .h_full();
        for (index, dot) in visuals.iter().enumerate() {
            let color = if reduced && state == AgentDotsState::Listening {
                Hsla::from(c.accent)
            } else if colorful {
                Hsla::from(chart_color(index))
            } else {
                Hsla::from(c.text)
            };
            let color = if state == AgentDotsState::Idle {
                color.opacity(0.55)
            } else if reduced && state == AgentDotsState::Thinking {
                color.opacity(0.75)
            } else {
                color
            };
            row = row.child(
                div()
                    .flex_none()
                    .w(px(size))
                    .h(px(dot.height))
                    .relative()
                    .left(px(dot.x))
                    .top(px(dot.y))
                    .rounded(px(Radius::FULL))
                    .bg(color),
            );
        }

        base.id(id)
            .flex_none()
            .w(px(row_width))
            .h(px(size * AGENT_DOTS_HEIGHT))
            .flex()
            .items_center()
            .justify_center()
            .child(row)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext, Window, div};

    use super::*;
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame,
    };
    use crate::testing::open_window;

    #[test]
    fn rise_spring_is_stiffer_than_fall() {
        let rise = AGENT_DOTS_RISE_SPRING;
        let fall = AGENT_DOTS_FALL_SPRING;
        assert!(rise.stiffness > fall.stiffness);
        assert!(rise.position(0.1) > fall.position(0.1));
    }

    #[test]
    fn simulated_levels_follow_the_playground() {
        assert!((simulated_level(0.0, 0) - 0.12).abs() < 1e-6);
        for i in 0..6 {
            for step in 0..20 {
                let level = simulated_level(step as f32 * 0.05, i);
                assert!((0.12..=0.82).contains(&level), "{level}");
            }
        }
    }

    #[test]
    fn poses_match_the_web() {
        let (h, _, _) = agent_dot_pose(AgentDotsState::Idle, 0, 4, 12.0, 0.0, None, false);
        assert!((h - 12.0).abs() < 1e-6);
        let (h, _, _) =
            agent_dot_pose(AgentDotsState::Listening, 0, 4, 12.0, 0.0, Some(1.0), false);
        assert!((h - 12.0 * 4.2).abs() < 1e-4);
        let (h, _, _) = agent_dot_pose(AgentDotsState::Speaking, 0, 4, 12.0, 0.0, None, false);
        assert!((12.0..=12.0 + 12.0 * 2.4).contains(&h));
        let (_, _, y) = agent_dot_pose(AgentDotsState::Idle, 0, 4, 12.0, 0.0, None, false);
        assert_eq!(y, 0.0);
    }

    struct DotsHost {
        state: AgentDotsState,
    }

    impl Render for DotsHost {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            div().p(px(20.0)).child(
                AgentDots::new("dots-test", &theme)
                    .state(self.state)
                    .count(4)
                    .size(15.0)
                    .simulate_listening(true),
            )
        }
    }

    #[gpui::test]
    fn reduced_motion_paints_still_and_asks_nothing(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (_, vcx) = open_window(cx, |_, _| DotsHost {
            state: AgentDotsState::Listening,
        });
        assert_idle(vcx);
    }

    #[gpui::test]
    fn the_loop_asks_for_frames_while_active(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_, vcx) = open_window(cx, |_, _| DotsHost {
            state: AgentDotsState::Listening,
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "the activity loop must ask for frames"
        );
    }
}
