//! Snippets of the `motion` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, px, prelude::*};
use mk_theme::{motion};

fn motion_demo() -> impl IntoElement {
    // [motion]
    use gpui::{Animation, AnimationExt as _};

    div().size(px(12.0)).with_animation(
        "dot",
        Animation::new(motion::duration::BASE).with_easing(motion::SHEET.easing()),
        |dot, t| dot.ml(px(240.0 * t)),
    )
    // [/]
}

fn motion_web_curves() -> impl IntoElement {
    // [motion-web-curves]
    use gpui::{Animation, AnimationExt as _};
    use mk_theme::motion::{duration::web, ease};

    div().size(px(12.0)).with_animation(
        "dot",
        Animation::new(web::BASE).with_easing(|t| ease::ELASTIC.solve(t)),
        |dot, t| dot.ml(px(240.0 * t)), // t pasa de 1.0: el rebote
    )
    // [/]
}

fn motion_springs() -> impl IntoElement {
    // [motion-springs]
    use gpui::{Animation, AnimationExt as _};
    use mk_theme::motion::spring;

    let press = spring::PRESS;
    div().size(px(12.0)).with_animation(
        "dot",
        Animation::new(press.duration()).with_easing(move |t| press.solve(t)),
        |dot, t| dot.ml(px(240.0 * t)),
    )
    // [/]
}
