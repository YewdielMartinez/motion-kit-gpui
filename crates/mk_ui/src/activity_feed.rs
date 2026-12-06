//! `ActivityFeed`: day-grouped chronological activity stream with deterministic actor avatars,
//! action badges, live `is_live` `2.4 s` `accent_soft` highlight fade (`mk-af-fresh 2.4s ease-out`,
//! `activity-feed.css:152`), floating "↑ N novedades"
//! pill (`RollingText` + `Enter::Pop`), and "Cargar más" footer.
//!
//! ```ignore
//! ActivityFeed::new("feed", &theme, items)
//! ```

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Div, ElementId, FontWeight, Hsla, IntoElement, MouseButton, ParentElement, Pixels,
    RenderOnce, Rgba, SharedString, Size, StyleRefinement, Styled, Window, canvas, div, prelude::*,
    px,
};
use mk_icons::{Icon, icon};
use mk_theme::Theme;

use crate::color_math::{composite_over, hsla_to_rgba, relative_luminance};
use crate::empty_state::EmptyState;
use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::list::Spinner;
use crate::motion::{
    self, Enter, Interaction, RollingText, Stagger, Tween, enter_with, press_squash, state_layer,
};
use crate::surface::SectionLabel;
use crate::timeline::TimelineTone;

/// Duration of the `accent_soft` background highlight fade on live/newly-entered items: `2.4 s`
/// `ease-out` (`activity-feed.css:152`).
pub const ACTIVITY_LIVE_HIGHLIGHT_DURATION: Duration = Duration::from_millis(2400);
/// CSS `ease-out`, the curve of the fresh-entry fade.
const CSS_EASE_OUT: motion::Ease =
    motion::Ease::Cubic(motion::CubicBezier::new(0.0, 0.0, 0.58, 1.0));
/// Entries arrive `450 ms` `power2.out`, `50 ms` apart (`activity-feed/engine.ts:342`).
const ACTIVITY_ENTER_STAGGER: Stagger = Stagger::new(
    Duration::from_millis(450),
    Duration::from_millis(50),
    Duration::ZERO,
);

type ActionFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// Extracts up to two uppercase initials from an actor name (e.g. `"Ana Gómez"` -> `"AG"`).
///
/// ```
/// use mk_ui::activity_feed::actor_initials;
///
/// assert_eq!(actor_initials("Ana Gómez"), "AG");
/// assert_eq!(actor_initials("Sara"), "S");
/// assert_eq!(actor_initials("  "), "?");
/// ```
pub fn actor_initials(actor: &str) -> String {
    let mut out = String::new();
    for part in actor.split_whitespace().take(2) {
        if let Some(ch) = part.chars().next() {
            for upper in ch.to_uppercase() {
                out.push(upper);
            }
        }
    }
    if out.is_empty() { "?".to_string() } else { out }
}

fn actor_hue(actor: &str) -> f32 {
    let mut hash: u32 = 7;
    for ch in actor.chars() {
        hash = (hash.wrapping_mul(31).wrapping_add(ch as u32)) % 360;
    }
    hash as f32
}

/// Deterministic pastel/accent avatar background color derived from `actor` and `theme` polarity.
///
/// ```
/// use mk_theme::Theme;
/// use mk_ui::activity_feed::actor_avatar_color;
///
/// let theme = Theme::dark();
/// assert_eq!(actor_avatar_color("Ana Gómez", &theme), actor_avatar_color("Ana Gómez", &theme));
/// ```
pub fn actor_avatar_color(actor: &str, theme: &Theme) -> Rgba {
    let hue = actor_hue(actor) / 360.0;
    let is_dark = relative_luminance(theme.colors.bg) < 0.5;
    let (s, l) = if is_dark { (0.48, 0.27) } else { (0.62, 0.87) };
    hsla_to_rgba(Hsla {
        h: hue,
        s,
        l,
        a: 1.0,
    })
}

/// Contrasting ink color for [`actor_initials`] over [`actor_avatar_color`].
pub fn actor_avatar_ink(actor: &str, theme: &Theme) -> Rgba {
    let hue = actor_hue(actor) / 360.0;
    let is_dark = relative_luminance(theme.colors.bg) < 0.5;
    let (s, l) = if is_dark { (0.68, 0.86) } else { (0.68, 0.25) };
    hsla_to_rgba(Hsla {
        h: hue,
        s,
        l,
        a: 1.0,
    })
}

/// Alpha (`0.0..=1.0`) of the live highlight tint at `at` over [`ACTIVITY_LIVE_HIGHLIGHT_DURATION`].
pub fn activity_live_highlight_at(started: Option<Instant>, at: Instant) -> f32 {
    if motion::reduced_motion() {
        return 0.0;
    }
    let Some(start) = started else {
        return 0.0;
    };
    let p = motion::progress(start, ACTIVITY_LIVE_HIGHLIGHT_DURATION, at);
    if p >= 1.0 {
        return 0.0;
    }
    (1.0 - CSS_EASE_OUT.solve(p)).clamp(0.0, 1.0)
}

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
    pub is_live: bool,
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
            is_live: false,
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

    /// Marks this item as a live arrival so it keeps an `accent_soft` background highlight that
    /// fades out smoothly over `2.4 s` (`ease-out`).
    pub fn is_live(mut self, is_live: bool) -> Self {
        self.is_live = is_live;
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

#[derive(Default)]
struct LiveItemState {
    last_entered_at: Option<Instant>,
    live_started: Option<Instant>,
    highlight: Tween<f32>,
}

struct NewPillState {
    prev_count: usize,
    entered_at: Option<Instant>,
    roller: RollingText,
    pressed_at: Option<Instant>,
    last_size: Option<Size<Pixels>>,
}

impl Default for NewPillState {
    fn default() -> Self {
        Self {
            prev_count: 0,
            entered_at: None,
            roller: RollingText::new("0").duration(Duration::from_millis(300)),
            pressed_at: None,
            last_size: None,
        }
    }
}

#[derive(Default)]
struct LoadMoreState {
    pressed_at: Option<Instant>,
    last_size: Option<Size<Pixels>>,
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
    pending_count: usize,
    on_reveal_new: Option<ActionFn>,
    has_more: bool,
    loading_more: bool,
    on_load_more: Option<ActionFn>,
}

impl ActivityFeed {
    pub fn new(id: impl Into<ElementId>, theme: &Theme, items: Vec<ActivityItem>) -> Self {
        Self {
            base: div().flex().flex_col().min_w_0(),
            id: id.into(),
            theme: *theme,
            items,
            stagger: ACTIVITY_ENTER_STAGGER,
            feed_entered_at: None,
            compact: false,
            empty_label: SharedString::new_static("Sin actividad reciente"),
            pending_count: 0,
            on_reveal_new: None,
            has_more: false,
            loading_more: false,
            on_load_more: None,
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

    /// Shows a floating "↑ N novedades" pill at the top when `count > 0`, using `RollingText` on
    /// the counter and `Enter::Pop` (`300 ms`) on appearance.
    pub fn pending_count(mut self, count: usize) -> Self {
        self.pending_count = count;
        self
    }

    /// Callback fired when the user clicks or activates the "↑ N novedades" pill.
    pub fn on_reveal_new(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_reveal_new = Some(Rc::new(f));
        self
    }

    /// Shows the compact "Cargar más" footer button when `true`.
    pub fn has_more(mut self, has_more: bool) -> Self {
        self.has_more = has_more;
        self
    }

    /// Replaces the "Cargar más" button label with a loading spinner when `true`.
    pub fn loading_more(mut self, loading: bool) -> Self {
        self.loading_more = loading;
        self
    }

    /// Callback fired when the user clicks or activates "Cargar más".
    pub fn on_load_more(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_load_more = Some(Rc::new(f));
        self
    }
}

impl Styled for ActivityFeed {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

fn render_pending_pill(
    feed_id: &ElementId,
    theme: &Theme,
    pending_count: usize,
    on_reveal_new: Option<ActionFn>,
    window: &mut Window,
    cx: &mut App,
) -> Option<gpui::AnyElement> {
    let pill_state_entity = window.use_keyed_state(
        ElementId::NamedChild(Box::new(feed_id.clone()), "af-pill-state".into()),
        cx,
        |_, _| NewPillState::default(),
    );

    if pending_count == 0 {
        pill_state_entity.update(cx, |s, _| {
            s.prev_count = 0;
            s.entered_at = None;
            s.pressed_at = None;
            s.roller.jump_to("0");
        });
        return None;
    }

    let c = theme.colors;
    let ty = theme.typography;

    let (entered_at, pressed_at, last_size, roller_el) = pill_state_entity.update(cx, |s, _| {
        s.roller = s
            .roller
            .clone()
            .font_family(ty.ui_family)
            .text_size(px(12.0))
            .line_height(px(16.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c.on_accent_strong);
        if s.prev_count == 0 {
            s.entered_at = (!motion::reduced_motion()).then(motion::now);
            s.roller.jump_to(pending_count.to_string());
        } else if s.prev_count != pending_count {
            s.roller.set(pending_count.to_string());
        }
        s.prev_count = pending_count;
        let el = s.roller.element(window);
        (s.entered_at, s.pressed_at, s.last_size, el)
    });

    let pill_id = ElementId::Name(format!("{feed_id}-new-pill").into());
    let focus_handle = focus::handle(window, cx, &pill_id);
    let squashing = !motion::reduced_motion() && motion::squash_running(pressed_at, motion::now());
    let suffix = if pending_count == 1 {
        "novedad"
    } else {
        "novedades"
    };

    let mut pill = div()
        .id(pill_id.clone())
        .relative()
        .block_mouse_except_scroll()
        .h(px(28.0))
        .px(px(12.0))
        .rounded_full()
        .bg(c.accent_strong)
        .shadow(motion::elevation::shadow_soft(theme))
        .hover(move |s| s.bg(c.accent_strong_hover))
        .active(move |s| s.bg(c.accent_strong_press))
        .cursor_pointer()
        .font_family(ty.ui_family)
        .text_size(px(12.0))
        .line_height(px(16.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c.on_accent_strong)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .child(div().whitespace_nowrap().child("↑"))
        .child(roller_el)
        .child(div().whitespace_nowrap().child(suffix));

    let down_state = pill_state_entity.clone();
    pill = pill.on_mouse_down(MouseButton::Left, move |_, window, cx| {
        if !motion::reduced_motion() {
            down_state.update(cx, |s, _| s.pressed_at = Some(motion::now()));
            window.refresh();
        }
    });

    if let Some(cb) = on_reveal_new {
        let click_state = pill_state_entity.clone();
        pill = pill.on_click(move |ev, window, cx| {
            if !motion::reduced_motion() && matches!(ev, gpui::ClickEvent::Keyboard(_)) {
                click_state.update(cx, |s, _| s.pressed_at = Some(motion::now()));
                window.refresh();
            }
            cb(window, cx);
        });
    }

    if !squashing {
        let measure_state = pill_state_entity;
        pill = pill.child(
            canvas(
                move |bounds, _, cx| {
                    measure_state.update(cx, |s, _| {
                        if s.last_size != Some(bounds.size) {
                            s.last_size = Some(bounds.size);
                        }
                    });
                },
                |_, (), _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        );
        if !motion::reduced_motion() && motion::squash_running(pressed_at, motion::now()) {
            motion::request_frame(window);
        }
    }

    let marked = layout_probe::mark(
        pill,
        BoxKind::Widget,
        format!("↑ {pending_count} {suffix}"),
        false,
    );
    let wired = focus::wire(
        marked,
        Some(focus_handle),
        &pill_id,
        14.0,
        theme.focus_ring(),
    );

    let pill_body = if squashing && let Some(sz) = last_size {
        press_squash(wired, sz, pressed_at).into_any_element()
    } else {
        wired.into_any_element()
    };

    let pop_wrapped = if entered_at.is_some() && !motion::reduced_motion() {
        enter_with(
            pill_body,
            Enter::Pop,
            None,
            0,
            Enter::Pop.timing(),
            entered_at,
        )
        .into_any_element()
    } else {
        pill_body
    };

    Some(
        div()
            .w_full()
            .flex()
            .flex_row()
            .justify_center()
            .child(pop_wrapped)
            .into_any_element(),
    )
}

fn render_load_more(
    feed_id: &ElementId,
    theme: &Theme,
    has_more: bool,
    loading_more: bool,
    on_load_more: Option<ActionFn>,
    window: &mut Window,
    cx: &mut App,
) -> Option<gpui::AnyElement> {
    if !has_more && !loading_more {
        return None;
    }
    let c = theme.colors;
    let ty = theme.typography;

    if loading_more {
        return Some(
            div()
                .w_full()
                .flex()
                .flex_row()
                .justify_center()
                .child(
                    div()
                        .h(px(28.0))
                        .px(px(12.0))
                        .rounded_full()
                        .bg(c.surface_2)
                        .border_1()
                        .border_color(c.outline_soft)
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(Spinner::new(c.accent))
                        .child(
                            div()
                                .font_family(ty.ui_family)
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .text_color(c.muted)
                                .whitespace_nowrap()
                                .child("Cargando…"),
                        ),
                )
                .into_any_element(),
        );
    }

    let more_id = ElementId::Name(format!("{feed_id}-load-more").into());
    let state_entity = window.use_keyed_state(
        ElementId::NamedChild(Box::new(feed_id.clone()), "af-load-more-state".into()),
        cx,
        |_, _| LoadMoreState::default(),
    );
    let (pressed_at, last_size) = {
        let s = state_entity.read(cx);
        (s.pressed_at, s.last_size)
    };
    let squashing = !motion::reduced_motion() && motion::squash_running(pressed_at, motion::now());
    let focus_handle = focus::handle(window, cx, &more_id);
    let hover_bg = state_layer(c.text, c.surface_2, Interaction::Hover);
    let press_bg = state_layer(c.text, c.surface_2, Interaction::Press);

    let mut btn = div()
        .id(more_id.clone())
        .relative()
        .block_mouse_except_scroll()
        .h(px(28.0))
        .px(px(12.0))
        .rounded_full()
        .bg(c.surface_2)
        .border_1()
        .border_color(c.outline_soft)
        .hover(move |s| s.bg(hover_bg).border_color(c.outline))
        .active(move |s| s.bg(press_bg))
        .cursor_pointer()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .child(
            div()
                .font_family(ty.ui_family)
                .text_size(px(12.0))
                .line_height(px(16.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.text)
                .whitespace_nowrap()
                .child("Cargar más"),
        );

    let down_state = state_entity.clone();
    btn = btn.on_mouse_down(MouseButton::Left, move |_, window, cx| {
        if !motion::reduced_motion() {
            down_state.update(cx, |s, _| s.pressed_at = Some(motion::now()));
            window.refresh();
        }
    });

    if let Some(cb) = on_load_more {
        let click_state = state_entity.clone();
        btn = btn.on_click(move |ev, window, cx| {
            if !motion::reduced_motion() && matches!(ev, gpui::ClickEvent::Keyboard(_)) {
                click_state.update(cx, |s, _| s.pressed_at = Some(motion::now()));
                window.refresh();
            }
            cb(window, cx);
        });
    }

    if !squashing {
        let measure_state = state_entity;
        btn = btn.child(
            canvas(
                move |bounds, _, cx| {
                    measure_state.update(cx, |s, _| {
                        if s.last_size != Some(bounds.size) {
                            s.last_size = Some(bounds.size);
                        }
                    });
                },
                |_, (), _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        );
        if !motion::reduced_motion() && motion::squash_running(pressed_at, motion::now()) {
            motion::request_frame(window);
        }
    }

    let marked = layout_probe::mark(btn, BoxKind::Widget, "Cargar más", false);
    let wired = focus::wire(
        marked,
        Some(focus_handle),
        &more_id,
        14.0,
        theme.focus_ring(),
    );
    let body = if squashing && let Some(sz) = last_size {
        press_squash(wired, sz, pressed_at).into_any_element()
    } else {
        wired.into_any_element()
    };

    Some(
        div()
            .w_full()
            .flex()
            .flex_row()
            .justify_center()
            .child(body)
            .into_any_element(),
    )
}

impl RenderOnce for ActivityFeed {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = self.theme;
        let c = t.colors;
        let ty = t.typography;

        let pill_el = render_pending_pill(
            &self.id,
            &t,
            self.pending_count,
            self.on_reveal_new,
            window,
            cx,
        );

        if self.items.is_empty() {
            return layout_probe::mark(
                self.base
                    .id(self.id)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .children(pill_el)
                    .child(
                        div().w_full().rounded(px(12.0)).bg(c.surface_1).child(
                            EmptyState::new(&t, self.empty_label)
                                .icon(Icon::Bell)
                                .padding_y(20.0),
                        ),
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
                let (badge_bg, badge_fg) = match item.tone {
                    TimelineTone::Default => (c.surface_3, c.muted),
                    TimelineTone::Accent => (c.accent, c.on_accent),
                    TimelineTone::Success => (c.success, c.on_success),
                    TimelineTone::Warning => (c.warning, c.on_warning),
                    TimelineTone::Error => (
                        c.error,
                        Rgba {
                            r: 1.0,
                            g: 1.0,
                            b: 1.0,
                            a: 1.0,
                        },
                    ),
                };

                let item_state_entity = window.use_keyed_state(
                    ElementId::NamedChild(
                        Box::new(self.id.clone()),
                        format!("af-item-{}", item.id).into(),
                    ),
                    cx,
                    |_, _| LiveItemState::default(),
                );
                let (effective_entered_at, highlight_alpha) =
                    item_state_entity.update(cx, |s, _| {
                        let started = if let Some(at) = item.entered_at {
                            if s.last_entered_at != Some(at) {
                                s.last_entered_at = Some(at);
                                s.live_started = None;
                                s.highlight = Tween::new(1.0);
                                s.highlight.to_at(
                                    0.0,
                                    ACTIVITY_LIVE_HIGHLIGHT_DURATION,
                                    CSS_EASE_OUT,
                                    at,
                                );
                            }
                            Some(at)
                        } else if item.is_live {
                            if s.live_started.is_none() {
                                let t0 = motion::now();
                                s.live_started = Some(t0);
                                s.highlight = Tween::new(1.0);
                                s.highlight.to_at(
                                    0.0,
                                    ACTIVITY_LIVE_HIGHLIGHT_DURATION,
                                    CSS_EASE_OUT,
                                    t0,
                                );
                            }
                            s.live_started
                        } else {
                            s.last_entered_at = None;
                            s.live_started = None;
                            s.highlight.set(0.0);
                            None
                        };
                        let alpha = if motion::reduced_motion() {
                            0.0
                        } else {
                            s.highlight.tick(window).clamp(0.0, 1.0)
                        };
                        (started, alpha)
                    });

                let row_bg = if highlight_alpha > 0.0 {
                    let soft = t.selected_fill();
                    composite_over(
                        Rgba {
                            a: soft.a * highlight_alpha,
                            ..soft
                        },
                        c.surface_1,
                    )
                } else {
                    c.surface_1
                };

                let avatar_bg = actor_avatar_color(item.actor.as_ref(), &t);
                let avatar_fg = actor_avatar_ink(item.actor.as_ref(), &t);
                let initials = actor_initials(item.actor.as_ref());

                let avatar = div()
                    .relative()
                    .size(px(26.0))
                    .flex_none()
                    .child(
                        div()
                            .size(px(26.0))
                            .rounded_full()
                            .bg(avatar_bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .line_height(px(13.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(avatar_fg)
                                    .whitespace_nowrap()
                                    .child(initials),
                            ),
                    )
                    .child(
                        div()
                            .absolute()
                            .right(px(-2.0))
                            .bottom(px(-2.0))
                            .size(px(12.0))
                            .rounded_full()
                            .bg(badge_bg)
                            .border_1()
                            .border_color(row_bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(item.icon, 7.5, badge_fg)),
                    );

                let _ = tone_color;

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
                    .bg(row_bg)
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(10.0))
                    .child(avatar)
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

                let el = if let Some(item_at) =
                    effective_entered_at.filter(|_| !motion::reduced_motion())
                {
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

        let load_more_el = render_load_more(
            &self.id,
            &t,
            self.has_more,
            self.loading_more,
            self.on_load_more,
            window,
            cx,
        );

        layout_probe::mark(
            self.base
                .id(self.id)
                .font_family(ty.ui_family)
                .flex()
                .flex_col()
                .gap(px(14.0))
                .children(pill_el)
                .children(sections)
                .children(load_more_el),
            BoxKind::Region,
            "activity_feed",
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    use gpui::{Context, TestAppContext};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{click_id, open_window};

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

    #[test]
    fn actor_initials_and_avatar_color_are_deterministic() {
        assert_eq!(actor_initials("Ana Gómez"), "AG");
        assert_eq!(actor_initials("sara"), "S");
        assert_eq!(actor_initials("Luis Miguel Peña"), "LM");
        assert_eq!(actor_initials(""), "?");

        for theme in [Theme::dark(), Theme::light(), Theme::oled()] {
            let c1 = actor_avatar_color("Ana Gómez", &theme);
            let c2 = actor_avatar_color("Ana Gómez", &theme);
            let c3 = actor_avatar_color("Mateo Silva", &theme);
            assert_eq!(c1, c2);
            assert_ne!(c1, c3);
        }
    }

    #[test]
    fn live_highlight_fades_over_2400ms_and_skips_reduced_motion() {
        let _r = reduced_motion_override(false);
        let t0 = Instant::now();
        assert_eq!(activity_live_highlight_at(None, t0), 0.0);
        assert!((activity_live_highlight_at(Some(t0), t0) - 1.0).abs() < 1e-4);
        let mid = activity_live_highlight_at(Some(t0), t0 + Duration::from_millis(450));
        assert!(mid > 0.0 && mid < 1.0, "mid={mid}");
        assert_eq!(
            activity_live_highlight_at(Some(t0), t0 + ACTIVITY_LIVE_HIGHLIGHT_DURATION),
            0.0
        );

        let _r2 = reduced_motion_override(true);
        assert_eq!(activity_live_highlight_at(Some(t0), t0), 0.0);
    }

    struct FeedHarness {
        items: Vec<ActivityItem>,
        pending_count: usize,
        has_more: bool,
        loading_more: bool,
        revealed: Rc<Cell<u32>>,
        loaded: Rc<Cell<u32>>,
    }

    impl FeedHarness {
        fn new(items: Vec<ActivityItem>) -> Self {
            Self {
                items,
                pending_count: 0,
                has_more: false,
                loading_more: false,
                revealed: Rc::new(Cell::new(0)),
                loaded: Rc::new(Cell::new(0)),
            }
        }
    }

    impl gpui::Render for FeedHarness {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            let rev = self.revealed.clone();
            let more = self.loaded.clone();
            layout_probe::mark(
                div().size_full().p(px(12.0)).child(
                    ActivityFeed::new("af-test", &theme, self.items.clone())
                        .pending_count(self.pending_count)
                        .on_reveal_new(move |_, _| rev.set(rev.get() + 1))
                        .has_more(self.has_more)
                        .loading_more(self.loading_more)
                        .on_load_more(move |_, _| more.set(more.get() + 1)),
                ),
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
                .entered_at(Some(t0))
                .is_live(true),
            ActivityItem::new("2", "Mateo", "revisó")
                .target("PR #12")
                .day_group("Ayer")
                .timestamp("18:40"),
        ];
        let (_, vcx) = open_window(cx, move |_, _| FeedHarness::new(items));

        // 2.3 s is still within the 2.4 s live highlight fade (`activity-feed.css:152`).
        advance(Duration::from_millis(2300));
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "live highlight still fading at 2.3 s"
        );

        advance(Duration::from_millis(200));
        assert_idle(vcx);

        let frame = measure(vcx, 560.0, 320.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "layout issues: {bad:?}");
    }

    #[gpui::test]
    fn pending_pill_and_load_more_callbacks_settle_and_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let revealed = Rc::new(Cell::new(0));
        let loaded = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, {
            let revealed = revealed.clone();
            let loaded = loaded.clone();
            move |_, _| {
                let mut h = FeedHarness::new(vec![
                    ActivityItem::new("1", "Ana Gómez", "comentó en")
                        .target("Tarea 12")
                        .tone(TimelineTone::Accent)
                        .icon(Icon::Chat),
                ]);
                h.pending_count = 3;
                h.has_more = true;
                h.revealed = revealed;
                h.loaded = loaded;
                h
            }
        });

        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "pill Enter::Pop should animate");
        settle(vcx);
        assert_idle(vcx);

        click_id(vcx, "af-test-new-pill");
        click_id(vcx, "af-test-load-more");
        assert_eq!(revealed.get(), 1);
        assert_eq!(loaded.get(), 1);

        // Increment pending count to trigger RollingText roll, then settle.
        view.update(vcx, |h, cx| {
            h.pending_count = 12;
            cx.notify();
        });
        let roll_probe = FrameProbe::start();
        render_frame(vcx);
        assert!(roll_probe.requested() > 0, "counter change should roll");
        settle(vcx);
        assert_idle(vcx);

        let frame = measure(vcx, 560.0, 360.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "pill/load-more layout issues: {bad:?}");
    }

    #[gpui::test]
    fn reduced_motion_live_and_pill_are_immediately_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let t0 = motion::now();
        let (_, vcx) = open_window(cx, move |_, _| {
            let mut h = FeedHarness::new(vec![
                ActivityItem::new("1", "Sara", "publicó")
                    .is_live(true)
                    .entered_at(Some(t0)),
            ]);
            h.pending_count = 4;
            h.has_more = true;
            h
        });
        assert_idle(vcx);
    }

    #[gpui::test]
    fn empty_feed_is_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let (_, vcx) = open_window(cx, |_, _| FeedHarness::new(Vec::new()));
        assert_idle(vcx);
    }
}
