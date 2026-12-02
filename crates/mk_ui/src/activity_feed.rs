//! `ActivityFeed`: day-grouped chronological activity stream with live staggered
//! [`Enter::Rise`](crate::Enter::Rise) entrance for newly appended events.
//!
//! ```ignore
//! ActivityFeed::new("feed", &theme, items)
//! ```

use std::time::Instant;

use gpui::{
    App, Div, ElementId, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString,
    StyleRefinement, Styled, Window, div, prelude::*, px,
};
use mk_icons::{Icon, icon};
use mk_theme::Theme;

use crate::empty_state::EmptyState;
use crate::layout_probe::{self, BoxKind};
use crate::motion::{self, Enter, Stagger, enter_with};
use crate::surface::SectionLabel;
use crate::timeline::TimelineTone;

/// One activity entry in an [`ActivityFeed`].
#[derive(Clone, Debug)]
pub struct ActivityItem {
    pub id: SharedString,
    pub actor: SharedString,
    pub action: SharedString,
    pub target: Option<SharedString>,
    pub detail: Option<SharedString>,
    pub timestamp: SharedString,
    pub day_group: SharedString,
    pub icon: Icon,
    pub tone: TimelineTone,
    pub entered_at: Option<Instant>,
}

impl ActivityItem {
    pub fn new(
        id: impl Into<SharedString>,
        actor: impl Into<SharedString>,
        action: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            actor: actor.into(),
            action: action.into(),
            target: None,
            detail: None,
            timestamp: SharedString::new_static("ahora"),
            day_group: SharedString::new_static("Hoy"),
            icon: Icon::Bolt,
            tone: TimelineTone::Default,
            entered_at: None,
        }
    }

    pub fn target(mut self, target: impl Into<SharedString>) -> Self {
        self.target = Some(target.into());
        self
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn timestamp(mut self, timestamp: impl Into<SharedString>) -> Self {
        self.timestamp = timestamp.into();
        self
    }

    pub fn day_group(mut self, group: impl Into<SharedString>) -> Self {
        self.day_group = group.into();
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = icon;
        self
    }

    pub fn tone(mut self, tone: TimelineTone) -> Self {
        self.tone = tone;
        self
    }

    /// Marks this item as newly arrived at `at` so it animates in once without re-animating older items.
    pub fn entered_at(mut self, at: Option<Instant>) -> Self {
        self.entered_at = at;
        self
    }
}

/// Groups item indices by [`ActivityItem::day_group`] preserving first-seen day order.
///
/// ```
/// use mk_ui::activity_feed::{ActivityItem, group_activities_by_day};
///
/// let items = vec![
///     ActivityItem::new("1", "Ana", "creó").day_group("Hoy"),
///     ActivityItem::new("2", "Luis", "editó").day_group("Ayer"),
///     ActivityItem::new("3", "Ana", "cerró").day_group("Hoy"),
/// ];
/// let groups = group_activities_by_day(&items);
/// assert_eq!(groups.len(), 2);
/// assert_eq!(groups[0].0.as_ref(), "Hoy");
/// assert_eq!(groups[0].1, vec![0, 2]);
/// assert_eq!(groups[1].0.as_ref(), "Ayer");
/// ```
pub fn group_activities_by_day(items: &[ActivityItem]) -> Vec<(SharedString, Vec<usize>)> {
    let mut groups: Vec<(SharedString, Vec<usize>)> = Vec::new();
    for (ix, item) in items.iter().enumerate() {
        if let Some(pos) = groups.iter().position(|(g, _)| g == &item.day_group) {
            groups[pos].1.push(ix);
        } else {
            groups.push((item.day_group.clone(), vec![ix]));
        }
    }
    groups
}

/// Chronological activity stream grouped by day.
#[derive(IntoElement)]
pub struct ActivityFeed {
    base: Div,
    id: ElementId,
    theme: Theme,
    items: Vec<ActivityItem>,
    stagger: Stagger,
    feed_entered_at: Option<Instant>,
    compact: bool,
    empty_label: SharedString,
}

impl ActivityFeed {
    pub fn new(id: impl Into<ElementId>, theme: &Theme, items: Vec<ActivityItem>) -> Self {
        Self {
            base: div().flex().flex_col().min_w_0(),
            id: id.into(),
            theme: *theme,
            items,
            stagger: Stagger::FLOW,
            feed_entered_at: None,
            compact: false,
            empty_label: SharedString::new_static("Sin actividad reciente"),
        }
    }

    pub fn stagger(mut self, stagger: Stagger) -> Self {
        self.stagger = stagger;
        self
    }

    pub fn feed_entered_at(mut self, at: Option<Instant>) -> Self {
        self.feed_entered_at = at;
        self
    }

    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    pub fn empty_label(mut self, label: impl Into<SharedString>) -> Self {
        self.empty_label = label.into();
        self
    }
}

impl Styled for ActivityFeed {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for ActivityFeed {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let t = self.theme;
        let c = t.colors;
        let ty = t.typography;

        if self.items.is_empty() {
            return layout_probe::mark(
                self.base
                    .id(self.id)
                    .rounded(px(12.0))
                    .bg(c.surface_1)
                    .child(
                        EmptyState::new(&t, self.empty_label)
                            .icon(Icon::Bell)
                            .padding_y(20.0),
                    ),
                BoxKind::Region,
                "activity_feed",
                false,
            );
        }

        let groups = group_activities_by_day(&self.items);
        let row_py = if self.compact { 6.0 } else { 8.0 };

        let mut sections = Vec::with_capacity(groups.len());
        let mut global_ix = 0usize;

        for (day, indices) in groups {
            let mut rows = Vec::with_capacity(indices.len());
            for ix in indices {
                let item = &self.items[ix];
                let tone_color = item.tone.color(&t);
                let badge_bg = if item.tone == TimelineTone::Default {
                    c.surface_3
                } else {
                    gpui::Rgba {
                        a: tone_color.a * 0.16,
                        ..tone_color
                    }
                };
                let badge_fg = if item.tone == TimelineTone::Default {
                    c.muted
                } else {
                    tone_color
                };

                let mut summary = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(ty.ui_size_sm))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c.text)
                            .whitespace_nowrap()
                            .child(item.actor.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(ty.ui_size_sm))
                            .text_color(c.muted)
                            .child(item.action.clone()),
                    );
                if let Some(target) = &item.target {
                    summary = summary.child(
                        div()
                            .text_size(px(ty.ui_size_sm))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c.text)
                            .child(target.clone()),
                    );
                }

                let row = div()
                    .w_full()
                    .px(px(10.0))
                    .py(px(row_py))
                    .rounded(px(10.0))
                    .bg(c.surface_1)
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(10.0))
                    .child(
                        div()
                            .size(px(26.0))
                            .rounded_full()
                            .bg(badge_bg)
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(item.icon, 13.0, badge_fg)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_row()
                                    .items_start()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .child(div().flex_1().min_w_0().child(summary))
                                    .child(
                                        div()
                                            .flex_none()
                                            .text_size(px(11.0))
                                            .text_color(c.muted)
                                            .whitespace_nowrap()
                                            .child(item.timestamp.clone()),
                                    ),
                            )
                            .when_some(item.detail.clone(), |d, detail| {
                                d.child(div().text_size(px(12.0)).text_color(c.muted).child(detail))
                            }),
                    );

                let el =
                    if let Some(item_at) = item.entered_at.filter(|_| !motion::reduced_motion()) {
                        enter_with(row, Enter::Rise, None, 0, self.stagger, Some(item_at))
                            .into_any_element()
                    } else if self.feed_entered_at.is_some() && !motion::reduced_motion() {
                        enter_with(
                            row,
                            Enter::Rise,
                            None,
                            global_ix,
                            self.stagger,
                            self.feed_entered_at,
                        )
                        .into_any_element()
                    } else {
                        row.into_any_element()
                    };
                global_ix += 1;
                rows.push(el);
            }

            sections.push(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(SectionLabel::new(&t, day))
                    .children(rows),
            );
        }

        layout_probe::mark(
            self.base
                .id(self.id)
                .font_family(ty.ui_family)
                .flex()
                .flex_col()
                .gap(px(14.0))
                .children(sections),
            BoxKind::Region,
            "activity_feed",
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{Context, TestAppContext};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{advance, assert_idle, freeze_clock, reduced_motion_override};
    use crate::testing::open_window;

    #[test]
    fn group_activities_by_day_preserves_order() {
        let items = vec![
            ActivityItem::new("1", "Ana", "creó").day_group("Hoy"),
            ActivityItem::new("2", "Luis", "fusionó").day_group("Ayer"),
            ActivityItem::new("3", "Ana", "comentó").day_group("Hoy"),
        ];
        let grouped = group_activities_by_day(&items);
        assert_eq!(grouped.len(), 2);
        assert_eq!(grouped[0].0.as_ref(), "Hoy");
        assert_eq!(grouped[0].1, vec![0, 2]);
        assert_eq!(grouped[1].0.as_ref(), "Ayer");
        assert_eq!(grouped[1].1, vec![1]);
    }

    struct FeedHarness {
        items: Vec<ActivityItem>,
    }

    impl gpui::Render for FeedHarness {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            layout_probe::mark(
                div().size_full().p(px(12.0)).child(ActivityFeed::new(
                    "af-test",
                    &theme,
                    self.items.clone(),
                )),
                BoxKind::Region,
                "root",
                false,
            )
        }
    }

    #[gpui::test]
    fn live_entry_settles_to_idle_and_passes_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let t0 = motion::now();
        let items = vec![
            ActivityItem::new("1", "Sara", "publicó")
                .target("v0.4.0")
                .tone(TimelineTone::Success)
                .icon(Icon::Check)
                .timestamp("hace 1m")
                .entered_at(Some(t0)),
            ActivityItem::new("2", "Mateo", "revisó")
                .target("PR #12")
                .day_group("Ayer")
                .timestamp("18:40"),
        ];
        let (_, vcx) = open_window(cx, move |_, _| FeedHarness { items });

        advance(Duration::from_millis(800));
        assert_idle(vcx);

        let frame = measure(vcx, 560.0, 320.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "layout issues: {bad:?}");
    }

    #[gpui::test]
    fn empty_feed_is_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let (_, vcx) = open_window(cx, |_, _| FeedHarness { items: Vec::new() });
        assert_idle(vcx);
    }
}
