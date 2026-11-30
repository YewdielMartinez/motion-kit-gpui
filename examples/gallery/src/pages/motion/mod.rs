//! Movimiento: the frame counter, the curves and springs of `mk_theme`, and one section per
//! group of motion primitives of `mk_ui::motion`.
//!
//! Every primitive group has its own file with a `blocks` function that returns the examples of
//! that group, so the agents that build them touch only their file:
//!
//! | file | group | lote |
//! |---|---|---|
//! | `basics.rs` | `Tween`, `SpringValue`, `stagger`, `state_layer` | 1a |
//! | `elements.rs` | `press_squash`, `shake`, `ring_pulse`, `enter` / `exit`, `collapse` | 1b |
//! | `text.rs` | `RollingText`, `TweenNumber` | 1c |
//! | `indicator.rs` | `SlideIndicator`, `morph_rect` | 1d |
//! | `canvas.rs` | `Burst`, `DrawPath`, `Confetti` | 1e |
//!
//! Replace the `pending` placeholder of a primitive with its live example (use [`State::play`] in
//! the handlers that start an animation so the frame counter measures it). Do not use an API that
//! is not in `main` yet.

mod basics;
mod canvas;
mod curves;
mod elements;
mod frames;
mod indicator;
mod springs;
mod text;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, FontWeight, IntoElement, Window, div,
    prelude::*, px,
};

use super::P;
use crate::app::Gallery;

/// Snippet keys of this page (declared in `snippets/motion.rs`).
pub const SNIPPETS: &[&str] = &["motion", "motion-web-curves", "motion-springs"];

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
    web_runs: [usize; 29],
    spring_runs: [usize; 9],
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
            web_runs: [0; 29],
            spring_runs: [0; 9],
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

/// Placeholder of a primitive that has not landed yet: the card keeps its place on the page and
/// the agent that implements it replaces this call with the live example.
fn pending(
    p: &P,
    name: &'static str,
    lote: &'static str,
    es: &'static str,
    en: &'static str,
) -> AnyElement {
    let c = p.t.colors;
    let stage = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(12.0))
        .child(
            div()
                .h(px(24.0))
                .px(px(10.0))
                .flex()
                .items_center()
                .rounded(px(8.0))
                .bg(c.surface_2)
                .font_family(p.t.typography.mono_family)
                .text_size(px(12.0))
                .text_color(c.muted)
                .child(
                    p.tr("Disponible en el lote ", "Available in batch ")
                        .to_owned()
                        + lote,
                ),
        );
    p.example(name, Some(p.tr(es, en)), stage, None)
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
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    // The render itself is the frame being counted.
    g.state::<State>().frames += 1;

    let mut blocks = vec![frames::block(g, p)];
    blocks.push(heading(
        p,
        "Curvas y resortes",
        "Curves and springs",
        "mk_theme",
    ));
    blocks.extend(curves::blocks(g, p));
    blocks.extend(springs::blocks(g, p));
    blocks.push(heading(p, "Núcleo", "Core", "mk_ui::motion · 1a"));
    blocks.extend(basics::blocks(g, p));
    blocks.push(heading(p, "Elementos", "Elements", "mk_ui::motion · 1b"));
    blocks.extend(elements::blocks(g, p));
    blocks.push(heading(
        p,
        "Cifras y texto",
        "Numbers and text",
        "mk_ui::motion · 1c",
    ));
    blocks.extend(text::blocks(g, p));
    blocks.push(heading(
        p,
        "Indicador y morph",
        "Indicator and morph",
        "mk_ui::motion · 1d",
    ));
    blocks.extend(indicator::blocks(g, p));
    blocks.push(heading(p, "Canvas", "Canvas", "mk_ui::motion · 1e"));
    blocks.extend(canvas::blocks(g, p));

    p.section_page(
        p.tr(
            "Movimiento solo como respuesta (hover, pulsación, apertura), nunca en reposo. Cada demo es una animación de una sola vez: al terminar no queda ningún frame programado.",
            "Motion only as a response (hover, press, opening), never at rest. Each demo is a one-shot animation: once it ends no frame stays scheduled.",
        ),
        blocks,
    )
}
