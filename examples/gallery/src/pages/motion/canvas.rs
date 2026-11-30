//! Canvas: `Burst`, `DrawPath` and `Confetti`.

use std::time::Instant;

use gpui::{AnyElement, MouseButton, div, prelude::*, px};
use mk_ui::motion::{Burst, Confetti, DrawMode, DrawPath, duration, ease, now};
use mk_ui::{Icon, SegmentedControl, icon};

use super::{State, controls, on_change, play, well};
use crate::app::Gallery;
use crate::pages::P;

/// A trunk with two branches in a 24 x 24 view box (a timeline line and its branches).
const BRANCHES: &str = "M6 3 V21 M6 9 H20 M6 16 H17";

pub struct Demo {
    burst_at: Option<Instant>,
    liked: bool,
    check_at: Option<Instant>,
    checked: bool,
    branches_at: Option<Instant>,
    parallel: bool,
    confetti_at: Option<Instant>,
    confetti_seed: u64,
}

impl Default for Demo {
    fn default() -> Self {
        Self {
            burst_at: None,
            liked: false,
            check_at: None,
            checked: true,
            branches_at: None,
            parallel: false,
            confetti_at: None,
            confetti_seed: 1,
        }
    }
}

fn burst_block(g: &mut Gallery, p: &P) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    let (burst_at, liked) = {
        let d = &g.state::<State>().canvas;
        (d.burst_at, d.liked)
    };
    let this = p.this.clone();
    let star = div()
        .relative()
        .flex_none()
        .size(px(56.0))
        .child(
            div()
                .id("motion-like")
                .size_full()
                .rounded(px(14.0))
                .bg(c.surface_2)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(c.surface_3))
                .child(icon(
                    if liked { Icon::StarFilled } else { Icon::Star },
                    24.0,
                    if liked { c.warning } else { c.muted },
                ))
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    this.update(cx, |g, cx| {
                        let s = g.state::<State>();
                        s.play();
                        s.canvas.liked = !s.canvas.liked;
                        // Only liking bursts (the web `burst()` on the active state).
                        s.canvas.burst_at = s.canvas.liked.then(now);
                        cx.notify();
                    });
                }),
        )
        // The canvas fills the parent and bursts from its centre.
        .child(Burst::themed(&t).started(burst_at));
    let stage = well(p).child(controls(24.0).child(star).child(play(
        p,
        "burst-play",
        p.tr("Disparar", "Fire"),
        |s| s.canvas.burst_at = Some(now()),
    )));
    p.example(
        "Burst",
        Some(p.tr(
            "Un anillo y siete pares de partículas radiales, de una sola vez (680 ms). Sin aleatoriedad: el mismo instante da la misma imagen. Con movimiento reducido no dibuja nada.",
            "A ring and seven pairs of radial particles, one-shot (680 ms). No randomness: the same instant gives the same picture. Under reduced motion it paints nothing.",
        )),
        stage,
        Some("motion-burst"),
    )
}

fn draw_block(g: &mut Gallery, p: &P) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    let (check_at, checked, branches_at, parallel) = {
        let d = &g.state::<State>().canvas;
        (d.check_at, d.checked, d.branches_at, d.parallel)
    };
    let this = p.this.clone();
    let check_box = div()
        .id("motion-check")
        .relative()
        .flex_none()
        .size(px(44.0))
        .rounded(px(12.0))
        .cursor_pointer()
        .bg(if checked {
            c.accent_strong
        } else {
            c.surface_2
        })
        .when(checked, |d| {
            d.child(DrawPath::check(c.on_accent_strong).width(px(2.5)).animate(
                check_at,
                duration::BASE,
                ease::SIGNATURE,
            ))
        })
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            this.update(cx, |g, cx| {
                let s = g.state::<State>();
                s.play();
                s.canvas.checked = !s.canvas.checked;
                s.canvas.check_at = s.canvas.checked.then(now);
                cx.notify();
            });
        });
    let mode = if parallel {
        DrawMode::Parallel
    } else {
        DrawMode::Sequential
    };
    let branches = div().relative().flex_none().size(px(72.0)).child(
        DrawPath::svg(24.0, 24.0, BRANCHES, c.accent)
            .width(px(2.0))
            .mode(mode)
            .animate(branches_at, duration::SLOW, ease::SIGNATURE),
    );
    let mode_ctl = SegmentedControl::new(
        "draw-mode",
        &t,
        [
            p.tr("Secuencial", "Sequential"),
            p.tr("En paralelo", "Parallel"),
        ],
    )
    .compact(true)
    .track(c.surface_2)
    .selected(usize::from(parallel))
    .on_change(on_change(&p.this, |s, ix| {
        s.play();
        s.canvas.parallel = ix == 1;
        s.canvas.branches_at = Some(now());
    }));
    let stage = well(p)
        .child(
            controls(32.0)
                .child(
                    controls(16.0).child(check_box).child(play(
                        p,
                        "check-play",
                        p.tr("Dibujar el check", "Draw the check"),
                        |s| {
                            s.canvas.checked = true;
                            s.canvas.check_at = Some(now());
                        },
                    )),
                )
                .child(
                    controls(16.0)
                        .child(branches)
                        .child(play(
                            p,
                            "branches-play",
                            p.tr("Dibujar ramas", "Draw branches"),
                            |s| s.canvas.branches_at = Some(now()),
                        ))
                        .child(mode_ctl),
                ),
        )
        .child(p.caption(p.tr(
            "Pulsa el cuadro para marcarlo y desmarcarlo: el check se dibuja de principio a fin. Sin estado (None) el trazo está completo y no pide frames. Los extremos redondos son puntos en los extremos, no un LineCap real.",
            "Press the box to check and uncheck it: the tick draws from start to end. With no state (None) the stroke is complete and asks for no frames. The round ends are dots on the ends, not a real LineCap.",
        )));
    p.example(
        "DrawPath",
        Some(p.tr(
            "Un trazo que se dibuja por progreso (stroke-dashoffset de la web): el check, una línea de cronología con sus ramas, o cualquier path SVG con M, L, H, V, C, Q y Z.",
            "A stroke drawn by progress (the web stroke-dashoffset): the check, a timeline line with its branches, or any SVG path with M, L, H, V, C, Q and Z.",
        )),
        stage,
        Some("motion-draw-path"),
    )
}

fn confetti_block(g: &mut Gallery, p: &P) -> AnyElement {
    let t = p.t;
    let (at, seed) = {
        let d = &g.state::<State>().canvas;
        (d.confetti_at, d.confetti_seed)
    };
    let field = div()
        .relative()
        .w_full()
        .h(px(200.0))
        .overflow_hidden()
        .rounded(px(12.0))
        .bg(t.colors.surface_2)
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.0))
        .text_color(t.colors.muted)
        .child(p.tr("Se lanza desde el centro", "Thrown from the centre"))
        .child(Confetti::themed(&t).seed(seed).started(at));
    let stage = well(p).child(field).child(
        controls(12.0)
            .child(play(
                p,
                "confetti-play",
                p.tr("Celebrar", "Celebrate"),
                |s| {
                    s.canvas.confetti_seed = s.canvas.confetti_seed.wrapping_add(1);
                    s.canvas.confetti_at = Some(now());
                },
            ))
            .child(
                p.caption(format!("seed {seed} · 45 · 1,1 s"))
                    .whitespace_nowrap(),
            ),
    );
    p.example(
        "Confetti",
        Some(p.tr(
            "45 piezas con gravedad, rozamiento y giro, resueltas en forma cerrada: la posición es función del tiempo y de la semilla, sin estado ni buffers. Cada pulsación usa otra semilla.",
            "45 pieces with gravity, drag and spin, solved in closed form: the position is a function of time and seed, with no state or buffers. Each press uses another seed.",
        )),
        stage,
        Some("motion-confetti"),
    )
}

pub fn blocks(g: &mut Gallery, p: &P) -> Vec<AnyElement> {
    vec![burst_block(g, p), draw_block(g, p), confetti_block(g, p)]
}
