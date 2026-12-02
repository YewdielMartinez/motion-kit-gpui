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
    next_id: usize,
}

impl Default for ActivityFeedPageState {
    fn default() -> Self {
        Self {
            items: vec![
                ActivityItem::new("af-1", "Sara", "publicó")
                    .target("motion-kit-gpui v0.4.0")
                    .detail("Incluye TreeView, CodeBlock, Heatmap y StatCard.")
                    .timestamp("hace 12m")
                    .day_group("Hoy")
                    .icon(Icon::Check)
                    .tone(TimelineTone::Success),
                ActivityItem::new("af-2", "Mateo", "comentó en")
                    .target("PR #48 · Diseño")
                    .timestamp("11:20")
                    .day_group("Hoy")
                    .icon(Icon::Chat)
                    .tone(TimelineTone::Accent),
                ActivityItem::new("af-3", "Lucía", "fusionó")
                    .target("feat/lote-6")
                    .timestamp("19:05")
                    .day_group("Ayer")
                    .icon(Icon::GitBranch)
                    .tone(TimelineTone::Default),
            ],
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
    let items = g.state::<ActivityFeedPageState>().items.clone();

    let feed = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(div().flex().flex_row().gap(px(8.0)).child(
            Button::tonal("af-add", t, p.tr("Añadir evento en vivo", "Add live event")).on_click({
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
                                "Sistema",
                                "completó verificación",
                            )
                            .target(format!("Lote #{n}"))
                            .timestamp("ahora")
                            .day_group("Hoy")
                            .icon(Icon::Bolt)
                            .tone(TimelineTone::Accent)
                            .entered_at(Some(motion::now())),
                        );
                        cx.notify();
                    });
                }
            }),
        ))
        .child(ActivityFeed::new("af-demo", t, items));

    p.section_page(
        p.tr(
            "Flujo cronológico de actividad agrupado por día, con entrada Enter::Rise únicamente en las novedades recién añadidas.",
            "Day-grouped chronological activity stream with Enter::Rise entrance applied only to newly added events.",
        ),
        vec![p.example(
            p.tr("Actividad por días", "Activity by day"),
            None,
            feed,
            Some("activity-feed"),
        )],
    )
}
