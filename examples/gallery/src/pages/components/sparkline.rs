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
    series_step: usize,
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let st = g.state::<SparklinePageState>();
    let started = st.animate_from;
    let alt = !st.series_step.is_multiple_of(2);
    let series_up = if alt {
        vec![15.0, 19.0, 24.0, 21.0, 31.0, 29.0, 38.0, 46.0]
    } else {
        vec![12.0, 16.0, 15.0, 22.0, 20.0, 28.0, 34.0, 41.0]
    };
    let series_down = if alt {
        vec![42.0, 34.0, 36.0, 24.0, 22.0, 19.0, 15.0, 11.0]
    } else {
        vec![38.0, 35.0, 39.0, 29.0, 25.0, 26.0, 18.0, 14.0]
    };

    let row = p
        .row(24.0)
        .child(
            p.cell(
                p.tr("Área + punto con rebote", "Area + bouncing end dot"),
                Sparkline::new(t, series_up.clone())
                    .id("sp-area")
                    .width(px(140.0))
                    .height(px(44.0))
                    .show_end_dot(true)
                    .animate_from(started),
            ),
        )
        .child(
            p.cell(
                p.tr("Solo línea", "Line only"),
                Sparkline::new(t, series_up)
                    .id("sp-line")
                    .width(px(140.0))
                    .height(px(44.0))
                    .color(c.success)
                    .fill_area(false)
                    .show_end_dot(false)
                    .animate_from(started),
            ),
        )
        .child(
            p.cell(
                p.tr("Descendente", "Downward"),
                Sparkline::new(t, series_down)
                    .id("sp-down")
                    .width(px(140.0))
                    .height(px(44.0))
                    .color(c.error)
                    .show_end_dot(true)
                    .animate_from(started),
            ),
        );

    let demo = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .child(
                    Button::tonal("sp-replay", t, p.tr("Animar trazo", "Animate stroke")).on_click(
                        {
                            let this = p.this.clone();
                            move |_, _, cx| {
                                this.update(cx, |g, cx| {
                                    g.state::<SparklinePageState>().animate_from =
                                        Some(motion::now());
                                    cx.notify();
                                });
                            }
                        },
                    ),
                )
                .child(
                    Button::tonal("sp-swap", t, p.tr("Cambiar datos", "Swap data")).on_click({
                        let this = p.this.clone();
                        move |_, _, cx| {
                            this.update(cx, |g, cx| {
                                g.state::<SparklinePageState>().series_step += 1;
                                cx.notify();
                            });
                        }
                    }),
                ),
        )
        .child(row);

    p.section_page(
        p.tr(
            "Minigráfica vectorial en canvas con relleno opcional bajo la curva, trazado progresivo (900 ms WIPE), área que aparece (500 ms) y punto final que salta (300 ms POP); los datos nuevos se transforman en 600 ms SWATCH.",
            "Compact canvas sparkline with optional area fill, 900 ms WIPE draw-in, a 500 ms area fade and a 300 ms POP end dot; new data morphs in 600 ms SWATCH.",
        ),
        vec![p.example(
            p.tr("Variantes y animación", "Variants and animation"),
            None,
            demo,
            Some("sparkline"),
        )],
    )
}
