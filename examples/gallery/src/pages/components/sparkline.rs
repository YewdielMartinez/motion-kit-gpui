//! sparkline page.

use std::time::Instant;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::sparkline::Sparkline;
use mk_ui::{Button, motion};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
pub struct SparklinePageState {
    animate_from: Option<Instant>,
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let started = g.state::<SparklinePageState>().animate_from;
    let series_up = vec![12.0, 16.0, 15.0, 22.0, 20.0, 28.0, 34.0, 41.0];
    let series_down = vec![38.0, 35.0, 39.0, 29.0, 25.0, 26.0, 18.0, 14.0];

    let row = p
        .row(24.0)
        .child(
            p.cell(
                p.tr("Área + punto final", "Area + end dot"),
                Sparkline::new(t, series_up.clone())
                    .width(px(140.0))
                    .height(px(44.0))
                    .animate_from(started),
            ),
        )
        .child(
            p.cell(
                p.tr("Solo línea", "Line only"),
                Sparkline::new(t, series_up)
                    .width(px(140.0))
                    .height(px(44.0))
                    .color(c.success)
                    .fill_area(false)
                    .show_last_dot(false)
                    .animate_from(started),
            ),
        )
        .child(
            p.cell(
                p.tr("Descendente", "Downward"),
                Sparkline::new(t, series_down)
                    .width(px(140.0))
                    .height(px(44.0))
                    .color(c.error)
                    .animate_from(started),
            ),
        );

    let demo = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(div().flex().flex_row().child(
            Button::tonal("sp-replay", t, p.tr("Animar trazo", "Animate stroke")).on_click({
                let this = p.this.clone();
                move |_, _, cx| {
                    this.update(cx, |g, cx| {
                        g.state::<SparklinePageState>().animate_from = Some(motion::now());
                        cx.notify();
                    });
                }
            }),
        ))
        .child(row);

    p.section_page(
        p.tr(
            "Minigráfica vectorial en canvas con relleno opcional bajo la curva y trazado progresivo (450 ms SIGNATURE).",
            "Compact canvas sparkline with optional area fill and 450 ms SIGNATURE draw-in.",
        ),
        vec![p.example(
            p.tr("Variantes y animación", "Variants and animation"),
            None,
            demo,
            Some("sparkline"),
        )],
    )
}
