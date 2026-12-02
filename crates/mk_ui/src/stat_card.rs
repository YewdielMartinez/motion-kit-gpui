//! `StatCard`: KPI summary card with animated numeric count-up via [`TweenNumber`], trend badge,
//! optional [`Sparkline`], and caption.
//!
//! ```ignore
//! StatCard::new("revenue", &theme, "Ingresos", 14280.0)
//!     .format(NumberFormat::ES.prefix("$"))
//!     .trend(TrendDirection::Up, "+12.4 %")
//!     .spark(vec![10.0, 12.0, 11.5, 14.0, 18.2])
//! ```

use std::time::{Duration, Instant};

use gpui::{
    App, Div, ElementId, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString,
    StyleRefinement, Styled, Window, div, prelude::*, px,
};
use mk_icons::{Icon, icon};
use mk_theme::{Rgba, Theme};

use crate::layout_probe::{self, BoxKind};
use crate::motion::{NumberFormat, TweenNumber, ease};
use crate::sparkline::Sparkline;
use crate::surface::{Card, CardTone};

/// Trend direction displayed on a [`StatCard`] badge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrendDirection {
    #[default]
    Neutral,
    Up,
    Down,
}

/// KPI metric card with optional animated [`TweenNumber`], trend indicator, and [`Sparkline`].
#[derive(IntoElement)]
pub struct StatCard {
    base: Div,
    id: ElementId,
    theme: Theme,
    label: SharedString,
    value: f64,
    previous_value: Option<f64>,
    changed_at: Option<Instant>,
    duration: Duration,
    format: NumberFormat,
    trend: Option<(TrendDirection, SharedString)>,
    spark: Option<Vec<f32>>,
    spark_color: Option<Rgba>,
    caption: Option<SharedString>,
    icon: Option<Icon>,
    tone: CardTone,
}

impl StatCard {
    pub fn new(
        id: impl Into<ElementId>,
        theme: &Theme,
        label: impl Into<SharedString>,
        value: f64,
    ) -> Self {
        Self {
            base: div().flex().flex_col().min_w_0(),
            id: id.into(),
            theme: *theme,
            label: label.into(),
            value,
            previous_value: None,
            changed_at: None,
            duration: Duration::from_millis(450),
            format: NumberFormat::ES,
            trend: None,
            spark: None,
            spark_color: None,
            caption: None,
            icon: None,
            tone: CardTone::High,
        }
    }

    pub fn format(mut self, format: NumberFormat) -> Self {
        self.format = format;
        self
    }

    pub fn previous_value(mut self, prev: Option<f64>) -> Self {
        self.previous_value = prev;
        self
    }

    pub fn changed_at(mut self, at: Option<Instant>) -> Self {
        self.changed_at = at;
        self
    }

    pub fn duration(mut self, dur: Duration) -> Self {
        self.duration = dur.max(Duration::from_millis(1));
        self
    }

    pub fn trend(mut self, dir: TrendDirection, label: impl Into<SharedString>) -> Self {
        self.trend = Some((dir, label.into()));
        self
    }

    pub fn spark(mut self, values: Vec<f32>) -> Self {
        self.spark = Some(values);
        self
    }

    pub fn spark_color(mut self, color: Rgba) -> Self {
        self.spark_color = Some(color);
        self
    }

    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = Some(caption.into());
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn tone(mut self, tone: CardTone) -> Self {
        self.tone = tone;
        self
    }
}

impl Styled for StatCard {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for StatCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = self.theme;
        let c = t.colors;
        let ty = t.typography;

        let initial_val = self.previous_value.unwrap_or(self.value);
        let fmt = self.format;
        let dur = self.duration;
        let counter = window.use_keyed_state(
            ElementId::NamedChild(Box::new(self.id.clone()), SharedString::new_static("count")),
            cx,
            |_, _| {
                TweenNumber::new(initial_val)
                    .number_format(fmt)
                    .duration(dur)
                    .ease(ease::SIGNATURE)
            },
        );
        counter.update(cx, |tn, _| {
            if (tn.target() - self.value).abs() > 1e-6 {
                tn.to(self.value);
            }
        });
        let value_text = counter.read(cx).text(window);

        let trend_badge = self.trend.as_ref().map(|(dir, txt)| {
            let (fg, arrow) = match dir {
                TrendDirection::Up => (c.success, "↑ "),
                TrendDirection::Down => (c.error, "↓ "),
                TrendDirection::Neutral => (c.muted, "→ "),
            };
            div()
                .px(px(7.0))
                .py(px(2.0))
                .rounded_full()
                .bg(gpui::Rgba {
                    a: fg.a * 0.14,
                    ..fg
                })
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg)
                .whitespace_nowrap()
                .child(format!("{arrow}{txt}"))
        });

        let spark_el = self.spark.map(|vals| {
            let color = self
                .spark_color
                .unwrap_or(match self.trend.as_ref().map(|x| x.0) {
                    Some(TrendDirection::Down) => c.error,
                    Some(TrendDirection::Up) => c.success,
                    _ => c.accent,
                });
            Sparkline::new(&t, vals)
                .width(px(88.0))
                .height(px(32.0))
                .color(color)
                .animate_from(self.changed_at)
        });

        let header = div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .min_w_0()
                    .when_some(self.icon, |d, ic| {
                        d.child(div().flex_none().child(icon(ic, 14.0, c.muted)))
                    })
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c.muted)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(self.label),
                    ),
            )
            .children(trend_badge);

        let body = div()
            .w_full()
            .flex()
            .flex_row()
            .items_end()
            .justify_between()
            .gap(px(10.0))
            .child(
                div()
                    .text_size(px(24.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(c.text)
                    .whitespace_nowrap()
                    .child(value_text),
            )
            .children(spark_el);

        let card = Card::new(&t)
            .tone(self.tone, &t)
            .radius(14.0)
            .p(px(16.0))
            .gap(px(10.0))
            .font_family(ty.ui_family)
            .child(header)
            .child(body)
            .when_some(self.caption, |d, cap| {
                d.child(div().text_size(px(11.5)).text_color(c.muted).child(cap))
            });

        layout_probe::mark(
            self.base.id(self.id).child(card),
            BoxKind::Region,
            "stat_card",
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, TestAppContext};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{advance, assert_idle, freeze_clock, reduced_motion_override};
    use crate::testing::open_window;

    struct StatHarness {
        value: f64,
        prev: Option<f64>,
        changed_at: Option<Instant>,
    }

    impl gpui::Render for StatHarness {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            layout_probe::mark(
                div().size_full().p(px(12.0)).child(
                    StatCard::new("sc-test", &theme, "Usuarios activos", self.value)
                        .previous_value(self.prev)
                        .changed_at(self.changed_at)
                        .icon(Icon::Users)
                        .trend(TrendDirection::Up, "+14.2 %")
                        .spark(vec![18.0, 22.0, 20.0, 27.0, 34.0])
                        .caption("Últimos 7 días"),
                ),
                BoxKind::Region,
                "root",
                false,
            )
        }
    }

    #[gpui::test]
    fn stat_card_counts_up_and_settles_idle_and_passes_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let t0 = crate::motion::now();
        let (_, vcx) = open_window(cx, move |_, _| StatHarness {
            value: 1420.0,
            prev: Some(980.0),
            changed_at: Some(t0),
        });

        advance(Duration::from_millis(700));
        assert_idle(vcx);

        let frame = measure(vcx, 560.0, 260.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "layout issues: {bad:?}");
    }

    #[gpui::test]
    fn stat_card_reduced_motion_is_immediately_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let t0 = crate::motion::now();
        let (_, vcx) = open_window(cx, move |_, _| StatHarness {
            value: 840.0,
            prev: Some(400.0),
            changed_at: Some(t0),
        });
        assert_idle(vcx);
    }
}
