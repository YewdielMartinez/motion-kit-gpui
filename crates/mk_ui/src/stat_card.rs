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
    App, BorderStyle, Bounds, Div, ElementId, FontWeight, IntoElement, ParentElement, RenderOnce,
    SharedString, StyleRefinement, Styled, Window, canvas, div, prelude::*, px, quad, size,
    transparent_black,
};
use mk_icons::{Icon, icon};
use mk_theme::{Rgba, Theme};

use crate::layout_probe::{self, BoxKind};
use crate::motion::{self, NumberFormat, RollDirection, RollingText, Tween, TweenNumber, ease};
use crate::sparkline::Sparkline;
use crate::surface::{Card, CardTone};

const TARGET_BAR_DURATION: Duration = Duration::from_millis(600);
const TREND_NUDGE_DURATION: Duration = Duration::from_millis(300);
const TREND_NUDGE_PX: f32 = 3.0;

/// Computes the vertical nudge offset in px (`-3.0` peak for `Up`, `+3.0` peak for `Down`) over
/// normalized progress `0.0..=1.0` using `ease::POP`.
pub(crate) fn trend_arrow_nudge_y(dir: TrendDirection, t: f32) -> f32 {
    let peak = match dir {
        TrendDirection::Up => -TREND_NUDGE_PX,
        TrendDirection::Down => TREND_NUDGE_PX,
        TrendDirection::Neutral => return 0.0,
    };
    let t = t.clamp(0.0, 1.0);
    if t >= 1.0 {
        return 0.0;
    }
    if t < 0.4 {
        peak * ease::POP.solve(t / 0.4).clamp(0.0, 1.1)
    } else {
        peak * (1.0 - ease::POP.solve((t - 0.4) / 0.6))
    }
}

struct TrendBadgeState {
    rolling: RollingText,
    last_dir: TrendDirection,
    last_value: f64,
    last_changed_at: Option<Instant>,
    nudge_at: Option<Instant>,
}

/// Trend direction displayed on a [`StatCard`] badge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrendDirection {
    #[default]
    Neutral,
    Up,
    Down,
}

/// KPI metric card with optional animated [`TweenNumber`], trend indicator, target bar, and
/// [`Sparkline`].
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
    target: Option<f32>,
    target_label: Option<SharedString>,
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
            target: None,
            target_label: None,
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

    /// Optional numeric goal; paints a `4 px` rounded progress bar (`value / target`) animated
    /// over `600 ms` with `ease::SIGNATURE`.
    pub fn target(mut self, target: f32) -> Self {
        self.target = Some(target);
        self
    }

    /// Custom label for the [`target`](Self::target) bar (defaults to `"Meta: <formatted>"`).
    pub fn target_label(mut self, label: impl Into<SharedString>) -> Self {
        self.target_label = Some(label.into());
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
        let at = motion::now();
        let reduced = motion::reduced_motion();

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
            let dir = *dir;
            let (fg, arrow) = match dir {
                TrendDirection::Up => (c.success, "▲"),
                TrendDirection::Down => (c.error, "▼"),
                TrendDirection::Neutral => (c.muted, "→"),
            };

            let init_nudge = if !reduced
                && dir != TrendDirection::Neutral
                && (self.changed_at.is_some() || self.previous_value.is_some())
            {
                Some(self.changed_at.unwrap_or(at))
            } else {
                None
            };
            let init_rolling = RollingText::new(txt.as_ref())
                .font_family(ty.ui_family)
                .text_size(px(11.0))
                .line_height(px(14.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg);

            let badge_state = window.use_keyed_state(
                ElementId::NamedChild(
                    Box::new(self.id.clone()),
                    SharedString::new_static("trend-badge"),
                ),
                cx,
                |_, _| TrendBadgeState {
                    rolling: init_rolling,
                    last_dir: dir,
                    last_value: self.value,
                    last_changed_at: self.changed_at,
                    nudge_at: init_nudge,
                },
            );

            let (nudge_y, rolling_el) = badge_state.update(cx, |st, _| {
                let old = std::mem::replace(&mut st.rolling, RollingText::new(""));
                st.rolling = old
                    .font_family(ty.ui_family)
                    .text_size(px(11.0))
                    .line_height(px(14.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(fg);

                let value_changed = (self.value - st.last_value).abs() > 1e-6;
                let dir_changed = dir != st.last_dir;
                let text_changed = st.rolling.text() != txt.as_ref();
                let trigger_changed =
                    self.changed_at != st.last_changed_at && self.changed_at.is_some();

                if text_changed {
                    if dir != TrendDirection::Neutral {
                        let roll_dir = match dir {
                            TrendDirection::Up => RollDirection::Up,
                            TrendDirection::Down => RollDirection::Down,
                            TrendDirection::Neutral => RollDirection::Up,
                        };
                        st.rolling.set_with(txt.as_ref(), roll_dir);
                    } else {
                        st.rolling.set(txt.as_ref());
                    }
                }

                if value_changed || dir_changed || text_changed || trigger_changed {
                    st.last_dir = dir;
                    st.last_value = self.value;
                    st.last_changed_at = self.changed_at;
                    if !reduced && dir != TrendDirection::Neutral {
                        st.nudge_at =
                            Some(self.changed_at.filter(|_| trigger_changed).unwrap_or(at));
                    } else {
                        st.nudge_at = None;
                    }
                }

                let ny = match (st.nudge_at, reduced) {
                    (_, true) | (None, false) => {
                        st.nudge_at = None;
                        0.0
                    }
                    (Some(start), false) => {
                        let t_nudge = motion::progress(start, TREND_NUDGE_DURATION, at);
                        if t_nudge < 1.0 {
                            motion::request_frame(window);
                            trend_arrow_nudge_y(dir, t_nudge)
                        } else {
                            st.nudge_at = None;
                            0.0
                        }
                    }
                };

                let el = st.rolling.element(window);
                (ny, el)
            });

            div()
                .px(px(7.0))
                .py(px(2.0))
                .rounded_full()
                .bg(gpui::Rgba {
                    a: fg.a * 0.14,
                    ..fg
                })
                .flex()
                .flex_row()
                .items_center()
                .gap(px(3.0))
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg)
                .whitespace_nowrap()
                .child(
                    div()
                        .relative()
                        .top(px(nudge_y))
                        .whitespace_nowrap()
                        .child(arrow),
                )
                .child(rolling_el)
        });

        let spark_id =
            ElementId::NamedChild(Box::new(self.id.clone()), SharedString::new_static("spark"));
        let spark_el = self.spark.map(|vals| {
            let color = self
                .spark_color
                .unwrap_or(match self.trend.as_ref().map(|x| x.0) {
                    Some(TrendDirection::Down) => c.error,
                    Some(TrendDirection::Up) => c.success,
                    _ => c.accent,
                });
            Sparkline::new(&t, vals)
                .id(spark_id)
                .width(px(88.0))
                .height(px(32.0))
                .color(color)
                .animate_from(self.changed_at)
        });

        let target_bar = self
            .target
            .filter(|&goal| goal.is_finite() && goal > 0.0)
            .map(|goal| {
                let target_ratio = ((self.value as f32) / goal).clamp(0.0, 1.0);
                let init_ratio = if reduced {
                    target_ratio
                } else if let Some(prev) = self.previous_value {
                    ((prev as f32) / goal).clamp(0.0, 1.0)
                } else if self.changed_at.is_some() {
                    0.0
                } else {
                    target_ratio
                };
                let bar_tween = window.use_keyed_state(
                    ElementId::NamedChild(
                        Box::new(self.id.clone()),
                        SharedString::new_static("target-bar"),
                    ),
                    cx,
                    |_, _| Tween::new(init_ratio),
                );
                let animated_ratio = bar_tween
                    .update(cx, |tw, _| {
                        if reduced {
                            tw.set(target_ratio);
                        } else {
                            tw.to_at(target_ratio, TARGET_BAR_DURATION, ease::SIGNATURE, at);
                        }
                        tw.tick(window)
                    })
                    .clamp(0.0, 1.0);

                let label_text = self.target_label.unwrap_or_else(|| {
                    SharedString::from(format!("Meta: {}", fmt.format(f64::from(goal))))
                });
                let pct_text = format!("{:.0} %", target_ratio * 100.0);
                let track_color = Rgba {
                    a: c.text.a * 0.12,
                    ..c.text
                };
                let fill_color =
                    self.spark_color
                        .unwrap_or(match self.trend.as_ref().map(|x| x.0) {
                            Some(TrendDirection::Down) => c.error,
                            Some(TrendDirection::Up) => c.success,
                            _ => c.accent,
                        });

                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .text_size(px(11.0))
                                    .text_color(c.muted)
                                    .whitespace_nowrap()
                                    .child(label_text),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(c.muted)
                                    .whitespace_nowrap()
                                    .child(pct_text),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(4.0))
                            .rounded_full()
                            .bg(track_color)
                            .overflow_hidden()
                            .child(
                                canvas(
                                    |_, _, _| (),
                                    move |bounds, (), window, _| {
                                        let bw = f32::from(bounds.size.width);
                                        let fill_w = (bw * animated_ratio).clamp(0.0, bw);
                                        if fill_w <= 0.0 {
                                            return;
                                        }
                                        window.paint_quad(quad(
                                            Bounds::new(
                                                bounds.origin,
                                                size(px(fill_w), bounds.size.height),
                                            ),
                                            px(2.0),
                                            fill_color,
                                            px(0.0),
                                            transparent_black(),
                                            BorderStyle::default(),
                                        ));
                                    },
                                )
                                .size_full(),
                            ),
                    )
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
            })
            .children(target_bar);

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
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::open_window;

    #[test]
    fn trend_arrow_nudge_peaks_in_direction_and_settles_to_zero() {
        assert_eq!(trend_arrow_nudge_y(TrendDirection::Neutral, 0.4), 0.0);
        let up_peak = trend_arrow_nudge_y(TrendDirection::Up, 0.4);
        assert!((up_peak - (-3.0)).abs() < 1e-4, "up_peak={up_peak}");
        let down_peak = trend_arrow_nudge_y(TrendDirection::Down, 0.4);
        assert!((down_peak - 3.0).abs() < 1e-4, "down_peak={down_peak}");
        assert_eq!(trend_arrow_nudge_y(TrendDirection::Up, 1.0), 0.0);
        assert_eq!(trend_arrow_nudge_y(TrendDirection::Down, 1.0), 0.0);
    }

    struct StatHarness {
        value: f64,
        prev: Option<f64>,
        changed_at: Option<Instant>,
        trend_dir: TrendDirection,
        trend_text: &'static str,
        target: Option<f32>,
        target_label: Option<&'static str>,
    }

    impl gpui::Render for StatHarness {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            let mut card = StatCard::new("sc-test", &theme, "Usuarios activos", self.value)
                .previous_value(self.prev)
                .changed_at(self.changed_at)
                .icon(Icon::Users)
                .trend(self.trend_dir, self.trend_text)
                .spark(vec![18.0, 22.0, 20.0, 27.0, 34.0])
                .caption("Últimos 7 días");
            if let Some(t) = self.target {
                card = card.target(t);
            }
            if let Some(lbl) = self.target_label {
                card = card.target_label(lbl);
            }
            layout_probe::mark(
                div().size_full().p(px(12.0)).child(card),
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
            trend_dir: TrendDirection::Up,
            trend_text: "+14.2 %",
            target: Some(2000.0),
            target_label: None,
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
    fn stat_card_target_bar_and_trend_updates_animate_and_settle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, move |_, _| StatHarness {
            value: 1000.0,
            prev: None,
            changed_at: None,
            trend_dir: TrendDirection::Up,
            trend_text: "+12.0 %",
            target: Some(2000.0),
            target_label: Some("Meta: 2.000"),
        });
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.value = 1650.0;
            h.prev = Some(1000.0);
            h.changed_at = Some(motion::now());
            h.trend_dir = TrendDirection::Down;
            h.trend_text = "-4.5 %";
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "target bar + rolling badge + arrow nudge should request frames"
        );
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn stat_card_reduced_motion_is_immediately_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let t0 = crate::motion::now();
        let (view, vcx) = open_window(cx, move |_, _| StatHarness {
            value: 840.0,
            prev: Some(400.0),
            changed_at: Some(t0),
            trend_dir: TrendDirection::Up,
            trend_text: "+24.0 %",
            target: Some(1200.0),
            target_label: None,
        });
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.value = 1050.0;
            h.trend_dir = TrendDirection::Down;
            h.trend_text = "-8.0 %";
            h.changed_at = Some(motion::now());
            cx.notify();
        });
        assert_idle(vcx);
    }
}
