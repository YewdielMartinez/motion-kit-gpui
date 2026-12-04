//! `StatCard`: KPI summary card with animated numeric count-up via [`TweenNumber`], trend badge,
//! optional [`Sparkline`], and caption.
//!
//! Motion (web `stat-card/engine.ts`, `motion/count.ts`):
//! - **First appearance** (the web counts on view): the figure counts from 0 in 600 ms `FLOW`
//!   (from [`previous_value`](StatCard::previous_value) in 900 ms when one is given); the badge
//!   pops (`opacity 0 -> 1`, `scale .6 -> 1`, 350 ms `POP` after 450 ms) and its arrow settles
//!   (`y +-4 -> 0`, 450 ms `CLICK` after 600 ms); the sparkline draws (see [`Sparkline`]); the
//!   target bar fills in 800 ms `WIPE` after 200 ms.
//! - **Updates**: the figure counts 900 ms `FLOW`; the trend text rolls in 300 ms; a changed
//!   trend pops its arrow (`scale .6 -> 1`, 350 ms `CLICK`); the target bar glides 600 ms
//!   `WIPE`; the sparkline morphs.
//! - Reduced motion shows every final state at once; nothing asks for frames at rest.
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

/// The first count (`countTo` default, `TIMING.number`) and an update count (`engine.ts:218`).
const COUNT_FIRST: Duration = Duration::from_millis(600);
const COUNT_UPDATE: Duration = Duration::from_millis(900);
/// Target bar: entrance 800 ms after 200 ms, update 600 ms, `WIPE` (`engine.ts:199,240`).
const TARGET_ENTER: Duration = Duration::from_millis(800);
const TARGET_DELAY: Duration = Duration::from_millis(200);
const TARGET_UPDATE: Duration = Duration::from_millis(600);
/// Badge pop: 350 ms `POP` after 450 ms (`engine.ts:230`).
const BADGE_POP: Duration = Duration::from_millis(350);
const BADGE_DELAY: Duration = Duration::from_millis(450);
/// Arrow settle: 450 ms `CLICK` after 600 ms, from `+-4 px` (`engine.ts:231`).
const ARROW_SETTLE: Duration = Duration::from_millis(450);
const ARROW_DELAY: Duration = Duration::from_millis(600);
/// Arrow pop on a trend change: `scale .6 -> 1`, 350 ms `CLICK` (`engine.ts:168`).
const ARROW_POP: Duration = Duration::from_millis(350);
/// The trend text roll (`rollDigits(..., 0.3)`, `engine.ts:167`).
const DELTA_ROLL: Duration = Duration::from_millis(300);
/// The whole first appearance (the sparkline's dot lands last, at 1150 ms).
const ENTRANCE_LEN: Duration = Duration::from_millis(1150);

fn share(elapsed: Duration, delay: Duration, total: Duration) -> f32 {
    (elapsed.saturating_sub(delay).as_secs_f32() / total.as_secs_f32()).clamp(0.0, 1.0)
}

/// `(opacity, scale, arrow y px)` of the trend badge `elapsed` into the entrance.
pub(crate) fn badge_entrance_at(dir: TrendDirection, elapsed: Duration) -> (f32, f32, f32) {
    let pop = ease::POP.solve(share(elapsed, BADGE_DELAY, BADGE_POP));
    let from_y = if dir == TrendDirection::Down {
        -4.0
    } else {
        4.0
    };
    let settle = ease::CLICK.solve(share(elapsed, ARROW_DELAY, ARROW_SETTLE));
    (
        pop.clamp(0.0, 1.0),
        0.6 + 0.4 * pop,
        from_y * (1.0 - settle),
    )
}

struct TrendBadgeState {
    rolling: RollingText,
    last_dir: TrendDirection,
    arrow_pop_at: Option<Instant>,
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
            duration: COUNT_UPDATE,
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

    /// Optional numeric goal; paints a `4 px` rounded progress bar (`value / target`) that fills
    /// in `800 ms` `WIPE` on the first appearance and glides `600 ms` on updates.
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

        // The first appearance (`enter()`, the web counts on view): when it started.
        let entered_at = *window
            .use_keyed_state(
                ElementId::NamedChild(Box::new(self.id.clone()), SharedString::new_static("enter")),
                cx,
                |_, _| (!reduced).then(|| self.changed_at.unwrap_or(at)),
            )
            .read(cx);
        let entrance = entered_at
            .map(|start| at.saturating_duration_since(start))
            .filter(|e| *e < ENTRANCE_LEN);
        if entrance.is_some() {
            motion::request_frame(window);
        }

        let fmt = self.format;
        let dur = self.duration;
        let (initial_val, first_dur) = match self.previous_value {
            Some(prev) => (prev, dur),
            None if reduced => (self.value, dur),
            None => (0.0, COUNT_FIRST),
        };
        let counter = window.use_keyed_state(
            ElementId::NamedChild(Box::new(self.id.clone()), SharedString::new_static("count")),
            cx,
            |_, _| {
                TweenNumber::new(initial_val)
                    .number_format(fmt)
                    .duration(first_dur)
                    .ease(ease::FLOW)
            },
        );
        counter.update(cx, |tn, _| {
            if (tn.target() - self.value).abs() > 1e-6 {
                if !tn.is_running() && (tn.value() - initial_val).abs() > 1e-9 {
                    // Updates after the first count take 900 ms.
                    let old = std::mem::replace(tn, TweenNumber::new(0.0));
                    *tn = old.duration(dur);
                }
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

            let init_rolling = RollingText::new(txt.as_ref())
                .font_family(ty.ui_family)
                .text_size(px(11.0))
                .line_height(px(14.0))
                .font_weight(FontWeight::MEDIUM)
                .duration(DELTA_ROLL)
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
                    arrow_pop_at: None,
                },
            );

            let (arrow_scale, rolling_el) = badge_state.update(cx, |st, _| {
                let dir_changed = dir != st.last_dir;
                if dir_changed {
                    let old = std::mem::replace(&mut st.rolling, RollingText::new(""));
                    st.rolling = old.text_color(fg);
                    st.last_dir = dir;
                    st.arrow_pop_at = (!reduced).then_some(at);
                }
                let text_changed = st.rolling.text() != txt.as_ref();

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

                let scale = match st.arrow_pop_at {
                    Some(start) if !reduced => {
                        let t = motion::progress(start, ARROW_POP, at);
                        if t < 1.0 {
                            motion::request_frame(window);
                            0.6 + 0.4 * ease::CLICK.solve(t)
                        } else {
                            st.arrow_pop_at = None;
                            1.0
                        }
                    }
                    _ => {
                        st.arrow_pop_at = None;
                        1.0
                    }
                };

                let el = st.rolling.element(window);
                (scale, el)
            });
            let (badge_opacity, badge_scale, arrow_y) =
                entrance.map_or((1.0, 1.0, 0.0), |e| badge_entrance_at(dir, e));

            div()
                .opacity(badge_opacity)
                .px(px(7.0 * badge_scale))
                .py(px(2.0 * badge_scale))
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
                        .top(px(arrow_y))
                        .text_size(px(11.0 * arrow_scale))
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
                .animate_from(entered_at)
        });

        let target_bar = self
            .target
            .filter(|&goal| goal.is_finite() && goal > 0.0)
            .map(|goal| {
                let target_ratio = ((self.value as f32) / goal).clamp(0.0, 1.0);
                let bar_tween = window.use_keyed_state(
                    ElementId::NamedChild(
                        Box::new(self.id.clone()),
                        SharedString::new_static("target-bar"),
                    ),
                    cx,
                    |_, _| {
                        // First appearance: fills from 0 in 800 ms after 200 ms (`engine.ts:240`).
                        let mut tw = Tween::new(if reduced { target_ratio } else { 0.0 });
                        if let Some(start) = entered_at {
                            tw.to_at(target_ratio, TARGET_ENTER, ease::WIPE, start + TARGET_DELAY);
                        }
                        tw
                    },
                );
                let animated_ratio = bar_tween
                    .update(cx, |tw, _| {
                        if reduced {
                            tw.set(target_ratio);
                        } else if (tw.target() - target_ratio).abs() > 1e-6 {
                            tw.to(target_ratio, TARGET_UPDATE, ease::WIPE);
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
    fn badge_entrance_follows_the_engine() {
        // stat-card/engine.ts:230-231.
        let ms = Duration::from_millis;
        assert_eq!(
            badge_entrance_at(TrendDirection::Up, ms(0)),
            (0.0, 0.6, 4.0)
        );
        assert_eq!(badge_entrance_at(TrendDirection::Down, ms(0)).2, -4.0);
        let (o, sc, y) = badge_entrance_at(TrendDirection::Up, ms(1050));
        assert!((o - 1.0).abs() < 1e-4 && (sc - 1.0).abs() < 1e-4 && y.abs() < 1e-3);
        assert_eq!(COUNT_FIRST.as_millis(), 600);
        assert_eq!(COUNT_UPDATE.as_millis(), 900);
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

        advance(Duration::from_millis(1200));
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
        settle(vcx);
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
