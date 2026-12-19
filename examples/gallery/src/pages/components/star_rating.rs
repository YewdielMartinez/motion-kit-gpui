//! star-rating page: the web `star-rating` demo (interactive, aspects average, readonly, disabled).

use gpui::{AnyElement, Context, FontWeight, Window, div, prelude::*, px};
use mk_ui::StarRating;

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
struct StarRatingPageState {
    session: f32,
    punctuality: f32,
    treatment: f32,
    clarity: f32,
}

fn average(values: [f32; 3]) -> (f32, usize) {
    let rated: Vec<f32> = values.into_iter().filter(|v| *v > 0.0).collect();
    let count = rated.len();
    let sum: f32 = rated.iter().sum();
    (if count > 0 { sum / count as f32 } else { 0.0 }, count)
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = p.t;
    let (session, punctuality, treatment, clarity) = {
        let st = g.state::<StarRatingPageState>();
        (st.session, st.punctuality, st.treatment, st.clarity)
    };

    let session_card = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .w(px(520.0))
        .max_w_full()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(p.tr("¿Qué tal tu sesión?", "How was your session?")),
                )
                .child(p.caption(p.tr(
                    "Elige con el puntero o con las flechas. Pulsa otra vez la elegida para quitarla.",
                    "Pick with the pointer or the arrows. Click the chosen one again to clear it.",
                ))),
        )
        .child({
            let this = p.this.clone();
            StarRating::new("stars-session", &t, session)
                .allow_clear(true)
                .empty_label(p.tr("Sin valorar", "Not rated"))
                .on_change(move |value, _, cx| {
                    this.update(cx, |g, cx| {
                        g.state::<StarRatingPageState>().session = value;
                        cx.notify();
                    });
                })
        });

    let aspect = |label: &'static str, id: &'static str, value: f32| {
        let this = p.this.clone();
        let field = id;
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .child(div().text_size(px(14.0)).child(label))
            .child(
                StarRating::new(id, &t, value)
                    .star_size(24.0)
                    .allow_clear(true)
                    .on_change(move |next, _, cx| {
                        this.update(cx, |g, cx| {
                            let st = g.state::<StarRatingPageState>();
                            match field {
                                "stars-punctuality" => st.punctuality = next,
                                "stars-treatment" => st.treatment = next,
                                _ => st.clarity = next,
                            }
                            cx.notify();
                        });
                    }),
            )
    };

    let aspects = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .w(px(520.0))
        .max_w_full()
        .child(aspect(
            p.tr("Puntualidad", "Punctuality"),
            "stars-punctuality",
            punctuality,
        ))
        .child(aspect(p.tr("Trato", "Care"), "stars-treatment", treatment))
        .child(aspect(
            p.tr("Claridad", "Clarity"),
            "stars-clarity",
            clarity,
        ));

    let (avg, rated) = average([punctuality, treatment, clarity]);
    let avg_text = if rated > 0 {
        format!("{avg:.1}").replace('.', ",")
    } else {
        "—".to_string()
    };
    let average_card = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(18.0))
        .child(
            div()
                .text_size(px(40.0))
                .font_weight(FontWeight::MEDIUM)
                .child(avg_text),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    StarRating::new("stars-average", &t, avg)
                        .readonly(true)
                        .star_size(20.0),
                )
                .child(p.caption(format!(
                    "{}: {rated} {}",
                    p.tr("Media", "Average"),
                    p.tr("aspectos", "aspects")
                ))),
        );

    let readonly = StarRating::new("stars-readonly", &t, 4.6)
        .readonly(true)
        .star_size(32.0);
    let readonly_card = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(18.0))
        .child(
            div()
                .text_size(px(40.0))
                .font_weight(FontWeight::MEDIUM)
                .child("4,6"),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(readonly)
                .child(p.caption(p.tr("128 reseñas", "128 reviews"))),
        );

    let disabled = StarRating::new("stars-disabled", &t, 3.0)
        .disabled(true)
        .star_size(28.0);

    let lead = p.tr(
        "Estrellas dibujadas con el path exacto del web. Al señalar, las estrellas se previsualizan en cascada de 20 ms; al elegir, la estrella rebota desde 1,45 y −12° en 0,8 s con elastic.out(1,.45), salta un destello de 6 partículas y las anteriores entran con back.out(3) cada 30 ms. La etiqueta cambia con un fundido.",
        "Stars drawn with the web's exact path. Pointing previews them in a 20 ms cascade; choosing springs the star from 1.45 and −12° over 0.8 s with elastic.out(1,.45), throws a 6-particle burst and lets the previous ones enter with back.out(3) every 30 ms. The label swaps with a fade.",
    );

    p.section_page(
        lead,
        vec![
            p.example(
                p.tr("Sesión", "Session"),
                Some(p.tr(
                    "Pulsa otra vez la estrella elegida para quitarla (allowClear). El teclado usa ←/→, Home y End sobre el grupo.",
                    "Click the chosen star again to clear it (allowClear). The keyboard uses ←/→, Home and End on the group.",
                )),
                session_card,
                Some("star-rating"),
            ),
            p.example(
                p.tr("Aspectos y media", "Aspects and average"),
                Some(p.tr(
                    "Tres valoraciones de 24 px y una media de solo lectura con fracciones (la última estrella se rellena por la mitad).",
                    "Three 24 px ratings and a readonly average with fractions (the last star fills halfway).",
                )),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
                    .child(aspects)
                    .child(average_card),
                None,
            ),
            p.example(
                p.tr("Solo lectura", "Read-only"),
                Some(p.tr(
                    "4,6 dibujado como imagen, la última estrella a la mitad y el número como etiqueta.",
                    "4.6 drawn as an image, the last star half full and the number as the caption.",
                )),
                readonly_card,
                None,
            ),
            p.example(
                p.tr("Deshabilitado", "Disabled"),
                Some(p.tr(
                    "Estrellas a 0,5 de opacidad, sin foco, hover ni clic.",
                    "Stars at 0.5 opacity with no focus, hover or click.",
                )),
                div().py(px(6.0)).child(disabled),
                None,
            ),
        ],
    )
}
