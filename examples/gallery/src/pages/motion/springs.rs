//! The springs of `mk_theme::motion::spring::ALL`: a physical response played over its own settle
//! time, so it ignores the speed selector.

use gpui::{AnyElement, FontWeight, div, prelude::*, px};
use mk_theme::motion::spring;
use mk_ui::{Button, Icon};

use super::curves::{plot, range_of, track};
use super::{State, card, on_click};
use crate::app::Gallery;
use crate::pages::P;

pub fn blocks(g: &mut Gallery, p: &P) -> Vec<AnyElement> {
    let t = p.t;
    let c = t.colors;
    let runs = g.state::<State>().spring_runs;
    let (_, w) = Gallery::grid(p.width - 48.0, 210.0, 12.0);
    let play_all = Button::tonal(
        "motion-spring-all",
        &t,
        p.tr("Reproducir todos", "Play all"),
    )
    .icon(Icon::Send)
    .on_click(on_click(&p.this, |s| {
        s.play();
        for r in &mut s.spring_runs {
            *r += 1;
        }
    }));
    let cards = spring::ALL.iter().enumerate().map(|(i, (name, sp))| {
        let sp = *sp;
        let range = range_of(|x| sp.solve(x));
        let inner = w - 24.0;
        let travel = ((inner - 14.0) / 1.45).floor();
        let settle = sp.settle_secs();
        let play = Button::ghost(format!("spring-play-{i}"), &t, p.tr("Reproducir", "Play"))
            .icon(Icon::Send)
            .on_click(on_click(&p.this, move |s| {
                s.play();
                s.spring_runs[i] += 1;
            }));
        card(p, w)
            .child(plot(p, inner, 72.0, range, |x| sp.solve(x)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .whitespace_nowrap()
                            .font_family(t.typography.mono_family)
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!("spring::{}", name.to_uppercase())),
                    )
                    .child(
                        div()
                            .whitespace_nowrap()
                            .font_family(t.typography.mono_family)
                            .text_size(px(10.5))
                            .text_color(c.muted)
                            .child(format!(
                                "k {} · c {} · {} ms",
                                sp.stiffness,
                                sp.damping,
                                (settle * 1000.0).round()
                            )),
                    ),
            )
            .child(track(
                p,
                format!("spring-{i}"),
                inner,
                travel,
                runs[i],
                sp.duration(),
                move |x| sp.solve(x),
            ))
            .child(div().flex().child(play))
    });
    let stage = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(div().pb(px(8.0)).flex().child(play_all))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(12.0))
                .children(cards),
        );
    vec![p.example(
        p.tr("Resortes (9)", "Springs (9)"),
        Some(p.tr(
            "mk_theme::motion::spring::ALL: resortes de rigidez y amortiguación (masa 1). La gráfica es el desplazamiento sobre el tiempo hasta que se asienta (0,1 %); el último valor de cada tarjeta es ese tiempo.",
            "mk_theme::motion::spring::ALL: stiffness and damping springs (mass 1). The plot is the displacement over the time it takes to settle (0.1 %); the last value on each card is that time.",
        )),
        stage,
        Some("motion-springs"),
    )]
}
