//! rating-scale page: the web `rating-scale` demo (NPS numbers + sentiment faces + save).

use gpui::{AnyElement, Context, FontWeight, Window, div, prelude::*, px};
use mk_ui::{RatingScale, RatingScaleVariant};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
struct RatingScalePageState {
    recommend: Option<i32>,
    feeling: Option<i32>,
    mood: Option<i32>,
    saved: bool,
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = p.t;
    let c = t.colors;
    let (recommend, feeling, mood, saved) = {
        let st = g.state::<RatingScalePageState>();
        (st.recommend, st.feeling, st.mood, st.saved)
    };

    let header = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.muted)
                .child(p.tr("TE ESCUCHAMOS", "WE ARE LISTENING")),
        )
        .child(
            div()
                .text_size(px(24.0))
                .font_weight(FontWeight::MEDIUM)
                .child(p.tr("¿Lo recomendarías?", "Would you recommend it?")),
        );

    let recommend_scale = {
        let this = p.this.clone();
        RatingScale::new("rating-recommend", &t, recommend)
            .label(p.tr(
                "Probabilidad de recomendar, de 0 a 10",
                "Likelihood to recommend, 0 to 10",
            ))
            .on_change(move |value, _, cx| {
                this.update(cx, |g, cx| {
                    let st = g.state::<RatingScalePageState>();
                    st.recommend = value;
                    st.saved = false;
                    cx.notify();
                });
            })
    };

    let ends = div()
        .flex()
        .justify_between()
        .mt(px(6.0))
        .text_size(px(11.0))
        .text_color(c.muted)
        .child(p.tr("Nada probable", "Not likely"))
        .child(p.tr("Muy probable", "Very likely"));

    let feeling_scale = {
        let this = p.this.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child(p.tr("¿Y cómo te sentiste hoy?", "And how did you feel today?")),
            )
            .child(
                RatingScale::new("rating-feeling", &t, feeling)
                    .variant(RatingScaleVariant::Sentiment)
                    .label(p.tr("Tu experiencia de hoy", "Your experience today"))
                    .on_change(move |value, _, cx| {
                        this.update(cx, |g, cx| {
                            let st = g.state::<RatingScalePageState>();
                            st.feeling = value;
                            st.saved = false;
                            cx.notify();
                        });
                    }),
            )
    };

    let complete = recommend.is_some() && feeling.is_some();
    let status = if saved {
        match recommend {
            Some(v) => format!(
                "{} {v}/10.",
                p.tr("Gracias. Opinión guardada:", "Thanks. Opinion saved:")
            ),
            None => p
                .tr("Gracias. Opinión guardada.", "Thanks. Opinion saved.")
                .to_string(),
        }
    } else if complete {
        p.tr(
            "Tu opinión queda guardada solo en esta demo.",
            "Your opinion is kept only in this demo.",
        )
        .to_string()
    } else {
        p.tr(
            "Dos respuestas. Una mejor experiencia.",
            "Two answers. A better experience.",
        )
        .to_string()
    };

    let save = {
        let this = p.this.clone();
        let label = if saved {
            p.tr("Guardado ✓", "Saved ✓")
        } else {
            p.tr("Guardar opinión ↗", "Save opinion ↗")
        };
        div()
            .id("rating-save")
            .flex_none()
            .min_h(px(44.0))
            .px(px(20.0))
            .rounded_full()
            .bg(c.text)
            .text_color(c.bg)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(13.0))
            .flex()
            .items_center()
            .justify_center()
            .when(!complete || saved, |d| d.opacity(0.35))
            .when(complete && !saved, |d| {
                let this = this.clone();
                d.cursor_pointer().on_click(move |_, _, cx| {
                    this.update(cx, |g, cx| {
                        g.state::<RatingScalePageState>().saved = true;
                        cx.notify();
                    });
                })
            })
            .child(label)
    };

    let footer = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .child(
            div()
                .min_w_0()
                .flex_1()
                .text_size(px(12.0))
                .text_color(c.muted)
                .child(status),
        )
        .child(save);

    let card = div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .w(px(520.0))
        .max_w_full()
        .p(px(24.0))
        .rounded(px(20.0))
        .bg(c.surface_1)
        .child(header)
        .child(div().flex().flex_col().child(recommend_scale).child(ends))
        .child(feeling_scale)
        .child(footer);

    // The other presets, live.
    let zeros = {
        let this = p.this.clone();
        RatingScale::new("rating-zeros", &t, None)
            .max(3)
            .on_change(move |_value, _, cx| {
                this.update(cx, |_, cx| cx.notify());
            })
    };
    let missing = RatingScale::new("rating-missing", &t, None).disabled(true);
    let error = RatingScale::new("rating-error", &t, None).error(p.tr(
        "Elige una respuesta para continuar",
        "Pick an answer to continue",
    ));

    let lead = p.tr(
        "Escala de feedback distinta de las estrellas: once números 0–10 para NPS o cinco caras con etiquetas. Una cápsula oscura marca la respuesta; el radio viaja a 64 px en 0,4 s con SWATCH, la opción se eleva 3 px al pasar y la cifra de debajo rueda con rollDigits (0,28 s).",
        "A feedback scale different from stars: eleven 0–10 numbers for NPS or five labelled faces. A dark capsule marks the answer; the radius travels to 64 px over 0.4 s with SWATCH, the option lifts 3 px on hover and the caption rolls with rollDigits (0.28 s).",
    );

    p.section_page(
        lead,
        vec![
            p.example(
                p.tr("Encuesta", "Survey"),
                Some(p.tr(
                    "La demo web: NPS de 0 a 10 y caras de sentimiento. El botón se activa cuando hay dos respuestas.",
                    "The web demo: a 0–10 NPS and sentiment faces. The button enables once both are answered.",
                )),
                card,
                Some("rating-scale"),
            ),
            p.example(
                p.tr("Números 0–3", "Numbers 0–3"),
                Some(p.tr(
                    "Rango corto; el 0 es una respuesta válida y null el estado vacío.",
                    "A short range; 0 is a valid answer and null the empty state.",
                )),
                div().w(px(420.0)).max_w_full().child(zeros),
                None,
            ),
            p.example(
                p.tr("Sentimiento", "Sentiment"),
                Some(p.tr(
                    "Cinco caras con etiqueta; la elegida reacciona a su ánimo (salta, se queda o asiente) y la cápsula se redondea a 32 px.",
                    "Five labelled faces; the chosen one reacts to its mood (jumps, stays or nods) and the capsule rounds to 32 px.",
                )),
                div().w(px(520.0)).max_w_full().child({
                    let this = p.this.clone();
                    RatingScale::new("rating-mood", &t, mood)
                        .variant(RatingScaleVariant::Sentiment)
                        .label(p.tr("Tu ánimo", "Your mood"))
                        .on_change(move |value, _, cx| {
                            this.update(cx, |g, cx| {
                                g.state::<RatingScalePageState>().mood = value;
                                cx.notify();
                            });
                        })
                }),
                Some("rating-scale-sentiment"),
            ),
            p.example(
                p.tr("Error y deshabilitado", "Error and disabled"),
                Some(p.tr(
                    "El error sustituye la etiqueta en rojo; deshabilitado baja a 0,4 y no responde.",
                    "The error replaces the caption in red; disabled drops to 0.4 and does not respond.",
                )),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
                    .w(px(520.0))
                    .max_w_full()
                    .child(error)
                    .child(missing),
                None,
            ),
        ],
    )
}
