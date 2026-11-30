//! The frame counter: proves that the page asks for no frames at rest.
//!
//! gpui repaints a view when something marks it dirty, and an animation does that once per frame
//! through `request_animation_frame`. So the number of times the page is rendered is the number of
//! frames it needed: it must climb while an animation plays and stay still afterwards.

use gpui::{AnyElement, IntoElement, div, prelude::*, px};
use mk_ui::{Button, Icon};

use super::{State, on_click};
use crate::app::Gallery;
use crate::pages::P;

fn stat(p: &P, label: &'static str, value: u64) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    div()
        .min_w(px(180.0))
        .p(px(14.0))
        .rounded(px(12.0))
        .bg(c.surface_2)
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .font_family(t.typography.mono_family)
                .text_size(px(28.0))
                .line_height(px(32.0))
                .child(value.to_string()),
        )
        .child(div().text_size(px(12.0)).text_color(c.muted).child(label))
        .into_any_element()
}

pub fn block(g: &mut Gallery, p: &P) -> AnyElement {
    let t = p.t;
    let st = g.state::<State>();
    let (frames, since) = (st.frames, st.since_play());
    let reset = Button::ghost("motion-frames-reset", &t, p.tr("Reiniciar", "Reset"))
        .icon(Icon::History)
        .on_click(on_click(&p.this, |s| {
            s.frames = 0;
            s.play();
        }));
    let stage = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(12.0))
                .child(stat(p, p.tr("frames de la página", "page frames"), frames))
                .child(stat(
                    p,
                    p.tr("desde la última reproducción", "since the last playback"),
                    since,
                ))
                .child(reset),
        )
        .child(p.caption(p.tr(
            "Pulsa «Reproducir» en cualquier demo de abajo: el segundo número sube mientras dura la animación y se detiene en cuanto termina. Sin tocar nada, ninguno de los dos cambia (el hover de un botón también cuenta: es una respuesta).",
            "Press “Play” on any demo below: the second number climbs while the animation lasts and stops as soon as it ends. Without touching anything neither changes (hovering a button counts too: it is a response).",
        )));
    p.example(
        p.tr("Contador de frames", "Frame counter"),
        Some(p.tr(
            "Cada render de la página es un frame que se pidió. En reposo debe haber 0.",
            "Every render of the page is a frame that was requested. At rest there must be 0.",
        )),
        stage,
        None,
    )
}
