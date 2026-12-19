//! like-button page: the web demos (`apps/playground/src/demos/like-button/React.tsx` and
//! `Vanilla.astro`).

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_ui::LikeButton;

use crate::app::Gallery;
use crate::pages::P;

struct Post {
    author: &'static str,
    text_es: &'static str,
    text_en: &'static str,
    likes: usize,
    liked: bool,
}

pub struct LikeButtonPageState {
    posts: [Post; 3],
}

impl Default for LikeButtonPageState {
    /// The React demo starts with post 2 already liked (`React.tsx`, `{ 2: true }`).
    fn default() -> Self {
        Self {
            posts: [
                Post {
                    author: "Ana",
                    text_es: "Terminé la guía de microinteracciones: curvas, duraciones y cuándo no animar.",
                    text_en: "Finished the microinteractions guide: curves, durations and when not to animate.",
                    likes: 42,
                    liked: false,
                },
                Post {
                    author: "Luis",
                    text_es: "El modo oscuro del panel ya respeta los tonos de superficie.",
                    text_en: "The panel's dark mode respects the surface tones now.",
                    likes: 9,
                    liked: true,
                },
                Post {
                    author: "Marta",
                    text_es: "¿Alguien probó el rasca y gana en móvil? Funciona con el dedo.",
                    text_en: "Has anyone tried the scratch card on mobile? It works with a finger.",
                    likes: 1204,
                    liked: false,
                },
            ],
        }
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let posts: Vec<(usize, &'static str, &'static str, usize, bool)> = g
        .state::<LikeButtonPageState>()
        .posts
        .iter()
        .enumerate()
        .map(|(i, post)| {
            let text = p.tr(post.text_es, post.text_en);
            let count = post.likes + usize::from(post.liked);
            (i, post.author, text, count, post.liked)
        })
        .collect();

    let mut feed = div().flex().flex_col().gap(px(12.0));
    for (i, author, text, count, liked) in posts {
        let this = p.this.clone();
        let button = LikeButton::new(("like-post", i), t)
            .liked(liked)
            .count(count)
            .on_change(move |next, _count, _, cx| {
                this.update(cx, |g, cx| {
                    g.state::<LikeButtonPageState>().posts[i].liked = next;
                    cx.notify();
                });
            });
        let avatar = div()
            .size(px(36.0))
            .flex_none()
            .rounded_full()
            .bg(t.selected_fill())
            .text_color(t.on_selected())
            .flex()
            .items_center()
            .justify_center()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .child(author.chars().next().unwrap_or('?').to_string());
        feed = feed.child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .p(px(16.0))
                .rounded(px(20.0))
                .bg(c.surface_2)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap(px(12.0))
                        .child(avatar)
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(c.text)
                                        .child(author.to_string()),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .text_size(px(13.0))
                                        .text_color(c.muted)
                                        .child(text.to_string()),
                                ),
                        ),
                )
                .child(div().flex().flex_row().gap(px(8.0)).child(button)),
        );
    }

    let states = p
        .row(24.0)
        .items_center()
        .child(p.cell(
            p.tr("Reposo", "Rest"),
            LikeButton::new("like-rest", t).count(128),
        ))
        .child(p.cell(
            p.tr("Con «me gusta»", "Liked"),
            LikeButton::new("like-on", t).liked(true).count(129),
        ))
        .child(
            p.cell(
                p.tr("Sin contador", "Hide count"),
                LikeButton::new("like-no-count", t)
                    .liked(true)
                    .hide_count(true),
            ),
        )
        .child(p.cell(
            p.tr("Cifra compacta", "Compact number"),
            LikeButton::new("like-compact", t).count(12_800),
        ))
        .child(p.cell(
            p.tr("Deshabilitado", "Disabled"),
            LikeButton::new("like-off", t).count(3).disabled(true),
        ));

    let parity = p.caption(p.tr(
        "Paridad web: píldora de 44 px (radio 64), padding 12,8 / 16 px que se abre a 15,2 / 18,4 en 400 ms cubic-bezier(.38,.49,0,2) y fondo surface_3 → surface_4 en 200 ms; con «me gusta» el fondo es color-mix(#f43f5e 14 %, surface_3). Al darle: el corazón se encoge a 0,7 en 0,12 s, el relleno crece desde (12, 14.1) en 0,3 s pop, el icono rebota con elastic.out(1,.45) de 0,9 s, salen 7 pares de partículas a 30 px (#f43f5e / #fb923c) y el contador rueda 0,4 s. Al quitarlo el relleno se vacía en 0,25 s y el contador rueda hacia abajo; movimiento reducido salta al estado final sin partículas.",
        "Web parity: 44 px pill (radius 64), padding 12.8 / 16 px opening to 15.2 / 18.4 in 400 ms cubic-bezier(.38,.49,0,2) and surface_3 → surface_4 in 200 ms; liked, the fill is color-mix(#f43f5e 14 %, surface_3). Liking squeezes the heart to 0.7 in 0.12 s, grows the fill from (12, 14.1) in 0.3 s pop, springs the icon with elastic.out(1,.45) for 0.9 s, flies 7 particle pairs 30 px (#f43f5e / #fb923c) and rolls the count for 0.4 s. Unliking empties the fill in 0.25 s and rolls the count down; reduced motion jumps to the final state without particles.",
    ));

    p.section_page(
        p.tr(
            "Botón de «me gusta» con corazón vectorial, relleno elástico, partículas y contador que rueda.",
            "Like button with a vector heart, an elastic fill, particles and a rolling count.",
        ),
        vec![
            p.example(
                p.tr("Demo", "Demo"),
                Some(p.tr(
                    "Pulsa un corazón (ratón, Enter o Espacio); el contador y el estado viven en la página.",
                    "Press a heart (pointer, Enter or Space); the count and the state live in the page.",
                )),
                feed,
                Some("like-button"),
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
            p.example(p.tr("Nota de paridad", "Parity note"), None, parity, None),
        ],
    )
}
