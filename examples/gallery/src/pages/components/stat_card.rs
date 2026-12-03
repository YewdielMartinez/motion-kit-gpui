//! stat_card page.

use std::time::Instant;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use mk_icons::Icon;
use mk_ui::stat_card::{StatCard, TrendDirection};
use mk_ui::{Button, NumberFormat, motion};

use crate::app::Gallery;
use crate::pages::P;

#[derive(Default)]
pub struct StatCardPageState {
    step: usize,
    changed_at: Option<Instant>,
}

pub fn render(
    g: &mut Gallery,
    p: &P,
    _window: &mut Window,
    _cx: &mut Context<Gallery>,
) -> AnyElement {
    let t = &p.t;
    let st = g.state::<StatCardPageState>();
    let step = st.step;
    let changed_at = st.changed_at;

    let (rev, prev_rev, rev_trend, spark_rev) = if step.is_multiple_of(2) {
        (
            14280.0,
            Some(9840.0),
            "+45.1 %",
            vec![18.0, 21.0, 20.0, 27.0, 34.0],
        )
    } else {
        (
            18940.0,
            Some(14280.0),
            "+32.6 %",
            vec![20.0, 27.0, 31.0, 29.0, 42.0],
        )
    };
    let (lat, prev_lat, lat_trend, spark_lat) = if step.is_multiple_of(2) {
        (
            42.0,
            Some(58.0),
            "-27.6 %",
            vec![60.0, 54.0, 51.0, 46.0, 42.0],
        )
    } else {
        (
            36.0,
            Some(42.0),
            "-14.3 %",
            vec![51.0, 46.0, 42.0, 39.0, 36.0],
        )
    };

    let grid = div()
        .w_full()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap(px(12.0))
        .child(
            div().w(px(260.0)).child(
                StatCard::new(
                    "sc-rev",
                    t,
                    p.tr("Ingresos mensuales", "Monthly revenue"),
                    rev,
                )
                .previous_value(prev_rev)
                .changed_at(changed_at)
                .format(NumberFormat::ES.prefix("$"))
                .icon(Icon::Bolt)
                .trend(TrendDirection::Up, rev_trend)
                .spark(spark_rev)
                .target(22000.0)
                .caption(p.tr("Respecto al mes anterior", "Compared to last month")),
            ),
        )
        .child(
            div().w(px(260.0)).child(
                StatCard::new("sc-lat", t, p.tr("Latencia p95", "p95 latency"), lat)
                    .previous_value(prev_lat)
                    .changed_at(changed_at)
                    .format(NumberFormat::ES.suffix(" ms"))
                    .icon(Icon::Waveform)
                    .trend(TrendDirection::Down, lat_trend)
                    .spark(spark_lat)
                    .caption(p.tr("Últimas 24 horas", "Last 24 hours")),
            ),
        )
        .child(
            div().w(px(260.0)).child(
                StatCard::new(
                    "sc-users",
                    t,
                    p.tr("Sesiones activas", "Active sessions"),
                    312.0,
                )
                .icon(Icon::Users)
                .trend(TrendDirection::Neutral, "0.0 %")
                .spark(vec![310.0, 314.0, 311.0, 312.0, 312.0])
                .target(400.0)
                .target_label(p.tr("Meta: 400 sesiones", "Goal: 400 sessions"))
                .caption(p.tr("Estable", "Steady")),
            ),
        );

    let demo = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div().flex().flex_row().child(
                Button::tonal(
                    "sc-update",
                    t,
                    p.tr("Actualizar métricas", "Update metrics"),
                )
                .on_click({
                    let this = p.this.clone();
                    move |_, _, cx| {
                        this.update(cx, |g, cx| {
                            let st = g.state::<StatCardPageState>();
                            st.step += 1;
                            st.changed_at = Some(motion::now());
                            cx.notify();
                        });
                    }
                }),
            ),
        )
        .child(grid);

    p.section_page(
        p.tr(
            "Tarjeta KPI con conteo animado (TweenNumber), insignia de tendencia semántica y Sparkline integrada.",
            "KPI card with animated TweenNumber counting, semantic trend badge, and integrated Sparkline.",
        ),
        vec![p.example(
            p.tr("Tarjetas KPI interactivas", "Interactive KPI cards"),
            None,
            demo,
            Some("stat-card"),
        )],
    )
}
