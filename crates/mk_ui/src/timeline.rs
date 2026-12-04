//! `Timeline`: chronological event list with a vertical connector line drawn via
//! [`DrawPath`](crate::motion::DrawPath) and staggered [`Enter::Rise`](crate::Enter::Rise) items.
//!
//! ```ignore
//! Timeline::new("deploy-log", &theme, items)
//!     .entered_at(Some(motion::now()))
//! ```

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui::{
    App, BorderStyle, Bounds, Div, ElementId, FontWeight, IntoElement, ParentElement, PathBuilder,
    Pixels, RenderOnce, SharedString, StyleRefinement, Styled, Window, canvas, div, point,
    prelude::*, px, quad, size, transparent_black,
};
use mk_icons::{Icon, icon};
use mk_theme::{Rgba, Theme};

use crate::color_math::composite_over;
use crate::layout_probe::{self, BoxKind};
use crate::motion::{self, CubicBezier, DrawPath, Enter, Stagger, enter_with};

/// Duration of the vertical rail draw-in: `800 ms` `ease::WIPE` (`timeline/engine.ts:230`).
pub const TIMELINE_DRAW_DURATION: Duration = Duration::from_millis(800);
/// Duration of the newly-added node pop: `scale 0 -> 1`, `400 ms` `ease::POP`
/// (`timeline/engine.ts:271`), after [`TIMELINE_POP_DELAY`].
pub const TIMELINE_POP_DURATION: Duration = Duration::from_millis(400);
/// Delay before a newly-added node pops (`120 ms`, `timeline/engine.ts:271`).
pub const TIMELINE_POP_DELAY: Duration = Duration::from_millis(120);
/// The events cascade in `60 ms` apart (`blurIn(.., { stagger: 0.06 })`, `timeline/engine.ts:231`).
const TIMELINE_ENTER_STAGGER: Stagger = Stagger::new(
    Duration::from_millis(500),
    Duration::from_millis(60),
    Duration::ZERO,
);
/// Duration of the soft `accent_soft` highlight flash behind a newly-added item (`700 ms`).
pub const TIMELINE_HIGHLIGHT_DURATION: Duration = Duration::from_millis(700);
/// Period of the breathing ring on `TimelineTone::Accent` nodes when `.pulse(true)` is enabled:
/// `mk-tl-breathe 2.2s ease-in-out infinite` (`timeline.css:80`).
const TIMELINE_PULSE_PERIOD_MS: f32 = 2200.0;
/// CSS `ease-in-out`, the curve of each half of the breath.
const CSS_EASE_IN_OUT: CubicBezier = CubicBezier::new(0.42, 0.0, 0.58, 1.0);

static PULSE_EPOCH: OnceLock<Instant> = OnceLock::new();

fn pulse_elapsed_ms(at: Instant) -> f32 {
    let epoch = *PULSE_EPOCH.get_or_init(|| at);
    at.saturating_duration_since(epoch).as_secs_f32() * 1000.0
}

/// `(spread_px, opacity)` of the breathing ring around an active `Accent` node, `elapsed_ms` into
/// the loop: `mk-tl-breathe` grows the accent ring from `4 px` (45 %) to `9 px` (0 %) at half
/// time and back, each half on `ease-in-out`, every `2.2 s` (`timeline.css:95-104`).
pub fn timeline_pulse_at(elapsed_ms: f32) -> (f32, f32) {
    let t = elapsed_ms.rem_euclid(TIMELINE_PULSE_PERIOD_MS) / TIMELINE_PULSE_PERIOD_MS;
    let half = if t < 0.5 { t * 2.0 } else { 2.0 - t * 2.0 };
    let e = CSS_EASE_IN_OUT.solve(half);
    (4.0 + 5.0 * e, 0.45 * (1.0 - e))
}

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
    motion::ease::WIPE.solve(linear).clamp(0.0, 1.0)
}

/// Index of the last completed (`Success`) or active (`Accent`) item that the accent rail reaches.
pub fn timeline_reached_index(items: &[TimelineItem]) -> Option<usize> {
    items
        .iter()
        .rposition(|item| matches!(item.tone, TimelineTone::Accent | TimelineTone::Success))
}

/// Scale factor of a newly-added timeline node: `0` for [`TIMELINE_POP_DELAY`], then `0 -> 1` on
/// `ease::POP` (overshoot included) in [`TIMELINE_POP_DURATION`] (`timeline/engine.ts:271`).
pub fn timeline_node_pop_scale_at(added_at: Option<Instant>, at: Instant) -> f32 {
    if motion::reduced_motion() {
        return 1.0;
    }
    let Some(start) = added_at else {
        return 1.0;
    };
    let p = motion::progress(start + TIMELINE_POP_DELAY, TIMELINE_POP_DURATION, at);
    if p >= 1.0 {
        return 1.0;
    }
    motion::ease::POP.solve(p).max(0.0)
}

/// Alpha (`0.0..=1.0`) of the `accent_soft` flash behind a newly-added timeline item (`700 ms`).
pub fn timeline_highlight_alpha_at(added_at: Option<Instant>, at: Instant) -> f32 {
    if motion::reduced_motion() {
        return 0.0;
    }
    let Some(start) = added_at else {
        return 0.0;
    };
    let p = motion::progress(start, TIMELINE_HIGHLIGHT_DURATION, at);
    if p >= 1.0 {
        return 0.0;
    }
    (1.0 - motion::ease::FLOW.solve(p)).clamp(0.0, 1.0)
}

/// One event entry in a [`Timeline`].
#[derive(Clone, Debug)]
pub struct TimelineItem {
    pub title: SharedString,
    pub description: Option<SharedString>,
    pub timestamp: Option<SharedString>,
    pub badge: Option<SharedString>,
    pub group: Option<SharedString>,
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
            group: None,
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

    /// Optional day/section group label (e.g. `"Hoy"`, `"Ayer"`) shown when `Timeline::grouped(true)`.
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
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
    added_at: Option<Instant>,
    added_index: Option<usize>,
    stagger: Stagger,
    compact: bool,
    grouped: bool,
    pulse: bool,
}

impl Timeline {
    pub fn new(id: impl Into<ElementId>, theme: &Theme, items: Vec<TimelineItem>) -> Self {
        Self {
            base: div().flex().flex_col().min_w_0(),
            id: id.into(),
            theme: *theme,
            items,
            entered_at: None,
            added_at: None,
            added_index: None,
            stagger: TIMELINE_ENTER_STAGGER,
            compact: false,
            grouped: false,
            pulse: false,
        }
    }

    pub fn entered_at(mut self, entered_at: Option<Instant>) -> Self {
        self.entered_at = entered_at;
        self
    }

    /// Triggers a `400 ms` `ease::POP` scale pop (`0 -> 1`, after `120 ms`) on the node at `index`
    /// plus a soft `accent_soft`
    /// highlight flash that fades cleanly to 0 frames.
    pub fn added_at(mut self, at: Option<Instant>, index: Option<usize>) -> Self {
        self.added_at = at;
        self.added_index = index;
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

    /// Renders day/section group headers from [`TimelineItem::group`] integrated over the rail.
    pub fn grouped(mut self, grouped: bool) -> Self {
        self.grouped = grouped;
        self
    }

    /// Opt-in subtle pulsing outer halo on active [`TimelineTone::Accent`] nodes (default `false`
    /// so resting timelines ask for 0 animation frames).
    pub fn pulse(mut self, pulse: bool) -> Self {
        self.pulse = pulse;
        self
    }
}

impl Styled for Timeline {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

const LINE_POINTS: [[f32; 2]; 2] = [[0.5, 0.0], [0.5, 100.0]];

fn paint_vertical_segment(
    window: &mut Window,
    x: f32,
    y_start: f32,
    y_end: f32,
    width: f32,
    color: Rgba,
) {
    if y_end <= y_start + 0.5 {
        return;
    }
    let mut builder = PathBuilder::stroke(px(width));
    builder.move_to(point(px(x), px(y_start)));
    builder.line_to(point(px(x), px(y_end)));
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn render_node(
    item: &TimelineItem,
    theme: &Theme,
    node_size: f32,
    compact: bool,
    pulse: bool,
    pop_scale: f32,
    at: Instant,
) -> gpui::AnyElement {
    let c = theme.colors;
    let tone_color = item.tone.color(theme);

    match item.tone {
        TimelineTone::Default => {
            if let Some(ic) = item.icon.filter(|_| !compact) {
                let sz = node_size * pop_scale;
                div()
                    .size(px(sz))
                    .rounded_full()
                    .bg(c.bg)
                    .border_1()
                    .border_color(c.outline)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(ic, (12.0 * pop_scale).max(6.0), c.muted))
                    .into_any_element()
            } else {
                // Hollow node with dotted/dashed ring in `outline`.
                let ring_d = (if compact { 9.0 } else { 11.0 }) * pop_scale;
                let bg = c.bg;
                let outline = c.outline;
                div()
                    .size(px(ring_d))
                    .flex_none()
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, (), window, _| {
                                let centre = bounds.center();
                                let r = f32::from(bounds.size.width.min(bounds.size.height)) * 0.5;
                                window.paint_quad(quad(
                                    Bounds::centered_at(centre, size(px(r * 2.0), px(r * 2.0))),
                                    px(r),
                                    bg,
                                    px(0.0),
                                    transparent_black(),
                                    BorderStyle::default(),
                                ));
                                let dash_count = 8;
                                let dash_d = if compact { 1.8 } else { 2.0 };
                                let ring_r = (r - dash_d * 0.5).max(1.0);
                                for step in 0..dash_count {
                                    let angle =
                                        (step as f32 / dash_count as f32) * std::f32::consts::TAU;
                                    let dx = angle.cos() * ring_r;
                                    let dy = angle.sin() * ring_r;
                                    window.paint_quad(quad(
                                        Bounds::centered_at(
                                            point(centre.x + px(dx), centre.y + px(dy)),
                                            size(px(dash_d), px(dash_d)),
                                        ),
                                        px(dash_d * 0.5),
                                        outline,
                                        px(0.0),
                                        transparent_black(),
                                        BorderStyle::default(),
                                    ));
                                }
                            },
                        )
                        .size_full(),
                    )
                    .into_any_element()
            }
        }
        TimelineTone::Accent => {
            let dot_d = if item.icon.is_some() && !compact {
                node_size
            } else if compact {
                9.0
            } else {
                12.0
            } * pop_scale;
            let animate_pulse = pulse && !motion::reduced_motion();
            let halo_color = Rgba {
                a: c.accent.a * 0.22,
                ..c.accent
            };
            let core = if let Some(ic) = item.icon.filter(|_| !compact) {
                div()
                    .size(px(dot_d))
                    .rounded_full()
                    .bg(c.accent)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(ic, (12.0 * pop_scale).max(6.0), c.on_accent))
                    .into_any_element()
            } else {
                div()
                    .size(px(dot_d))
                    .rounded_full()
                    .bg(c.accent)
                    .border_2()
                    .border_color(c.bg)
                    .into_any_element()
            };

            div()
                .relative()
                .size(px(node_size))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            let centre = bounds.center();
                            let static_d = (dot_d + 6.0).min(node_size + 4.0);
                            if animate_pulse {
                                let (spread, alpha) = timeline_pulse_at(pulse_elapsed_ms(at));
                                let pulse_d = dot_d + 2.0 * spread;
                                let pulse_col = Rgba {
                                    a: c.accent.a * alpha,
                                    ..c.accent
                                };
                                window.paint_quad(quad(
                                    Bounds::centered_at(centre, size(px(pulse_d), px(pulse_d))),
                                    px(pulse_d * 0.5),
                                    pulse_col,
                                    px(0.0),
                                    transparent_black(),
                                    BorderStyle::default(),
                                ));
                                motion::request_frame(window);
                            }
                            // The static halo sits over the breathing ring (`timeline.css:98`).
                            window.paint_quad(quad(
                                Bounds::centered_at(centre, size(px(static_d), px(static_d))),
                                px(static_d * 0.5),
                                halo_color,
                                px(0.0),
                                transparent_black(),
                                BorderStyle::default(),
                            ));
                        },
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
                .child(core)
                .into_any_element()
        }
        TimelineTone::Success => {
            if compact {
                let dot_sz = 9.0 * pop_scale;
                div()
                    .size(px(dot_sz))
                    .rounded_full()
                    .bg(c.success)
                    .border_2()
                    .border_color(c.bg)
                    .into_any_element()
            } else {
                let ic = item.icon.unwrap_or(Icon::Check);
                let sz = node_size * pop_scale;
                div()
                    .size(px(sz))
                    .rounded_full()
                    .bg(c.success)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(ic, (12.0 * pop_scale).max(6.0), c.on_success))
                    .into_any_element()
            }
        }
        TimelineTone::Warning => {
            if let Some(ic) = item.icon.filter(|_| !compact) {
                let sz = node_size * pop_scale;
                div()
                    .size(px(sz))
                    .rounded_full()
                    .bg(c.warning)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(ic, (12.0 * pop_scale).max(6.0), c.on_warning))
                    .into_any_element()
            } else {
                let dot_sz = (if compact { 8.0 } else { 10.0 }) * pop_scale;
                div()
                    .size(px(dot_sz))
                    .rounded_full()
                    .bg(tone_color)
                    .border_2()
                    .border_color(c.bg)
                    .into_any_element()
            }
        }
        TimelineTone::Error => {
            let dot_d = if item.icon.is_some() && !compact {
                node_size
            } else if compact {
                9.0
            } else {
                12.0
            } * pop_scale;
            let ring_d = (dot_d + 6.0).min(node_size + 4.0);
            let ring_color = Rgba {
                a: c.error.a * 0.22,
                ..c.error
            };
            let core = if let Some(ic) = item.icon.filter(|_| !compact) {
                div()
                    .size(px(dot_d))
                    .rounded_full()
                    .bg(c.error)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(
                        ic,
                        (12.0 * pop_scale).max(6.0),
                        Rgba {
                            r: 1.0,
                            g: 1.0,
                            b: 1.0,
                            a: 1.0,
                        },
                    ))
                    .into_any_element()
            } else {
                div()
                    .size(px(dot_d))
                    .rounded_full()
                    .bg(c.error)
                    .border_2()
                    .border_color(c.bg)
                    .into_any_element()
            };

            div()
                .relative()
                .size(px(node_size))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .size(px(ring_d))
                        .rounded_full()
                        .bg(ring_color)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(core),
                )
                .into_any_element()
        }
    }
}

impl RenderOnce for Timeline {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let t = self.theme;
        let c = t.colors;
        let ty = t.typography;
        let at = motion::now();
        let node_size = if self.compact { 12.0 } else { 24.0 };
        let rail_w = 24.0_f32;
        let item_gap = if self.compact { 10.0 } else { 14.0 };
        let item_count = self.items.len();
        let show_line = item_count > 1;
        let reached_ix = timeline_reached_index(&self.items);

        let draw_path = DrawPath::new(1.0, 100.0, c.outline_soft)
            .polyline(&LINE_POINTS[..])
            .width(px(1.5))
            .round_caps(false)
            .animate(self.entered_at, TIMELINE_DRAW_DURATION, motion::ease::WIPE);
        let line_progress = timeline_line_progress_at(self.entered_at, at);
        let line_running = draw_path.is_running_at(at);
        let _visible_points = draw_path.visible(line_progress);

        let dot_centers: Rc<RefCell<Vec<Option<Bounds<Pixels>>>>> =
            Rc::new(RefCell::new(vec![None; item_count]));

        let line_el = show_line.then(|| {
            let centers = dot_centers.clone();
            let pending_color = c.outline_soft;
            let accent_color = c.accent;
            let entered_at = self.entered_at;
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .w(px(rail_w))
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            let now_ts = motion::now();
                            let p = timeline_line_progress_at(entered_at, now_ts);
                            if line_running
                                || (entered_at.is_some() && !motion::reduced_motion() && p < 1.0)
                            {
                                motion::request_frame(window);
                            }
                            let borrowed = centers.borrow();
                            let Some(first) = borrowed.first().and_then(|b| *b) else {
                                return;
                            };
                            let Some(last) = borrowed.last().and_then(|b| *b) else {
                                return;
                            };
                            let x = f32::from(bounds.origin.x) + rail_w * 0.5;
                            let y_first = f32::from(first.center().y);
                            let y_last = f32::from(last.center().y);
                            if y_last <= y_first {
                                return;
                            }
                            let y_tip = y_first + (y_last - y_first) * p;
                            let y_reached = reached_ix
                                .filter(|&ix| ix > 0)
                                .and_then(|ix| borrowed.get(ix).and_then(|b| *b))
                                .map(|b| f32::from(b.center().y))
                                .unwrap_or(y_first);

                            let accent_end = y_tip.min(y_reached);
                            if accent_end > y_first {
                                paint_vertical_segment(
                                    window,
                                    x,
                                    y_first,
                                    accent_end,
                                    2.0,
                                    accent_color,
                                );
                            }
                            let pending_start = accent_end.max(y_first);
                            if y_tip > pending_start {
                                paint_vertical_segment(
                                    window,
                                    x,
                                    pending_start,
                                    y_tip,
                                    1.5,
                                    pending_color,
                                );
                            }
                        },
                    )
                    .size_full(),
                )
        });

        let mut children = Vec::new();
        let mut last_group: Option<SharedString> = None;
        let mut stagger_ix = 0usize;

        for (ix, item) in self.items.into_iter().enumerate() {
            if self.grouped
                && let Some(group) = item.group.clone()
                && last_group.as_ref() != Some(&group)
            {
                last_group = Some(group.clone());
                let header = div().w_full().flex().flex_row().items_center().child(
                    div()
                        .px(px(10.0))
                        .py(px(3.0))
                        .rounded_full()
                        .bg(c.surface_2)
                        .border_1()
                        .border_color(c.outline_soft)
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .child(group),
                );
                let header_el = if self.entered_at.is_some() && !motion::reduced_motion() {
                    enter_with(
                        header,
                        Enter::Rise,
                        None,
                        stagger_ix,
                        self.stagger,
                        self.entered_at,
                    )
                    .into_any_element()
                } else {
                    header.into_any_element()
                };
                stagger_ix += 1;
                children.push(header_el);
            }

            let is_added = self.added_at.is_some() && self.added_index == Some(ix);
            let item_added_at = if is_added { self.added_at } else { None };
            let pop_scale = timeline_node_pop_scale_at(item_added_at, at);
            let flash_alpha = timeline_highlight_alpha_at(item_added_at, at);
            if let Some(added_at) = item_added_at
                && !motion::reduced_motion()
                && (motion::progress(added_at, TIMELINE_POP_DELAY + TIMELINE_POP_DURATION, at)
                    < 1.0
                    || flash_alpha > 0.0)
            {
                motion::request_frame(window);
            }

            let node_dot = render_node(
                &item,
                &t,
                node_size,
                self.compact,
                self.pulse,
                pop_scale,
                at,
            );
            let centers = dot_centers.clone();
            let dot_slot = div()
                .relative()
                .w(px(rail_w))
                .h(px(node_size))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    canvas(
                        move |bounds, _, _| {
                            centers.borrow_mut()[ix] = Some(bounds);
                        },
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
                .child(node_dot);

            let flash_bg = (flash_alpha > 0.0).then(|| {
                let soft = t.selected_fill();
                let overlay = Rgba {
                    a: soft.a * flash_alpha,
                    ..soft
                };
                composite_over(overlay, c.bg)
            });

            let row = div()
                .w_full()
                .rounded(px(8.0))
                .when_some(flash_bg, |d, bg| d.bg(bg))
                .py(px(2.0))
                .pr(px(6.0))
                .flex()
                .flex_row()
                .items_start()
                .gap(px(12.0))
                .child(dot_slot)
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

            let row_el = if self.entered_at.is_some() && !motion::reduced_motion() {
                enter_with(
                    row,
                    Enter::Rise,
                    None,
                    stagger_ix,
                    self.stagger,
                    self.entered_at,
                )
                .into_any_element()
            } else if item_added_at.is_some() && !motion::reduced_motion() {
                enter_with(row, Enter::Rise, None, 0, self.stagger, item_added_at)
                    .into_any_element()
            } else {
                row.into_any_element()
            };
            stagger_ix += 1;
            children.push(row_el);
        }

        layout_probe::mark(
            self.base
                .id(self.id)
                .relative()
                .font_family(ty.ui_family)
                .flex()
                .flex_col()
                .gap(px(item_gap))
                .children(line_el)
                .children(children),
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
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::open_window;

    #[test]
    fn timeline_line_progress_tracks_800ms_wipe_and_reduced_motion() {
        let _r = reduced_motion_override(false);
        let t0 = Instant::now();
        assert_eq!(timeline_line_progress_at(None, t0), 1.0);
        assert_eq!(timeline_line_progress_at(Some(t0), t0), 0.0);
        let mid = timeline_line_progress_at(Some(t0), t0 + Duration::from_millis(400));
        assert!(mid > 0.0 && mid < 1.0, "mid={mid}");
        assert!((mid - motion::ease::WIPE.solve(0.5)).abs() < 1e-5);
        assert_eq!(TIMELINE_DRAW_DURATION.as_millis(), 800);
        assert_eq!(
            timeline_line_progress_at(Some(t0), t0 + TIMELINE_DRAW_DURATION),
            1.0
        );

        let _r2 = reduced_motion_override(true);
        assert_eq!(timeline_line_progress_at(Some(t0), t0), 1.0);
    }

    #[test]
    fn breathing_ring_grows_4_to_9px_and_back_every_2_2s() {
        assert_eq!(timeline_pulse_at(0.0), (4.0, 0.45));
        let (spread, alpha) = timeline_pulse_at(1100.0);
        assert!((spread - 9.0).abs() < 1e-3 && alpha.abs() < 1e-3);
        let (a, _) = timeline_pulse_at(550.0);
        let (b, _) = timeline_pulse_at(1650.0);
        assert!((a - b).abs() < 1e-3, "symmetric breath");
        assert_eq!(timeline_pulse_at(2200.0), timeline_pulse_at(0.0));
    }

    #[test]
    fn timeline_reached_index_tracks_last_done_or_current() {
        let items = vec![
            TimelineItem::new("A").tone(TimelineTone::Success),
            TimelineItem::new("B").tone(TimelineTone::Accent),
            TimelineItem::new("C").tone(TimelineTone::Default),
            TimelineItem::new("D").tone(TimelineTone::Error),
        ];
        assert_eq!(timeline_reached_index(&items), Some(1));

        let pending_only = vec![
            TimelineItem::new("A").tone(TimelineTone::Default),
            TimelineItem::new("B").tone(TimelineTone::Warning),
        ];
        assert_eq!(timeline_reached_index(&pending_only), None);
    }

    #[test]
    fn timeline_node_pop_and_highlight_curves() {
        let _r = reduced_motion_override(false);
        let t0 = Instant::now();
        assert_eq!(timeline_node_pop_scale_at(None, t0), 1.0);
        // Nothing for 120 ms, then 0 -> 1 in 400 ms on POP.
        assert_eq!(timeline_node_pop_scale_at(Some(t0), t0), 0.0);
        assert_eq!(
            timeline_node_pop_scale_at(Some(t0), t0 + Duration::from_millis(100)),
            0.0
        );
        let peak = (120..=520)
            .step_by(10)
            .map(|ms| timeline_node_pop_scale_at(Some(t0), t0 + Duration::from_millis(ms)))
            .fold(0.0_f32, f32::max);
        assert!(peak > 1.0, "POP curve must overshoot 1.0, peak={peak}");
        assert_eq!(
            timeline_node_pop_scale_at(Some(t0), t0 + TIMELINE_POP_DELAY + TIMELINE_POP_DURATION),
            1.0
        );

        assert_eq!(timeline_highlight_alpha_at(None, t0), 0.0);
        assert!((timeline_highlight_alpha_at(Some(t0), t0) - 1.0).abs() < 1e-4);
        let mid_alpha = timeline_highlight_alpha_at(Some(t0), t0 + Duration::from_millis(350));
        assert!(mid_alpha > 0.0 && mid_alpha < 1.0);
        assert_eq!(
            timeline_highlight_alpha_at(Some(t0), t0 + TIMELINE_HIGHLIGHT_DURATION),
            0.0
        );

        let _r2 = reduced_motion_override(true);
        assert_eq!(timeline_node_pop_scale_at(Some(t0), t0), 1.0);
        assert_eq!(timeline_highlight_alpha_at(Some(t0), t0), 0.0);
    }

    struct TimelineHarness {
        entered_at: Option<Instant>,
        added_at: Option<Instant>,
        added_index: Option<usize>,
        compact: bool,
        grouped: bool,
        pulse: bool,
    }

    impl gpui::Render for TimelineHarness {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            let items = vec![
                TimelineItem::new("Compilación iniciada")
                    .group("Hoy")
                    .icon(Icon::Check)
                    .tone(TimelineTone::Success)
                    .timestamp("10:21"),
                TimelineItem::new("Pruebas en curso")
                    .group("Hoy")
                    .icon(Icon::Play)
                    .tone(TimelineTone::Accent)
                    .badge("42/42")
                    .description("Todos los tests del workspace en ejecución."),
                TimelineItem::new("Despliegue pendiente")
                    .group("Ayer")
                    .tone(TimelineTone::Default)
                    .timestamp("10:24"),
                TimelineItem::new("Error de caché")
                    .group("Ayer")
                    .tone(TimelineTone::Error)
                    .timestamp("10:28"),
            ];
            layout_probe::mark(
                div().size_full().p(px(16.0)).child(
                    Timeline::new("tl-test", &theme, items)
                        .entered_at(self.entered_at)
                        .added_at(self.added_at, self.added_index)
                        .compact(self.compact)
                        .grouped(self.grouped)
                        .pulse(self.pulse),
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
            added_at: None,
            added_index: None,
            compact: false,
            grouped: false,
            pulse: false,
        });

        advance(Duration::from_millis(1200));
        assert_idle(vcx);

        let frame = measure(vcx, 560.0, 360.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "layout issues: {bad:?}");
    }

    #[gpui::test]
    fn timeline_grouped_and_added_pop_settle_and_pass_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let t0 = motion::now();
        let (view, vcx) = open_window(cx, |_, _| TimelineHarness {
            entered_at: None,
            added_at: None,
            added_index: None,
            compact: false,
            grouped: true,
            pulse: false,
        });
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.added_at = Some(t0);
            h.added_index = Some(0);
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "added_at pop must request frames");

        settle(vcx);
        assert_idle(vcx);

        let frame = measure(vcx, 560.0, 420.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &["root"], &mut bad);
        assert!(bad.is_empty(), "grouped layout issues: {bad:?}");
    }

    #[gpui::test]
    fn timeline_pulse_only_animates_when_opted_in_and_not_reduced(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_, vcx_pulse) = open_window(cx, |_, _| TimelineHarness {
            entered_at: None,
            added_at: None,
            added_index: None,
            compact: false,
            grouped: false,
            pulse: true,
        });
        let probe = FrameProbe::start();
        render_frame(vcx_pulse);
        assert!(probe.requested() > 0, "opt-in pulse must request frames");

        let _r2 = reduced_motion_override(true);
        let (_, vcx_reduced) = open_window(cx, |_, _| TimelineHarness {
            entered_at: None,
            added_at: None,
            added_index: None,
            compact: false,
            grouped: false,
            pulse: true,
        });
        assert_idle(vcx_reduced);
    }

    #[gpui::test]
    fn timeline_reduced_motion_is_immediately_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let t0 = motion::now();
        let (_, vcx) = open_window(cx, move |_, _| TimelineHarness {
            entered_at: Some(t0),
            added_at: Some(t0),
            added_index: Some(0),
            compact: true,
            grouped: true,
            pulse: true,
        });
        assert_idle(vcx);
    }
}
