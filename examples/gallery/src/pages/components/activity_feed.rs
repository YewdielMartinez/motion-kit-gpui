//! activity_feed page.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_icons::Icon;
use mk_ui::activity_feed::{ActivityFeed, ActivityItem};
use mk_ui::timeline::TimelineTone;
use mk_ui::{Button, motion};

use crate::app::Gallery;
use crate::pages::P;

pub struct ActivityFeedPageState {
    items: Vec<ActivityItem>,
    pending_count: usize,
    has_more: bool,
    next_id: usize,
}

impl Default for ActivityFeedPageState {
    fn default() -> Self {
        Self {
            items: vec![
                ActivityItem::new("af-1", "Sara Morales", "publicó")
                    .target("motion-kit-gpui v0.4.0")
                    .detail("Incluye TreeView, CodeBlock, Heatmap y StatCard.")
                    .timestamp("hace 12m")
                    .day_group("Hoy")
                    .icon(Icon::Check)
                    .tone(TimelineTone::Success),
                ActivityItem::new("af-2", "Mateo Ruiz", "comentó en")
                    .target("PR #48 · Diseño")
                    .detail("¿Confirmamos los tonos pastel para avatares en modo OLED?")
                    .timestamp("11:20")
                    .day_group("Hoy")
                    .icon(Icon::Chat)
                    .tone(TimelineTone::Accent),
                ActivityItem::new("af-3", "Lucía Vega", "fusionó")
                    .target("feat/lote-6")
                    .timestamp("19:05")
                    .day_group("Ayer")
                    .icon(Icon::GitBranch)
                    .tone(TimelineTone::Default),
            ],
            pending_count: 2,
            has_more: true,
            next_id: 4,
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
    let st = g.state::<ActivityFeedPageState>();
    let items = st.items.clone();
    let pending_count = st.pending_count;
    let has_more = st.has_more;

    let feed = div()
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
                    Button::tonal("af-add", t, p.tr("Añadir evento en vivo", "Add live event"))
                        .on_click({
                            let this = p.this.clone();
                            move |_, _, cx| {
                                this.update(cx, |g, cx| {
                                    let st = g.state::<ActivityFeedPageState>();
                                    let n = st.next_id;
                                    st.next_id += 1;
                                    st.items.insert(
                                        0,
                                        ActivityItem::new(
                                            format!("af-live-{n}"),
                                            "Diego Castro",
                                            "completó verificación",
                                        )
                                        .target(format!("Lote #{n}"))
                                        .timestamp("ahora")
                                        .day_group("Hoy")
                                        .icon(Icon::Bolt)
                                        .tone(TimelineTone::Accent)
                                        .entered_at(Some(motion::now()))
                                        .is_live(true),
                                    );
                                    cx.notify();
                                });
                            }
                        }),
                )
                .child(
                    Button::secondary("af-queue", t, p.tr("Encolar novedad", "Queue update"))
                        .on_click({
                            let this = p.this.clone();
                            move |_, _, cx| {
                                this.update(cx, |g, cx| {
                                    g.state::<ActivityFeedPageState>().pending_count += 1;
                                    cx.notify();
                                });
                            }
                        }),
                ),
        )
        .child(
            ActivityFeed::new("af-demo", t, items)
                .pending_count(pending_count)
                .on_reveal_new({
                    let this = p.this.clone();
                    move |_, cx| {
                        this.update(cx, |g, cx| {
                            let st = g.state::<ActivityFeedPageState>();
                            let count = st.pending_count;
                            st.pending_count = 0;
                            let now_ts = motion::now();
                            for _ in 0..count {
                                let n = st.next_id;
                                st.next_id += 1;
                                st.items.insert(
                                    0,
                                    ActivityItem::new(
                                        format!("af-queued-{n}"),
                                        "Ana Gómez",
                                        "subió",
                                    )
                                    .target(format!("especificación-{n}.md"))
                                    .timestamp("ahora")
                                    .day_group("Hoy")
                                    .icon(Icon::Upload)
                                    .tone(TimelineTone::Success)
                                    .entered_at(Some(now_ts))
                                    .is_live(true),
                                );
                            }
                            cx.notify();
                        });
                    }
                })
                .has_more(has_more)
                .on_load_more({
                    let this = p.this.clone();
                    move |_, cx| {
                        this.update(cx, |g, cx| {
                            let st = g.state::<ActivityFeedPageState>();
                            st.has_more = false;
                            let now_ts = motion::now();
                            st.items.push(
                                ActivityItem::new("af-old-1", "Elena Torres", "creó")
                                    .target("Repositorio inicial")
                                    .timestamp("14:10")
                                    .day_group("Hace 2 días")
                                    .icon(Icon::Plus)
                                    .tone(TimelineTone::Default)
                                    .entered_at(Some(now_ts)),
                            );
                            cx.notify();
                        });
                    }
                }),
        );

    p.section_page(
        p.tr(
            "Flujo cronológico con avatares de color determinista e insignia, resaltado is_live de 900 ms, píldora «↑ N novedades» y botón «Cargar más».",
            "Day-grouped activity stream with deterministic color avatars and badges, 900 ms is_live highlight fade, floating new-items pill, and Load more.",
        ),
        vec![p.example(
            p.tr("Actividad en vivo", "Live activity"),
            None,
            feed,
            Some("activity-feed"),
        )],
    )
}
