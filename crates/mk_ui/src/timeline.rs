//! `Timeline`: chronological event list with a vertical connector line drawn via
//! [`DrawPath`](crate::motion::DrawPath) and staggered [`Enter::Rise`](crate::Enter::Rise) items.
//!
//! ```ignore
//! Timeline::new("deploy-log", &theme, items)
//!     .entered_at(Some(motion::now()))
//! ```

use std::time::{Duration, Instant};

use gpui::{
    App, Div, ElementId, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString,
    StyleRefinement, Styled, Window, div, prelude::*, px,
};
use mk_icons::{Icon, icon};
use mk_theme::{Rgba, Theme};

use crate::layout_probe::{self, BoxKind};
use crate::motion::{self, DrawPath, Enter, Stagger, enter_with};

/// Duration of the vertical line draw-in animation (`500 ms`).
pub const TIMELINE_DRAW_DURATION: Duration = Duration::from_millis(500);

/// Visual semantic tone for timeline and activity nodes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimelineTone {
    #[default]
    Default,
    Accent,
    Success,
    Warning,
    Error,
}

impl TimelineTone {
    pub fn color(self, theme: &Theme) -> Rgba {
        let c = theme.colors;
        match self {
            TimelineTone::Default => c.outline,
            TimelineTone::Accent => c.accent,
            TimelineTone::Success => c.success,
            TimelineTone::Warning => c.warning,
            TimelineTone::Error => c.error,
        }
    }
}

/// Progress (`0.0..=1.0`) of the vertical connector draw-in at `at` on `ease::SIGNATURE`.
///
/// ```
/// use std::time::Instant;
/// use mk_ui::timeline::{TIMELINE_DRAW_DURATION, timeline_line_progress_at};
///
/// let t0 = Instant::now();
/// assert_eq!(timeline_line_progress_at(None, t0), 1.0);
/// assert_eq!(timeline_line_progress_at(Some(t0), t0 + TIMELINE_DRAW_DURATION), 1.0);
/// ```
pub fn timeline_line_progress_at(entered_at: Option<Instant>, at: Instant) -> f32 {
    if motion::reduced_motion() {
        return 1.0;
    }
    let Some(start) = entered_at else {
        return 1.0;
    };
    let linear = motion::progress(start, TIMELINE_DRAW_DURATION, at);
    motion::ease::SIGNATURE.solve(linear).clamp(0.0, 1.0)
}

/// One event entry in a [`Timeline`].
#[derive(Clone, Debug)]
pub struct TimelineItem {
    pub title: SharedString,
    pub description: Option<SharedString>,
    pub timestamp: Option<SharedString>,
    pub badge: Option<SharedString>,
    pub icon: Option<Icon>,
    pub tone: TimelineTone,
}

impl TimelineItem {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            description: None,
            timestamp: None,
            badge: None,
            icon: None,
            tone: TimelineTone::Default,
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn timestamp(mut self, timestamp: impl Into<SharedString>) -> Self {
        self.timestamp = Some(timestamp.into());
        self
    }

    pub fn badge(mut self, badge: impl Into<SharedString>) -> Self {
        self.badge = Some(badge.into());
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn tone(mut self, tone: TimelineTone) -> Self {
        self.tone = tone;
        self
    }
}

/// Chronological event list with [`DrawPath`] connector and staggered entrance.
#[derive(IntoElement)]
pub struct Timeline {
    base: Div,
    id: ElementId,
    theme: Theme,
    items: Vec<TimelineItem>,
    entered_at: Option<Instant>,
    stagger: Stagger,
    compact: bool,
}

impl Timeline {
    pub fn new(id: impl Into<ElementId>, theme: &Theme, items: Vec<TimelineItem>) -> Self {
        Self {
            base: div().flex().flex_col().min_w_0(),
            id: id.into(),
            theme: *theme,
            items,
            entered_at: None,
            stagger: Stagger::FLOW,
            compact: false,
        }
    }

    pub fn entered_at(mut self, entered_at: Option<Instant>) -> Self {
        self.entered_at = entered_at;
        self
    }

    pub fn stagger(mut self, stagger: Stagger) -> Self {
        self.stagger = stagger;
        self
    }

    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }
}

impl Styled for Timeline {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

const LINE_POINTS: [[f32; 2]; 2] = [[4.0, 0.0], [4.0, 100.0]];

impl RenderOnce for Timeline {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let t = self.theme;
        let c = t.colors;
        let ty = t.typography;
        let node_size = if self.compact { 12.0 } else { 24.0 };
        let rail_w = 24.0_f32;
        let item_gap = if self.compact { 10.0 } else { 16.0 };
        let show_line = self.items.len() > 1;
        let line_progress = timeline_line_progress_at(self.entered_at, motion::now());

        let line_el = show_line.then(|| {
            let mut path = DrawPath::new(8.0, 100.0, c.outline_soft)
                .polyline(&LINE_POINTS[..])
                .width(px(1.5))
                .round_caps(false);
            if self.entered_at.is_some() && !motion::reduced_motion() && line_progress < 1.0 {
                path = path.animate(
                    self.entered_at,
                    TIMELINE_DRAW_DURATION,
                    motion::ease::SIGNATURE,
                );
            } else {
                path = path.progress(1.0);
            }
            div()
                .absolute()
                .left(px((rail_w - 8.0) * 0.5))
                .top(px(node_size * 0.5))
                .bottom(px(node_size * 0.5))
                .w(px(8.0))
                .child(path)
        });

        let rows = self.items.into_iter().enumerate().map(|(ix, item)| {
            let tone_color = item.tone.color(&t);
            let node_dot = if self.compact || item.icon.is_none() {
                let dot_sz = if self.compact { 8.0 } else { 10.0 };
                div()
                    .size(px(dot_sz))
                    .rounded_full()
                    .bg(tone_color)
                    .border_2()
                    .border_color(c.bg)
                    .into_any_element()
            } else if let Some(ic) = item.icon {
                let fg = match item.tone {
                    TimelineTone::Default => c.text,
                    TimelineTone::Accent => c.on_accent,
                    TimelineTone::Success => c.on_success,
                    TimelineTone::Warning | TimelineTone::Error => gpui::Rgba {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    },
                };
                div()
                    .size(px(node_size))
                    .rounded_full()
                    .bg(if item.tone == TimelineTone::Default {
                        c.surface_3
                    } else {
                        tone_color
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(ic, 12.0, fg))
                    .into_any_element()
            } else {
                div().into_any_element()
            };

            let row = div()
                .w_full()
                .flex()
                .flex_row()
                .items_start()
                .gap(px(12.0))
                .child(
                    div()
                        .w(px(rail_w))
                        .h(px(node_size))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(node_dot),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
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
                                        .flex_1()
                                        .child(
                                            div()
                                                .text_size(px(ty.ui_size_md))
                                                .line_height(px(ty.ui_size_md * 1.4))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(c.text)
                                                .whitespace_nowrap()
                                                .overflow_hidden()
                                                .text_ellipsis()
                                                .child(item.title),
                                        )
                                        .when_some(item.badge, |d, badge| {
                                            d.child(
                                                div()
                                                    .px(px(6.0))
                                                    .py(px(1.0))
                                                    .rounded_full()
                                                    .bg(c.surface_2)
                                                    .text_size(px(10.5))
                                                    .text_color(c.muted)
                                                    .whitespace_nowrap()
                                                    .child(badge),
                                            )
                                        }),
                                )
                                .when_some(item.timestamp, |d, ts| {
                                    d.child(
                                        div()
                                            .flex_none()
                                            .text_size(px(11.0))
                                            .text_color(c.muted)
                                            .whitespace_nowrap()
                                            .child(ts),
                                    )
                                }),
                        )
                        .when_some(item.description, |d, desc| {
                            d.child(
                                div()
                                    .text_size(px(ty.ui_size_sm))
                                    .line_height(px(ty.ui_size_sm * 1.45))
                                    .text_color(c.muted)
                                    .child(desc),
                            )
                        }),
                );

            if self.entered_at.is_some() && !motion::reduced_motion() {
                enter_with(row, Enter::Rise, None, ix, self.stagger, self.entered_at)
                    .into_any_element()
            } else {
                row.into_any_element()
            }
        });

        layout_probe::mark(
            self.base
                .id(self.id)
                .relative()
                .font_family(ty.ui_family)
                .flex()
                .flex_col()
                .gap(px(item_gap))
                .children(line_el)
                .children(rows),
            BoxKind::Region,
            "timeline",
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

    #[test]
    fn timeline_line_progress_tracks_500ms_and_reduced_motion() {
        let _r = reduced_motion_override(false);
        let t0 = Instant::now();
        assert_eq!(timeline_line_progress_at(None, t0), 1.0);
        assert_eq!(timeline_line_progress_at(Some(t0), t0), 0.0);
        let mid = timeline_line_progress_at(Some(t0), t0 + Duration::from_millis(250));
        assert!(mid > 0.0 && mid < 1.0, "mid={mid}");
        assert_eq!(
            timeline_line_progress_at(Some(t0), t0 + TIMELINE_DRAW_DURATION),
            1.0
        );

        let _r2 = reduced_motion_override(true);
        assert_eq!(timeline_line_progress_at(Some(t0), t0), 1.0);
    }

    struct TimelineHarness {
        entered_at: Option<Instant>,
        compact: bool,
    }

    impl gpui::Render for TimelineHarness {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            let items = vec![
                TimelineItem::new("Compilación iniciada")
                    .icon(Icon::Play)
                    .tone(TimelineTone::Accent)
                    .timestamp("10:21"),
                TimelineItem::new("Pruebas superadas")
                    .icon(Icon::Check)
                    .tone(TimelineTone::Success)
                    .badge("42/42")
                    .description("Todos los tests del workspace pasaron."),
                TimelineItem::new("Despliegue listo")
                    .icon(Icon::Bolt)
                    .tone(TimelineTone::Warning)
                    .timestamp("10:24"),
            ];
            layout_probe::mark(
                div().size_full().p(px(16.0)).child(
                    Timeline::new("tl-test", &theme, items)
                        .entered_at(self.entered_at)
                        .compact(self.compact),
                ),
                BoxKind::Region,
                "root",
                false,
            )
        }
    }

    #[gpui::test]
    fn timeline_animates_and_settles_to_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let t0 = motion::now();
        let (_, vcx) = open_window(cx, move |_, _| TimelineHarness {
            entered_at: Some(t0),
            compact: false,
        });

        advance(Duration::from_millis(1200));
        assert_idle(vcx);

        let frame = measure(vcx, 560.0, 320.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "layout issues: {bad:?}");
    }

    #[gpui::test]
    fn timeline_reduced_motion_is_immediately_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let t0 = motion::now();
        let (_, vcx) = open_window(cx, move |_, _| TimelineHarness {
            entered_at: Some(t0),
            compact: true,
        });
        assert_idle(vcx);
    }
}
