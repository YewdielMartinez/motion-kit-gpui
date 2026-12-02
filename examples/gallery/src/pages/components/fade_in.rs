//! fade_in page.

use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, FontWeight, Window, div, prelude::*, px};
use mk_ui::fade_in::FadeIn;
use mk_ui::motion::{self, Enter, Stagger};
use mk_ui::{Button, ButtonSize, Card, CardTone, SegmentedControl};

use crate::app::Gallery;
use crate::pages::P;

pub struct FadeInPageState {
    kind: Enter,
    started_at: Option<Instant>,
}

impl Default for FadeInPageState {
    fn default() -> Self {
        Self {
            kind: Enter::Rise,
            started_at: None,
        }
    }
}

const KINDS: [Enter; 3] = [Enter::Rise, Enter::Pop, Enter::Soft];

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let c = t.colors;
    let (kind, started_at) = {
        let st = g.state::<FadeInPageState>();
        (st.kind, st.started_at)
    };
    let kind_ix = KINDS.iter().position(|&k| k == kind).unwrap_or(0);

    let this_kind = p.this.clone();
    let kind_selector = SegmentedControl::new("fade-in-kind", t, ["Rise", "Pop", "Soft"])
        .selected(kind_ix)
        .on_change(move |ix, _, cx| {
            this_kind.update(cx, |g, cx| {
                let st = g.state::<FadeInPageState>();
                st.kind = KINDS.get(ix).copied().unwrap_or(Enter::Rise);
                st.started_at = Some(motion::now());
                cx.notify();
            });
        });

    let this_replay = p.this.clone();
    let replay_btn = Button::tonal(
        "fade-in-replay",
        t,
        p.tr("Reproducir entrada", "Replay entrance"),
    )
    .size(ButtonSize::Sm)
    .on_click(move |_, _, cx| {
        this_replay.update(cx, |g, cx| {
            g.state::<FadeInPageState>().started_at = Some(motion::now());
            cx.notify();
        });
    });

    let items = [
        (
            p.tr("Sincronización de índice", "Index synchronization"),
            p.tr(
                "Cada elemento deriva su progreso desde un único instante.",
                "Each item derives its progress from a single start instant.",
            ),
        ),
        (
            p.tr("Opacidad cuadrática", "Quadratic opacity"),
            p.tr(
                "Compensa la ausencia de desenfoque gaussiano en GPUI.",
                "Compensates for the lack of Gaussian blur in GPUI.",
            ),
        ),
        (
            p.tr("Cero frames en reposo", "Zero frames at rest"),
            p.tr(
                "Se detiene por completo al terminar el último hijo.",
                "Stops requesting frames once the last child lands.",
            ),
        ),
    ];

    let cards = FadeIn::new("fade-in-cards")
        .kind(kind)
        .stagger(Stagger::FLOW)
        .gap(px(10.0))
        .started_at(started_at)
        .children(items.into_iter().enumerate().map(|(ix, (title, desc))| {
            Card::new(t)
                .tone(CardTone::High, t)
                .w_full()
                .max_w(px(520.0))
                .p(px(14.0))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(13.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(c.text)
                                .child(title),
                        )
                        .child(div().text_size(px(12.0)).text_color(c.muted).child(desc)),
                )
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(999.0))
                        .bg(c.surface_1)
                        .text_size(px(11.0))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(format!("#{}", ix + 1)),
                )
        }));

    let interactive = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            p.row(12.0)
                .items_center()
                .child(kind_selector)
                .child(replay_btn),
        )
        .child(
            div()
                .w_full()
                .rounded(px(14.0))
                .bg(c.bg)
                .p(px(16.0))
                .child(cards),
        );

    let horizontal = div().w_full().rounded(px(14.0)).bg(c.bg).p(px(16.0)).child(
        FadeIn::new("fade-in-horizontal")
            .kind(kind)
            .stagger(Stagger::FORM)
            .delay(Duration::from_millis(80))
            .horizontal(true)
            .gap(px(10.0))
            .started_at(started_at)
            .children(
                [
                    p.tr("Paso 1 · Preparar", "Step 1 · Prepare"),
                    p.tr("Paso 2 · Compilar", "Step 2 · Compile"),
                    p.tr("Paso 3 · Verificar", "Step 3 · Verify"),
                ]
                .into_iter()
                .map(|label| {
                    Card::new(t)
                        .tone(CardTone::High, t)
                        .px(px(14.0))
                        .py(px(10.0))
                        .text_size(px(12.5))
                        .text_color(c.text)
                        .whitespace_nowrap()
                        .child(label)
                }),
            ),
    );

    let parity = p.caption(p.tr(
        "Paridad web (fade-content / blurIn): en web aplica blur(12 px) → 0, opacidad 0 → 1 y elevación escalonada. GPUI no soporta blur sobre elementos, por lo que FadeIn compensa con opacidad cuadrática (e²) junto al desplazamiento de Enter::Rise (−20 → 0 px, power2.out) o las curvas de Enter::Pop y Enter::Soft. En modo auto-mount registra motion::now() una vez en use_keyed_state, solicita 0 frames al asentarse y completa al instante bajo movimiento reducido.",
        "Web parity (fade-content / blurIn): web animates blur(12 px) → 0, opacity 0 → 1, and staggered rise. GPUI cannot blur elements, so FadeIn compensates with quadratic opacity (e²) alongside Enter::Rise (−20 → 0 px, power2.out) or the Enter::Pop / Enter::Soft curves. Auto-mount records motion::now() once in use_keyed_state, requests 0 frames after settling, and completes immediately under reduced motion.",
    ));

    p.section_page(
        p.tr(
            "Contenedor de entrada escalonada para listas y grupos de tarjetas. Se anima automáticamente al montarse o bajo demanda con started_at.",
            "Staggered entrance container for lists and card groups. Animates automatically on mount or on demand via started_at.",
        ),
        vec![
            p.example(
                p.tr("Demo interactiva", "Interactive demo"),
                Some(p.tr(
                    "Elige la variante de Enter y pulsa Reproducir entrada para reiniciar el escalonado.",
                    "Pick an Enter variant and press Replay entrance to restart the stagger.",
                )),
                interactive,
                Some("fade-in"),
            ),
            p.example(
                p.tr("Horizontal con Stagger::FORM y retardo", "Horizontal with Stagger::FORM and delay"),
                Some(p.tr(
                    "Los mismos hijos en fila (.horizontal(true)) con retardo inicial de 80 ms y paso de 40 ms.",
                    "The same children in a row (.horizontal(true)) with an 80 ms initial delay and 40 ms gap.",
                )),
                horizontal,
                None,
            ),
            p.example(
                p.tr("Nota de paridad", "Parity note"),
                None,
                parity,
                None,
            ),
        ],
    )
}
