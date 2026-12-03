//! timeline page.

use std::time::Instant;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_icons::Icon;
use mk_ui::timeline::{Timeline, TimelineItem, TimelineTone};
use mk_ui::{Button, motion};

use crate::app::Gallery;
use crate::pages::P;

pub struct TimelinePageState {
    items: Vec<TimelineItem>,
    entered_at: Option<Instant>,
    added_at: Option<Instant>,
    added_index: Option<usize>,
    pulse: bool,
    next_id: usize,
}

impl Default for TimelinePageState {
    fn default() -> Self {
        Self {
            items: demo_items(),
            entered_at: None,
            added_at: None,
            added_index: None,
            pulse: true,
            next_id: 1,
        }
    }
}

fn demo_items() -> Vec<TimelineItem> {
    vec![
        TimelineItem::new("Planificación de lote")
            .group("Hoy")
            .icon(Icon::Check)
            .tone(TimelineTone::Success)
            .badge("Fase 0")
            .timestamp("09:15")
            .description("Tokens y API de datos alineados con el kit web."),
        TimelineItem::new("Compilación y tests en curso")
            .group("Hoy")
            .icon(Icon::Sparkle)
            .tone(TimelineTone::Accent)
            .badge("Activo")
            .timestamp("09:42")
            .description("El tramo superior del riel avanza en acento hasta este punto."),
        TimelineItem::new("Publicación pendiente")
            .group("Hoy")
            .tone(TimelineTone::Default)
            .timestamp("10:00"),
        TimelineItem::new("Aviso de caché")
            .group("Ayer")
            .icon(Icon::Alert)
            .tone(TimelineTone::Warning)
            .timestamp("18:15")
            .description("Regenerada la caché de fuentes tras cambiar tokens."),
        TimelineItem::new("Error de sincronización")
            .group("Ayer")
            .icon(Icon::Close)
            .tone(TimelineTone::Error)
            .timestamp("17:40")
            .description("Reintento automático completado en el siguiente ciclo."),
    ]
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let st = g.state::<TimelinePageState>();
    let items = st.items.clone();
    let entered_at = st.entered_at;
    let added_at = st.added_at;
    let added_index = st.added_index;
    let pulse = st.pulse;

    let main = div()
        .w_full()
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
                    Button::tonal(
                        "tl-replay",
                        t,
                        p.tr("Reproducir entrada", "Replay entrance"),
                    )
                    .on_click({
                        let this = p.this.clone();
                        move |_, _, cx| {
                            this.update(cx, |g, cx| {
                                let st = g.state::<TimelinePageState>();
                                st.entered_at = Some(motion::now());
                                st.added_at = None;
                                st.added_index = None;
                                cx.notify();
                            });
                        }
                    }),
                )
                .child(
                    Button::secondary("tl-add", t, p.tr("Añadir evento", "Add event")).on_click({
                        let this = p.this.clone();
                        move |_, _, cx| {
                            this.update(cx, |g, cx| {
                                let st = g.state::<TimelinePageState>();
                                let n = st.next_id;
                                st.next_id += 1;
                                st.items.insert(
                                    0,
                                    TimelineItem::new(format!("Evento #{n} verificado"))
                                        .group("Hoy")
                                        .icon(Icon::Check)
                                        .tone(TimelineTone::Success)
                                        .badge("Nuevo")
                                        .timestamp("ahora")
                                        .description("Nodo insertado con pop ease::POP y destello accent_soft."),
                                );
                                st.entered_at = None;
                                st.added_at = Some(motion::now());
                                st.added_index = Some(0);
                                cx.notify();
                            });
                        }
                    }),
                )
                .child(
                    Button::outlined(
                        "tl-pulse",
                        t,
                        if pulse {
                            p.tr("Pulso: activo", "Pulse: on")
                        } else {
                            p.tr("Pulso: inactivo", "Pulse: off")
                        },
                    )
                    .on_click({
                        let this = p.this.clone();
                        move |_, _, cx| {
                            this.update(cx, |g, cx| {
                                let st = g.state::<TimelinePageState>();
                                st.pulse = !st.pulse;
                                cx.notify();
                            });
                        }
                    }),
                ),
        )
        .child(
            Timeline::new("tl-main", t, items)
                .grouped(true)
                .pulse(pulse)
                .entered_at(entered_at)
                .added_at(added_at, added_index),
        );

    let compact = Timeline::new(
        "tl-compact",
        t,
        vec![
            TimelineItem::new("Inicio")
                .tone(TimelineTone::Success)
                .timestamp("10:00"),
            TimelineItem::new("En proceso")
                .tone(TimelineTone::Accent)
                .timestamp("10:04"),
            TimelineItem::new("Pendiente")
                .tone(TimelineTone::Default)
                .timestamp("10:08"),
            TimelineItem::new("Error de red")
                .tone(TimelineTone::Error)
                .timestamp("10:10"),
        ],
    )
    .compact(true);

    p.section_page(
        p.tr(
            "Cronología vertical con tramo recorrido en acento, nodos por estado, agrupación por día, pulso opt-in y pop al añadir.",
            "Vertical timeline with accent progress rail, status-specific nodes, day grouping, opt-in active pulse, and pop-on-add.",
        ),
        vec![
            p.example(
                p.tr("Agrupada y animada", "Grouped and animated"),
                None,
                main,
                Some("timeline"),
            ),
            p.example(p.tr("Compacto", "Compact"), None, compact, None),
        ],
    )
}
