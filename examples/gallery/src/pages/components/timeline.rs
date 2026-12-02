//! timeline page.

use std::time::Instant;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_icons::Icon;
use mk_ui::timeline::{Timeline, TimelineItem, TimelineTone};
use mk_ui::{Button, motion};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
pub struct TimelinePageState {
    entered_at: Option<Instant>,
}

fn demo_items() -> Vec<TimelineItem> {
    vec![
        TimelineItem::new("Planificación de lote")
            .icon(Icon::Sparkle)
            .tone(TimelineTone::Accent)
            .badge("Fase 0")
            .timestamp("09:15")
            .description("Tokens y API de datos alineados con el kit web."),
        TimelineItem::new("Compilación y tests")
            .icon(Icon::Check)
            .tone(TimelineTone::Success)
            .badge("543 ok")
            .timestamp("09:42")
            .description("Clippy sin avisos y auditoría de layout limpia."),
        TimelineItem::new("Aviso de caché")
            .icon(Icon::Alert)
            .tone(TimelineTone::Warning)
            .timestamp("09:48")
            .description("Regenerada la caché de fuentes tras cambiar tokens."),
        TimelineItem::new("Publicación pendiente")
            .tone(TimelineTone::Default)
            .timestamp("10:00"),
    ]
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let entered_at = g.state::<TimelinePageState>().entered_at;

    let main = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div().flex().flex_row().child(
                Button::tonal(
                    "tl-replay",
                    t,
                    p.tr("Reproducir entrada", "Replay entrance"),
                )
                .on_click({
                    let this = p.this.clone();
                    move |_, _, cx| {
                        this.update(cx, |g, cx| {
                            g.state::<TimelinePageState>().entered_at = Some(motion::now());
                            cx.notify();
                        });
                    }
                }),
            ),
        )
        .child(Timeline::new("tl-main", t, demo_items()).entered_at(entered_at));

    let compact = Timeline::new(
        "tl-compact",
        t,
        vec![
            TimelineItem::new("Inicio")
                .tone(TimelineTone::Accent)
                .timestamp("10:00"),
            TimelineItem::new("Verificado")
                .tone(TimelineTone::Success)
                .timestamp("10:04"),
            TimelineItem::new("Error de red")
                .tone(TimelineTone::Error)
                .timestamp("10:06"),
        ],
    )
    .compact(true);

    p.section_page(
        p.tr(
            "Cronología vertical con conector trazado por DrawPath en 500 ms (SIGNATURE) y entradas escalonadas Enter::Rise.",
            "Vertical timeline with a DrawPath-traced connector over 500 ms (SIGNATURE) and staggered Enter::Rise entries.",
        ),
        vec![
            p.example(
                p.tr("Normal y animada", "Default and animated"),
                None,
                main,
                Some("timeline"),
            ),
            p.example(p.tr("Compacto", "Compact"), None, compact, None),
        ],
    )
}
