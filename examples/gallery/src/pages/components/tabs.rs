//! tabs page.

use gpui::{AnyElement, App, Context, Entity, Window, div, prelude::*, px};
use mk_ui::{Icon, IndicatorMotion, TabItem, Tabs, TabsVariant};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Clone, Copy, Default)]
struct TabsPageState {
    pill: usize,
    underline: usize,
    badges: usize,
    spring: usize,
}

fn set_tab(
    this: &Entity<Gallery>,
    f: impl Fn(&mut TabsPageState, usize) + 'static,
) -> impl Fn(usize, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |ix, _, cx| {
        this.update(cx, |g, cx| {
            f(g.state::<TabsPageState>(), ix);
            cx.notify();
        });
    }
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let st = *g.state::<TabsPageState>();

    let pill = Tabs::new(
        "tabs-pill",
        t,
        [
            p.tr("Resumen", "Overview"),
            p.tr("Actividad", "Activity"),
            p.tr("Ajustes", "Settings"),
        ],
    )
    .selected(st.pill)
    .on_change(set_tab(&p.this, |s, ix| s.pill = ix));

    let underline = Tabs::new(
        "tabs-underline",
        t,
        [
            TabItem::new(p.tr("Archivos", "Files")).icon(Icon::Files),
            TabItem::new(p.tr("Historial", "History")).icon(Icon::History),
            TabItem::new(p.tr("Cambios", "Changes")).badge("12"),
        ],
    )
    .variant(TabsVariant::Underline)
    .selected(st.underline)
    .on_change(set_tab(&p.this, |s, ix| s.underline = ix));

    let compact_badges = div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(14.0))
        .child(
            Tabs::new(
                "tabs-badges",
                t,
                [
                    TabItem::new(p.tr("Activas", "Active"))
                        .icon(Icon::Agents)
                        .badge("3"),
                    TabItem::new(p.tr("Cola", "Queue")).badge("9"),
                    TabItem::new(p.tr("Archivadas", "Archived")).disabled(true),
                ],
            )
            .compact(true)
            .selected(st.badges)
            .on_change(set_tab(&p.this, |s, ix| s.badges = ix)),
        )
        .child(
            Tabs::new(
                "tabs-spring",
                t,
                [
                    p.tr("Resorte A", "Spring A"),
                    p.tr("Resorte B", "Spring B"),
                    p.tr("Resorte C", "Spring C"),
                ],
            )
            .motion(IndicatorMotion::DOCK_PILL)
            .selected(st.spring)
            .on_change(set_tab(&p.this, |s, ix| s.spring = ix)),
        );

    let states = p
        .row(24.0)
        .child(
            p.cell(
                p.tr("Reposo", "Rest"),
                Tabs::new("tabs-rest", t, ["A", "B", "C"])
                    .selected(0)
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Foco de teclado (pestaña 2)", "Keyboard focus (tab 2)"),
                Tabs::new("tabs-focus", t, ["A", "B", "C"])
                    .selected(1)
                    .on_change(|_, _, _| {}),
            ),
        )
        .child(
            p.cell(
                p.tr("Ítem deshabilitado", "Disabled item"),
                Tabs::new(
                    "tabs-disabled",
                    t,
                    [
                        TabItem::new("A"),
                        TabItem::new("B").disabled(true),
                        TabItem::new("C"),
                    ],
                )
                .selected(0)
                .on_change(|_, _, _| {}),
            ),
        );

    p.section_page(
        p.tr(
            "Barra de pestañas con indicador deslizante (SlideIndicator con SIGNATURE en 450 ms, como el web, o DOCK_PILL). Tab entra en la pestaña activa; Left/Right/Home/End saltan los ítems deshabilitados.",
            "Tab bar with a sliding indicator (SlideIndicator with SIGNATURE in 450 ms, like the web, or DOCK_PILL). Tab lands on the active tab; Left/Right/Home/End skip disabled items.",
        ),
        vec![
            p.example(
                p.tr("Variante Pill", "Pill variant"),
                None,
                div().flex().child(pill),
                None,
            ),
            p.example(
                p.tr("Variante Underline", "Underline variant"),
                Some(p.tr(
                    "Barra inferior de 2 px en focus_ring() que viaja entre pestañas.",
                    "2 px bottom bar in focus_ring() sliding between tabs.",
                )),
                div().flex().child(underline),
                Some("tabs"),
            ),
            p.example(
                p.tr("Compacto, insignias y resorte", "Compact, badges & spring"),
                None,
                compact_badges,
                None,
            ),
            p.example(p.tr("Estados", "States"), None, states, None),
        ],
    )
}
