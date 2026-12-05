//! Movimiento: the frame counter (with the reduced-motion switch), the curves and springs of
//! `mk_theme`, and one live section per group of motion primitives of `mk_ui::motion`.
//!
//! Every primitive group has its own file with a `blocks` function that returns the examples of
//! that group and a `Demo` struct with its state (kept in [`State`]):
//!
//! | file | group |
//! |---|---|
//! | `basics.rs` | `Tween`, `SpringValue`, `Stagger`, `state_layer`, `DISABLED_OPACITY`, `elevation` |
//! | `elements.rs` | `press_squash`, `shake`, `ring_pulse`, `enter` / `exit`, `collapse` |
//! | `text.rs` | `RollingText`, `TweenNumber` |
//! | `indicator.rs` | `SlideIndicator` (`SWATCH` and `DOCK_PILL`), `Morph` |
//! | `reflow.rs` | `ReflowState`, `reflow_container`, `reflow_item`, `ReflowEnter` |
//! | `canvas.rs` | `Burst`, `DrawPath`, `Confetti` |
//!
//! Handlers that start an animation go through [`play`] so the frame counter measures it. Each
//! example shows a compile-checked snippet from `snippets/motion.rs` (keys in [`SNIPPETS`]).

mod basics;
mod canvas;
mod curves;
mod elements;
mod frames;
mod indicator;
mod reflow;
mod springs;
mod text;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, FontWeight, IntoElement, SharedString,
    Window, div, prelude::*, px,
};
use mk_ui::{Button, Icon};

use super::P;
use crate::app::Gallery;

/// Snippet keys of this page (declared in `snippets/motion.rs`).
pub const SNIPPETS: &[&str] = &[
    "motion",
    "motion-web-curves",
    "motion-gsap-elastic",
    "motion-springs",
    "motion-reduced",
    "motion-tween",
    "motion-spring-value",
    "motion-stagger",
    "motion-flow-in",
    "motion-state-layer",
    "motion-press",
    "motion-shake",
    "motion-ring",
    "motion-enter-exit",
    "motion-collapse",
    "motion-rolling-text",
    "motion-tween-number",
    "motion-slide-indicator",
    "motion-morph",
    "motion-burst",
    "motion-draw-path",
    "motion-confetti",
];

/// State of the page (kept in `Gallery::state`).
pub struct State {
    /// Times the page was rendered: one per frame while something animates, none at rest.
    pub frames: u64,
    /// `frames` value at which the last playback started.
    mark: u64,
    /// Playback speed of the desktop curves (index into `curves::SPEEDS`).
    speed: usize,
    runs: [usize; 5],
    /// Playback speed of the web curves and springs (index into `curves::WEB_SPEEDS`).
    web_speed: usize,
    web_runs: [usize; 30],
    spring_runs: [usize; 9],
    basics: basics::Demo,
    elements: elements::Demo,
    text: text::Demo,
    indicator: indicator::Demo,
    reflow: reflow::Demo,
    canvas: canvas::Demo,
}

impl Default for State {
    fn default() -> Self {
        Self {
            frames: 0,
            // The first render counts as the start.
            mark: 1,
            speed: 3,
            runs: [0; 5],
            web_speed: 1,
            web_runs: [0; 30],
            spring_runs: [0; 9],
            basics: basics::Demo::default(),
            elements: elements::Demo::default(),
            text: text::Demo::default(),
            indicator: indicator::Demo::default(),
            reflow: reflow::Demo::default(),
            canvas: canvas::Demo::default(),
        }
    }
}

impl State {
    /// Marks the start of a playback: the render the click itself causes is not counted.
    pub fn play(&mut self) {
        self.mark = self.frames + 1;
    }

    /// Frames rendered since the last playback started.
    pub fn since_play(&self) -> u64 {
        self.frames.saturating_sub(self.mark)
    }
}

/// Click handler that updates the page state and repaints.
pub(super) fn on_click(
    this: &Entity<Gallery>,
    f: impl Fn(&mut State) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |_, _, cx| {
        this.update(cx, |g, cx| {
            f(g.state::<State>());
            cx.notify();
        })
    }
}

/// Change handler (segmented controls) that updates the page state and repaints.
pub(super) fn on_change(
    this: &Entity<Gallery>,
    f: impl Fn(&mut State, usize) + 'static,
) -> impl Fn(usize, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |ix, _, cx| {
        this.update(cx, |g, cx| {
            f(g.state::<State>(), ix);
            cx.notify();
        })
    }
}

/// Heading that opens a group of examples.
fn heading(p: &P, es: &'static str, en: &'static str, lote: &'static str) -> AnyElement {
    let c = p.t.colors;
    div()
        .pt(px(12.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(
            div()
                .flex_none()
                .whitespace_nowrap()
                .text_size(px(20.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(p.tr(es, en)),
        )
        .child(
            div()
                .min_w_0()
                .whitespace_nowrap()
                .font_family(p.t.typography.mono_family)
                .text_size(px(11.0))
                .text_color(c.muted)
                .child(lote),
        )
        .into_any_element()
}

/// A button that starts a demo: marks the playback for the frame counter, then runs `f` on the
/// page state.
pub(super) fn play(
    p: &P,
    id: impl Into<SharedString>,
    label: &'static str,
    f: impl Fn(&mut State) + 'static,
) -> Button {
    Button::tonal(id, &p.t, label)
        .icon(Icon::Send)
        .on_click(on_click(&p.this, move |s| {
            s.play();
            f(s);
        }))
}

/// A quiet button for secondary actions (reset, step back); it does not start a playback.
pub(super) fn quiet(
    p: &P,
    id: impl Into<SharedString>,
    label: &'static str,
    f: impl Fn(&mut State) + 'static,
) -> Button {
    Button::ghost(id, &p.t, label).on_click(on_click(&p.this, f))
}

/// The recessed area where a demo plays.
pub(super) fn well(p: &P) -> Div {
    div()
        .p(px(16.0))
        .rounded(px(12.0))
        .bg(p.t.colors.surface_0)
        .flex()
        .flex_col()
        .gap(px(12.0))
}

/// A wrapping row of controls.
pub(super) fn controls(gap: f32) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(gap))
}

/// The cell of a wrapping grid of cards.
fn card(p: &P, w: f32) -> Div {
    div()
        .w(px(w))
        .flex_none()
        .p(px(12.0))
        .rounded(px(14.0))
        .bg(p.t.colors.surface_0)
        .flex()
        .flex_col()
        .gap(px(10.0))
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    // The render itself is the frame being counted.
    g.state::<State>().frames += 1;

    let mut blocks = vec![frames::block(g, p)];
    blocks.push(heading(p, "Núcleo", "Core", "mk_ui::motion"));
    blocks.extend(basics::blocks(g, p, window));
    blocks.push(heading(p, "Elementos", "Elements", "mk_ui::motion"));
    blocks.extend(elements::blocks(g, p));
    blocks.push(heading(
        p,
        "Cifras y texto",
        "Numbers and text",
        "mk_ui::motion",
    ));
    blocks.extend(text::blocks(g, p, window));
    blocks.push(heading(
        p,
        "Indicador y morph",
        "Indicator and morph",
        "mk_ui::motion",
    ));
    blocks.extend(indicator::blocks(g, p, window));
    blocks.push(heading(
        p,
        "Reflow (FLIP)",
        "Reflow (FLIP)",
        "mk_ui::motion",
    ));
    blocks.extend(reflow::blocks(g, p));
    blocks.push(heading(p, "Canvas", "Canvas", "mk_ui::motion"));
    blocks.extend(canvas::blocks(g, p));

    blocks.push(heading(
        p,
        "Curvas y resortes",
        "Curves and springs",
        "mk_theme",
    ));
    blocks.extend(curves::blocks(g, p));
    blocks.extend(springs::blocks(g, p));
    p.section_page(
        p.tr(
            "Movimiento solo como respuesta (hover, pulsación, apertura), nunca en reposo. Cada primitiva de mk_ui::motion tiene aquí su demo en vivo; al terminar la animación no queda ningún frame programado (míralo en el contador).",
            "Motion only as a response (hover, press, opening), never at rest. Every primitive of mk_ui::motion has its live demo here; once an animation ends no frame stays scheduled (watch the counter).",
        ),
        blocks,
    )
}
