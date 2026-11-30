//! Núcleo: `Tween`, `SpringValue`, `Stagger`, the state layer, `DISABLED_OPACITY` and elevation.

use std::time::Instant;

use gpui::{AnyElement, Window, div, prelude::*, px};
use mk_theme::motion::spring;
use mk_ui::SegmentedControl;
use mk_ui::motion::{
    DISABLED_OPACITY, Interaction, SpringValue, Stagger, Tween, duration, ease, elevation, now,
    request_frame, state_layer,
};

use super::{State, controls, on_change, play, well};
use crate::app::Gallery;
use crate::pages::P;

/// Width of the tracks of the `Tween` and `SpringValue` demos and the travel of their balls.
const TRACK: f32 = 360.0;
const BALL: f32 = 24.0;
const TRAVEL: f32 = TRACK - BALL - 8.0;

/// The presets of the stagger demo.
const PRESETS: [(&str, Stagger); 4] = [
    ("MENU", Stagger::MENU),
    ("FORM", Stagger::FORM),
    ("FLOW", Stagger::FLOW),
    ("WORD", Stagger::WORD),
];
const BARS: usize = 10;

pub struct Demo {
    tween: Tween<f32>,
    spring: SpringValue,
    preset: usize,
    stagger_at: Option<Instant>,
}

impl Default for Demo {
    fn default() -> Self {
        Self {
            tween: Tween::new(0.0),
            spring: SpringValue::new(0.0, spring::PRESS),
            preset: 0,
            stagger_at: None,
        }
    }
}

/// A track with a ball at `x` px.
fn track(p: &P, x: f32) -> gpui::Div {
    let c = p.t.colors;
    div()
        .relative()
        .w(px(TRACK))
        .h(px(36.0))
        .flex_none()
        .rounded(px(10.0))
        .bg(c.surface_2)
        .child(
            div()
                .absolute()
                .left(px(12.0))
                .top(px(17.0))
                .w(px(TRACK - 24.0))
                .h(px(2.0))
                .bg(c.surface_3),
        )
        .child(
            div()
                .absolute()
                .top(px(6.0))
                .left(px(4.0 + x))
                .size(px(BALL))
                .rounded(px(8.0))
                .bg(c.accent),
        )
}

fn tween_block(g: &mut Gallery, p: &P, window: &Window) -> AnyElement {
    let x = g.state::<State>().basics.tween.tick(window);
    let stage = well(p)
        .child(track(p, x))
        .child(
            controls(8.0)
                .child(play(p, "tween-right", p.tr("A la derecha", "To the right"), |s| {
                    s.basics.tween.to(TRAVEL, duration::SLOW, ease::SWATCH);
                }))
                .child(play(p, "tween-left", p.tr("A la izquierda", "To the left"), |s| {
                    s.basics.tween.to(0.0, duration::SLOW, ease::SWATCH);
                })),
        )
        .child(p.caption(p.tr(
            "Pulsa un botón y, sin esperar, el otro: el valor cambia de rumbo desde donde está pintado, sin saltos. SWATCH sobrepasa el destino.",
            "Press one button and, without waiting, the other: the value turns around from where it is painted, with no jump. SWATCH overshoots the target.",
        )));
    p.example(
        "Tween<T>",
        Some(p.tr(
            "Interpolación con curva y duración, interrumpible (retarget). Pide frames solo mientras corre; con movimiento reducido salta al destino.",
            "Interpolation with a curve and a duration, interruptible (retarget). It asks for frames only while it runs; under reduced motion it jumps to the target.",
        )),
        stage,
        Some("motion-tween"),
    )
}

fn spring_block(g: &mut Gallery, p: &P, window: &Window) -> AnyElement {
    let (x, v) = {
        let sp = &mut g.state::<State>().basics.spring;
        let x = sp.tick(window);
        (x, sp.velocity())
    };
    let stage = well(p)
        .child(track(p, x))
        .child(
            controls(8.0)
                .child(play(p, "spring-right", p.tr("A la derecha", "To the right"), |s| {
                    s.basics.spring.set_target(TRAVEL);
                }))
                .child(play(p, "spring-left", p.tr("A la izquierda", "To the left"), |s| {
                    s.basics.spring.set_target(0.0);
                }))
                .child(
                    p.caption(format!("{} {:.1} px/s", p.tr("velocidad", "velocity"), v))
                        .whitespace_nowrap(),
                ),
        )
        .child(p.caption(p.tr(
            "Interrúmpelo en pleno vuelo: conserva la inercia (no hay quiebro). Converge, se detiene y deja de pedir frames: la velocidad se queda en 0.",
            "Interrupt it mid-flight: it keeps its inertia (no kink). It converges, stops and quits asking for frames: the velocity settles at 0.",
        )));
    p.example(
        "SpringValue",
        Some(p.tr(
            "Valor con resorte físico (spring::PRESS) y velocidad. A diferencia de Tween, un cambio de destino a medias conserva el impulso.",
            "A value driven by a physical spring (spring::PRESS) with velocity. Unlike Tween, retargeting mid-flight keeps the momentum.",
        )),
        stage,
        Some("motion-spring-value"),
    )
}

fn stagger_block(g: &mut Gallery, p: &P) -> AnyElement {
    let c = p.t.colors;
    let (preset, at) = {
        let st = g.state::<State>();
        (st.basics.preset, st.basics.stagger_at)
    };
    let timing = PRESETS[preset].1;
    let elapsed = at.map(|s| now().saturating_duration_since(s));
    let running = elapsed.is_some_and(|e| !timing.is_done(e, BARS));
    let bars = (0..BARS).map(|i| {
        // One animation (one start instant), every bar derives its own progress.
        let e = elapsed.map_or(1.0, |e| ease::SIGNATURE.solve(timing.progress(e, i)));
        div()
            .w(px(22.0))
            .h(px(8.0 + 56.0 * e))
            .rounded(px(6.0))
            .bg(c.accent)
            .opacity(0.25 + 0.75 * e.clamp(0.0, 1.0))
    });
    let preset_row = SegmentedControl::new("stagger-preset", &p.t, PRESETS.map(|(name, _)| name))
        .compact(true)
        .track(c.surface_2)
        .selected(preset)
        .on_change(on_change(&p.this, |s, ix| {
            s.basics.preset = ix;
            s.play();
            s.basics.stagger_at = Some(now());
        }));
    let stage = well(p)
        .child(
            div()
                .h(px(72.0))
                .flex()
                .flex_row()
                .items_end()
                .gap(px(8.0))
                .children(bars),
        )
        .child(
            controls(12.0)
                .child(play(p, "stagger-play", p.tr("Reproducir", "Play"), |s| {
                    s.basics.stagger_at = Some(now());
                }))
                .child(preset_row),
        )
        .child(p.caption(format!(
            "{} ms · {} {} ms · {} {} ms · {} {} ms",
            timing.total(BARS).as_millis(),
            p.tr("barra", "item"),
            timing.item.as_millis(),
            p.tr("separación", "gap"),
            timing.gap.as_millis(),
            p.tr("retardo", "delay"),
            timing.delay.as_millis(),
        )));
    p.example(
        "Stagger",
        Some(p.tr(
            "Entradas escalonadas dentro de UNA animación: un solo instante de inicio y un solo pedido de frames; cada elemento deduce su progreso con Stagger::progress.",
            "Staggered entrances inside ONE animation: one start instant and one frame request; every item derives its progress with Stagger::progress.",
        )),
        if running { stage_running(stage) } else { stage },
        Some("motion-stagger"),
    )
}

/// Marks the frame as needing another one (the stagger is driven from `render`, not by a child).
fn stage_running(stage: gpui::Div) -> gpui::Div {
    stage.child(
        gpui::canvas(|_, _, _| (), |_, (), window, _| request_frame(window))
            .absolute()
            .w(px(0.0))
            .h(px(0.0)),
    )
}

fn layer_block(p: &P) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    let tile = |label: &'static str, bg: gpui::Rgba| {
        div()
            .w(px(104.0))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .h(px(44.0))
                    .rounded(px(10.0))
                    .bg(bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.0))
                    .child(label),
            )
            .child(
                div()
                    .whitespace_nowrap()
                    .font_family(t.typography.mono_family)
                    .text_size(px(10.5))
                    .text_color(c.muted)
                    .child(crate::app::hex_of(bg)),
            )
    };
    let states = [
        ("Rest · 0 %", Interaction::Rest),
        ("Hover · 8 %", Interaction::Hover),
        ("Focus · 10 %", Interaction::Focus),
        ("Press · 10 %", Interaction::Press),
    ];
    let live_bg = c.surface_2;
    let live = div()
        .id("motion-state-live")
        .w(px(160.0))
        .h(px(44.0))
        .rounded(px(10.0))
        .bg(live_bg)
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.0))
        .cursor_pointer()
        .hover(move |s| s.bg(state_layer(c.text, live_bg, Interaction::Hover)))
        .active(move |s| s.bg(state_layer(c.text, live_bg, Interaction::Press)))
        .child(p.tr("Pasa el ratón y pulsa", "Hover and press"));
    let disabled = div()
        .w(px(160.0))
        .h(px(44.0))
        .rounded(px(10.0))
        .bg(c.surface_2)
        .opacity(DISABLED_OPACITY)
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.0))
        .child(format!("DISABLED_OPACITY {DISABLED_OPACITY}"));
    let raised = div()
        .w(px(160.0))
        .h(px(44.0))
        .rounded(px(10.0))
        .bg(c.surface_2)
        .shadow(elevation::shadow(&t))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.0))
        .child("elevation::shadow");
    let stage =
        well(p)
            .child(controls(12.0).children(
                states.map(|(label, st)| tile(label, state_layer(c.text, c.surface_2, st))),
            ))
            .child(controls(12.0).child(live).child(disabled).child(raised));
    p.example(
        "state_layer · DISABLED_OPACITY · elevation",
        Some(p.tr(
            "Capa de estado de Material (hover 8 %, foco y pulsación 10 %), instantánea y sin animación, como en la web. Deshabilitado a 0,38 y las sombras --mk-shadow.",
            "The Material state layer (hover 8 %, focus and press 10 %), instant and not animated, as on the web. Disabled at 0.38 and the --mk-shadow layers.",
        )),
        stage,
        Some("motion-state-layer"),
    )
}

pub fn blocks(g: &mut Gallery, p: &P, window: &mut Window) -> Vec<AnyElement> {
    vec![
        tween_block(g, p, window),
        spring_block(g, p, window),
        stagger_block(g, p),
        layer_block(p),
    ]
}
