//! `RangeCalendar`: pick a date range in two clicks, over one or two months.
//!
//! Ported from the web kit's `components/range-calendar` (`engine.ts`, `range-calendar.css`,
//! `README.md`). The first click (or `Enter`) fixes an anchor that pops; while choosing the end,
//! pointing previews the range as a lighter dashed band. The second click closes the range in
//! either direction and its band wipes in from the anchor (`EASE.wipe`, 12 ms between days, the
//! run capped at 350 ms of spread) while the end day pops.
//!
//! Days outside `min` / `max` or in `unavailable` are dimmed and cannot be picked; a range may not
//! cross one (the clicked day becomes the new anchor instead), and clicking such a day shakes it.
//! Changing month slides the grids exactly like [`Calendar`](crate::Calendar).
//!
//! # Keyboard
//!
//! One tab stop with a roving day: `←` / `→` a day, `↑` / `↓` a week, `Home` / `End` the week's
//! ends, `PageUp` / `PageDown` a month (`Shift`: a year), `Enter` / `Space` pick.
//!
//! ```ignore
//! let range = cx.new(|cx| {
//!     RangeCalendar::new("stay", theme, cx)
//!         .visible_months(2)
//!         .first_day(1)
//!         .unavailable([Date::from_ymd(2026, 12, 24), Date::from_ymd(2026, 12, 25)])
//! });
//! cx.subscribe(&range, |this, _, ev: &RangeCalendarEvent, cx| match ev {
//!     RangeCalendarEvent::Changed(range) => this.book(*range, cx),
//! });
//! ```

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, ElementId, EventEmitter, FocusHandle, Focusable, IntoElement,
    KeyDownEvent, MouseButton, Render, Rgba, SharedString, Window, div, prelude::*, px,
};
use mk_theme::{Theme, tokens};

use crate::dates::{
    Date, DateRange, DayRules, NameWidth, add_days, add_months, capitalize, clamp_first_day,
    is_pickable, month_name, month_weeks, pick_day, same_day, same_month, start_of_month,
    start_of_week, today_utc, weekday_names,
};
use crate::focus;
use crate::motion::{self, ease};

/// Day side of the web `--mk-range-day` (`2.5rem` = 40 px).
pub const RANGE_DAY: f32 = 40.0;
/// Gap between week rows (`row-gap: 2px`).
pub const RANGE_ROW_GAP: f32 = 2.0;
/// Gap between the months (`1.25rem`).
pub const MONTH_GAP: f32 = 20.0;
/// Band draw duration per day (`BAND.day = 0.22`, `range-calendar/engine.ts:54`).
pub const BAND_DAY: Duration = Duration::from_millis(220);
/// Band stagger ceiling (`BAND.gap = 0.012`, `:55`).
pub const BAND_GAP: Duration = Duration::from_millis(12);
/// Stagger spread cap (`BAND.spread = 0.35`, `:56`).
pub const BAND_SPREAD: Duration = Duration::from_millis(350);
/// Pop of the clicked day (`0.6 -> 1`, `0.3s`, `POP`, `:227`).
pub const POP_DURATION: Duration = Duration::from_millis(300);
/// Start scale of the popped day.
pub const POP_SCALE: f32 = 0.6;
/// Distance of the invalid click shake (`shake(button, 3)`, `:265`).
pub const SHAKE_AMPLITUDE: f32 = 3.0;
/// Same slide as the [`Calendar`](crate::Calendar): out 30 px in 120 ms, in from the other side
/// in 250 ms after 100 ms.
pub const SLIDE_DISTANCE: f32 = 30.0;
pub const SLIDE_OUT: Duration = Duration::from_millis(120);
pub const SLIDE_GAP: Duration = Duration::from_millis(100);
pub const SLIDE_IN: Duration = Duration::from_millis(250);
pub const SLIDE_TOTAL: Duration = Duration::from_millis(350);

/// One click (`single`, used by the date-time picker) or two (`range`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RangeSelection {
    #[default]
    Range,
    Single,
}

/// What a [`RangeCalendar`] reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeCalendarEvent {
    Changed(DateRange),
    /// The anchor of a two-click pick changed (no complete range yet).
    Anchored(Date),
    /// A day that cannot be picked was clicked.
    Rejected(Date),
}

/// Stagger between bands for a run of `days`: [`BAND_GAP`], tightened so the spread stays within
/// [`BAND_SPREAD`] (`bandGap`, `range-calendar/engine.ts:57`).
pub fn band_gap(days: usize) -> Duration {
    let spread = BAND_SPREAD.as_secs_f32() / days.max(1) as f32;
    BAND_GAP.min(Duration::from_secs_f32(spread))
}

/// How long a finished range of `days` takes to settle (band plus the end-day pop), as in the web
/// `bandDuration`.
pub fn band_duration(days: usize) -> Duration {
    let draw = BAND_DAY + band_gap(days) * days.saturating_sub(1) as u32;
    draw.max(POP_DURATION)
}

struct RangeSlide {
    from: Date,
    dir: i8,
    at: Instant,
}

struct Wipe {
    at: Instant,
    forward: bool,
}

struct Pop {
    day: Date,
    at: Instant,
}

struct Shake {
    day: Date,
    at: Instant,
}

/// The range-calendar entity. See the [module docs](crate::range_calendar).
pub struct RangeCalendar {
    id: SharedString,
    theme: Theme,
    locale: SharedString,
    first_day: u8,
    count: usize,
    month: Date,
    range: Option<DateRange>,
    anchor: Option<Date>,
    hover: Option<Date>,
    today: Date,
    min: Option<Date>,
    max: Option<Date>,
    unavailable: Vec<Date>,
    selection: RangeSelection,
    focus_day: Date,
    disabled: bool,
    focus: FocusHandle,
    slide: Option<RangeSlide>,
    wipe: Option<Wipe>,
    pop: Option<Pop>,
    shake: Option<Shake>,
}

impl EventEmitter<RangeCalendarEvent> for RangeCalendar {}

impl Focusable for RangeCalendar {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

fn days_from(start: Date, end: Date) -> usize {
    let (mut from, to) = if start <= end {
        (start, end)
    } else {
        (end, start)
    };
    let mut n = 0;
    while from < to {
        from = from.add_days(1);
        n += 1;
    }
    n
}

impl RangeCalendar {
    pub fn new(id: impl Into<SharedString>, theme: Theme, cx: &mut Context<Self>) -> Self {
        let today = today_utc();
        Self {
            id: id.into(),
            theme,
            locale: SharedString::new_static("es"),
            first_day: 1,
            count: 1,
            month: start_of_month(today),
            range: None,
            anchor: None,
            hover: None,
            today,
            min: None,
            max: None,
            unavailable: Vec::new(),
            selection: RangeSelection::Range,
            focus_day: today,
            disabled: false,
            focus: cx.focus_handle().tab_stop(true),
            slide: None,
            wipe: None,
            pop: None,
            shake: None,
        }
    }

    // ----- builders ------------------------------------------------------------------------

    pub fn value(mut self, range: Option<DateRange>) -> Self {
        if let Some(range) = range {
            let range = range.ordered();
            self.range = Some(range);
            self.month = start_of_month(range.start);
            self.focus_day = range.start;
        }
        self
    }

    /// First visible month (defaults to the value's start or today).
    pub fn with_month(mut self, month: Date) -> Self {
        self.month = start_of_month(month);
        self.focus_day = month;
        self
    }

    /// One or two months (`visibleMonths`); anything else becomes one.
    pub fn visible_months(mut self, months: usize) -> Self {
        self.count = if months >= 2 { 2 } else { 1 };
        self
    }

    pub fn first_day(mut self, first_day: u8) -> Self {
        self.first_day = clamp_first_day(i32::from(first_day));
        self
    }

    pub fn locale(mut self, locale: impl Into<SharedString>) -> Self {
        self.locale = locale.into();
        self
    }

    pub fn min(mut self, min: Option<Date>) -> Self {
        self.min = min;
        self
    }

    pub fn max(mut self, max: Option<Date>) -> Self {
        self.max = max;
        self
    }

    pub fn unavailable(mut self, days: impl IntoIterator<Item = Date>) -> Self {
        self.unavailable = days.into_iter().collect();
        self
    }

    pub fn selection(mut self, selection: RangeSelection) -> Self {
        self.selection = selection;
        self
    }

    pub fn with_today(mut self, today: Date) -> Self {
        let was_default = self.month == start_of_month(self.today);
        self.today = today;
        if was_default {
            self.month = start_of_month(today);
            self.focus_day = today;
        }
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        if self.theme != theme {
            self.theme = theme;
            cx.notify();
        }
    }

    // ----- state ---------------------------------------------------------------------------

    pub fn value_range(&self) -> Option<DateRange> {
        self.range
    }

    pub fn month(&self) -> Date {
        self.month
    }

    pub fn anchor(&self) -> Option<Date> {
        self.anchor
    }

    pub fn is_pickable_day(&self, day: Date) -> bool {
        let blocked = |day: Date| self.unavailable.contains(&day);
        is_pickable(
            day,
            &DayRules {
                min: self.min,
                max: self.max,
                is_unavailable: Some(&blocked),
            },
        )
    }

    fn last_visible(&self) -> Date {
        start_of_month(add_months(self.month, self.count as i32)).add_days(-1)
    }

    fn visible(&self, day: Date) -> bool {
        day >= self.month && day <= self.last_visible()
    }

    pub fn set_value(&mut self, range: Option<DateRange>, animate: bool, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        let ordered = range.map(DateRange::ordered);
        self.range = ordered;
        self.anchor = None;
        self.hover = None;
        self.pop = None;
        if let Some(range) = ordered {
            self.focus_day = range.start;
            if !self.visible(range.start) {
                let dir = if range.start < self.month { -1 } else { 1 };
                self.begin_slide(range.start, dir);
            }
            if animate && !motion::reduced_motion() {
                self.wipe = Some(Wipe {
                    at: motion::now()
                        + if self.slide.is_some() {
                            SLIDE_TOTAL
                        } else {
                            Duration::ZERO
                        },
                    forward: true,
                });
            }
        }
        cx.notify();
    }

    pub fn next(&mut self, cx: &mut Context<Self>) {
        self.step(1, cx);
    }

    pub fn prev(&mut self, cx: &mut Context<Self>) {
        self.step(-1, cx);
    }

    /// Move the focus to `day`, changing month (with or without the slide) when needed.
    pub fn focus_day(&mut self, day: Date, animate: bool, cx: &mut Context<Self>) {
        self.focus_day = day;
        if self.anchor.is_some() {
            self.hover = Some(day);
        }
        if self.visible(day) {
            cx.notify();
            return;
        }
        let dir = if day < self.month { -1 } else { 1 };
        if animate {
            self.begin_slide(day, dir);
        } else {
            self.month = start_of_month(day);
            self.slide = None;
        }
        cx.notify();
    }

    fn begin_slide(&mut self, day: Date, dir: i8) {
        if motion::reduced_motion() {
            self.slide = None;
        } else {
            self.slide = Some(RangeSlide {
                from: self.month,
                dir,
                at: motion::now(),
            });
        }
        // Keep the focused day in the visible months; the first month shows it when it is the
        // range's start and both months otherwise.
        self.month = if dir < 0 {
            start_of_month(day)
        } else {
            start_of_month(add_months(day, -((self.count as i32) - 1)))
        };
    }

    fn step(&mut self, direction: i8, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        self.focus_day = add_months(self.focus_day, direction as i32);
        self.begin_slide(add_months(self.month, direction as i32), direction);
        cx.notify();
    }

    fn emit(&self, range: DateRange, cx: &mut Context<Self>) {
        cx.emit(RangeCalendarEvent::Changed(range));
    }

    fn pick(&mut self, day: Date, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        self.focus_day = day;
        if !self.is_pickable_day(day) {
            if !motion::reduced_motion() {
                self.shake = Some(Shake {
                    day,
                    at: motion::now(),
                });
            }
            cx.emit(RangeCalendarEvent::Rejected(day));
            cx.notify();
            return;
        }
        if self.selection == RangeSelection::Single {
            let range = DateRange {
                start: day,
                end: day,
            };
            self.range = Some(range);
            self.anchor = None;
            self.hover = None;
            self.pop = Some(Pop {
                day,
                at: motion::now(),
            });
            self.emit(range, cx);
            cx.notify();
            return;
        }
        let was_anchor = self.anchor;
        let blocked = |day: Date| self.unavailable.contains(&day);
        let rules = DayRules {
            min: self.min,
            max: self.max,
            is_unavailable: Some(&blocked),
        };
        let (anchor, range) = pick_day(was_anchor, day, &rules);
        self.anchor = anchor;
        self.hover = anchor;
        if let Some(anchor) = anchor {
            if !motion::reduced_motion() {
                self.pop = Some(Pop {
                    day: anchor,
                    at: motion::now(),
                });
            }
            cx.emit(RangeCalendarEvent::Anchored(anchor));
            cx.notify();
            return;
        }
        if let Some(range) = range {
            self.range = Some(range);
            self.anchor = None;
            self.hover = None;
            let forward = was_anchor.is_none_or(|anchor| anchor <= day);
            if !motion::reduced_motion() {
                self.wipe = Some(Wipe {
                    at: motion::now(),
                    forward,
                });
                self.pop = Some(Pop {
                    day,
                    at: motion::now(),
                });
            }
            self.emit(range, cx);
            cx.notify();
        }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        let key = ev.keystroke.key.as_str();
        if ev.keystroke.modifiers.control
            || ev.keystroke.modifiers.alt
            || ev.keystroke.modifiers.platform
        {
            return;
        }
        let day = self.focus_day;
        let shift = ev.keystroke.modifiers.shift;
        let to = match key {
            "left" => day.add_days(-1),
            "right" => day.add_days(1),
            "up" => day.add_days(-7),
            "down" => day.add_days(7),
            "home" => start_of_week(day, self.first_day),
            "end" => add_days(start_of_week(day, self.first_day), 6),
            "pageup" => add_months(day, if shift { -12 } else { -1 }),
            "pagedown" => add_months(day, if shift { 12 } else { 1 }),
            "enter" | "space" => {
                self.pick(day, cx);
                return;
            }
            _ => return,
        };
        let page = key.starts_with("page");
        if !page && self.visible(to) {
            self.focus_day(to, false, cx);
        } else {
            self.focus_day(to, true, cx);
        }
    }

    fn title(&self) -> String {
        let left = month_name(self.month.month(), self.locale.as_ref()).unwrap_or("");
        let first = format!("{} {}", capitalize(left), self.month.year());
        if self.count == 1 {
            return first;
        }
        let last_month = add_months(self.month, 1);
        let right = month_name(last_month.month(), self.locale.as_ref()).unwrap_or("");
        format!("{} – {} {}", first, capitalize(right), last_month.year())
    }
}

struct RangeEnv<'a> {
    this: &'a gpui::Entity<RangeCalendar>,
    base: &'a SharedString,
    handle: &'a FocusHandle,
    focused: bool,
}

impl RangeEnv<'_> {
    fn day_id(&self, day: Date) -> SharedString {
        SharedString::from(format!("{}-{}", self.base, day.day_key()))
    }
}

impl RangeCalendar {
    fn months_view(
        &self,
        month: Date,
        interactive: bool,
        env: &RangeEnv<'_>,
        now: Instant,
    ) -> AnyElement {
        let mut row = div().flex().flex_row().flex_wrap().gap(px(MONTH_GAP));
        for ix in 0..self.count {
            row = row.child(self.month_grid(add_months(month, ix as i32), interactive, env, now));
        }
        row.into_any_element()
    }

    fn month_grid(
        &self,
        shown: Date,
        interactive: bool,
        env: &RangeEnv<'_>,
        now: Instant,
    ) -> AnyElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let theme = self.theme;
        let short = weekday_names(self.locale.as_ref(), self.first_day, NameWidth::Narrow);
        let mut head = div().flex().flex_row();
        for name in short {
            head = head.child(
                div()
                    .w(px(RANGE_DAY))
                    .h(px(32.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(c.muted)
                    .text_size(px(ty.ui_size_sm))
                    .child(SharedString::from(name.to_uppercase())),
            );
        }

        let preview = match (self.anchor, self.hover) {
            (Some(anchor), Some(hover)) => Some(DateRange {
                start: anchor.min(hover),
                end: anchor.max(hover),
            }),
            _ => None,
        };
        let shown_range = if self.anchor.is_some() {
            None
        } else {
            self.range
        };
        let first = shown.start_of_month();
        let last = shown.end_of_month();

        let mut grid = div().flex().flex_col().gap(px(RANGE_ROW_GAP)).child(head);
        for week in month_weeks(shown, self.first_day) {
            let mut week_row = div().flex().flex_row().gap(px(0.0));
            for (col, &day) in week.iter().enumerate() {
                let same = same_month(day, shown);
                if !same {
                    week_row = week_row.child(div().w(px(RANGE_DAY)).h(px(RANGE_DAY)));
                    continue;
                }
                let pickable = self.is_pickable_day(day);
                let in_range = shown_range.is_some_and(|range| range.contains(day));
                let in_preview = preview.is_some_and(|range| range.contains(day));
                let is_start = shown_range.is_some_and(|range| same_day(range.start, day));
                let is_end = shown_range.is_some_and(|range| same_day(range.end, day));
                let is_anchor = self.anchor == Some(day);
                let is_today = same_day(day, self.today);
                let is_focused = env.focused && same_day(day, self.focus_day);

                let left_open = day > first && same_month(day.add_days(-1), shown) && col != 0;
                let right_open = day < last && same_month(day.add_days(1), shown) && col != 6;

                // Wipe: the finished range draws from the anchor side, 12 ms apart.
                let (band_scale, forward) = if let Some(wipe) = &self.wipe
                    && in_range
                    && let Some(range) = shown_range
                {
                    let len = range.len() as usize;
                    let ix = if wipe.forward {
                        days_from(range.start, day)
                    } else {
                        days_from(range.start, range.end)
                            .saturating_sub(days_from(range.start, day))
                    };
                    let gap = band_gap(len);
                    let elapsed = now.saturating_duration_since(wipe.at);
                    let start = gap * ix as u32;
                    let t = if elapsed <= start {
                        0.0
                    } else {
                        ((elapsed - start).as_secs_f32() / BAND_DAY.as_secs_f32()).clamp(0.0, 1.0)
                    };
                    (ease::WIPE.solve(t).clamp(0.0, 1.0), wipe.forward)
                } else {
                    (1.0, true)
                };

                let mut cell = div()
                    .relative()
                    .w(px(RANGE_DAY))
                    .h(px(RANGE_DAY))
                    .id(ElementId::from(env.day_id(day)))
                    .debug_selector(move || day.day_key());

                if in_range || in_preview {
                    let (bg, dashed) = if in_preview && !in_range {
                        (
                            Rgba {
                                a: 0.55,
                                ..theme.selected_fill()
                            },
                            true,
                        )
                    } else {
                        (theme.selected_fill(), false)
                    };
                    let left_round = !left_open
                        || is_start
                        || (preview.is_some() && preview.is_some_and(|r| same_day(r.start, day)));
                    let right_round = !right_open
                        || is_end
                        || (preview.is_some() && preview.is_some_and(|r| same_day(r.end, day)));
                    let mut band =
                        div()
                            .absolute()
                            .top(px(3.0))
                            .bottom(px(3.0))
                            .bg(bg)
                            .when(dashed, |d| {
                                d.border_1().border_dashed().border_color(Rgba {
                                    a: 0.55,
                                    ..c.accent
                                })
                            });
                    band = if left_round && right_round {
                        band.rounded_full()
                    } else if left_round {
                        band.rounded_l(px(999.0))
                    } else if right_round {
                        band.rounded_r(px(999.0))
                    } else {
                        band
                    };
                    let width = RANGE_DAY * band_scale;
                    band = if forward {
                        band.left(px(0.0)).w(px(width))
                    } else {
                        band.right(px(0.0)).w(px(width))
                    };
                    cell = cell.child(band);
                }

                // The day pop (scale 0.6 -> 1) is a size change on the number circle; GPUI has no
                // CSS transform on layout boxes.
                let scale = match &self.pop {
                    Some(pop) if same_day(pop.day, day) => {
                        let t = (now.saturating_duration_since(pop.at).as_secs_f32()
                            / POP_DURATION.as_secs_f32())
                        .clamp(0.0, 1.0);
                        let e = ease::POP.solve(t);
                        POP_SCALE + (1.0 - POP_SCALE) * e
                    }
                    _ => 1.0,
                };
                let shake_x = match &self.shake {
                    Some(shake) if same_day(shake.day, day) => motion::shake_offset_at(
                        Some(shake.at),
                        SHAKE_AMPLITUDE,
                        motion::SHAKE_DURATION,
                        now,
                    ),
                    _ => 0.0,
                };
                let accent = is_start || is_end || is_anchor;
                let bg = if accent {
                    c.accent
                } else {
                    Rgba { a: 0.0, ..c.text }
                };
                let fg = if accent {
                    c.on_accent
                } else if pickable {
                    c.text
                } else {
                    c.muted
                };
                let ring = if is_focused {
                    theme.focus_ring()
                } else if is_today && !accent {
                    c.text
                } else {
                    Rgba { a: 0.0, ..c.text }
                };
                let mut number = div()
                    .id(ElementId::from(SharedString::from(format!(
                        "{}-n",
                        env.day_id(day)
                    ))))
                    .w(px(RANGE_DAY * scale))
                    .h(px(RANGE_DAY * scale))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(bg)
                    .text_color(fg)
                    .text_size(px(ty.ui_size_md * scale))
                    .border_2()
                    .border_color(ring)
                    .when(accent, |d| d.font_weight(gpui::FontWeight::SEMIBOLD))
                    .when(!pickable, |d| d.opacity(0.55))
                    .child(SharedString::from(day.day().to_string()));
                if interactive && !self.disabled && !accent && pickable {
                    number = number.hover(move |s| s.bg(c.surface_3));
                }
                cell = cell.child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size_full()
                        .left(px(shake_x))
                        .child(number),
                );
                if interactive && !self.disabled {
                    let this = env.this.clone();
                    let handle = env.handle.clone();
                    cell = cell.cursor_pointer().on_click(move |_, window, cx| {
                        window.focus(&handle);
                        this.update(cx, |cal, cx| cal.pick(day, cx));
                    });
                }
                week_row = week_row.child(cell);
            }
            grid = grid.child(week_row);
        }
        grid.into_any_element()
    }

    fn nav_button(
        &self,
        id: &'static str,
        label: &'static str,
        prev: bool,
        this: &gpui::Entity<RangeCalendar>,
    ) -> AnyElement {
        let c = self.theme.colors;
        let this = this.clone();
        div()
            .id(ElementId::from(SharedString::new_static(id)))
            .debug_selector(move || id.to_string())
            .size(px(36.0))
            .rounded(px(8.0))
            .bg(c.surface_3)
            .text_color(c.text)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(self.disabled, |d| d.opacity(motion::DISABLED_OPACITY))
            .hover(|s| s.bg(c.surface_4))
            .active(|s| s.opacity(0.85))
            .on_click(move |_, _, cx| {
                this.update(cx, |cal, cx| {
                    if prev {
                        cal.prev(cx);
                    } else {
                        cal.next(cx);
                    }
                });
            })
            .child(SharedString::new_static(label))
            .into_any_element()
    }

    fn header(&self, this: &gpui::Entity<RangeCalendar>) -> AnyElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .w_full()
            .child(self.nav_button("mk-range-prev", "‹", true, this))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .justify_center()
                    .text_size(px(ty.ui_size_lg))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(c.text)
                    .whitespace_nowrap()
                    .child(SharedString::from(self.title())),
            )
            .child(self.nav_button("mk-range-next", "›", false, this))
            .into_any_element()
    }
}

impl Render for RangeCalendar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::ensure_init(cx);
        let this = cx.entity();
        let now = motion::now();
        let c = self.theme.colors;
        let ty = self.theme.typography;

        if let Some(slide) = &self.slide
            && now.saturating_duration_since(slide.at) >= SLIDE_TOTAL
        {
            self.slide = None;
        }
        if let Some(wipe) = &self.wipe {
            let days = self.range.map(|range| range.len() as usize).unwrap_or(1);
            let trailing = if wipe.at > now {
                wipe.at.saturating_duration_since(now)
            } else {
                Duration::ZERO
            };
            if wipe.at + band_duration(days) + trailing <= now {
                self.wipe = None;
            }
        }
        if let Some(pop) = &self.pop
            && now.saturating_duration_since(pop.at) >= POP_DURATION
        {
            self.pop = None;
        }
        if let Some(shake) = &self.shake
            && now.saturating_duration_since(shake.at) >= motion::SHAKE_DURATION
        {
            self.shake = None;
        }

        let focused = self.focus.is_focused(window)
            && focus::ring_visible(true, focus::input_modality(), false);
        let env = RangeEnv {
            this: &this,
            base: &self.id,
            handle: &self.focus,
            focused,
        };

        let mut body_area = div().relative().w_full();
        if let Some(slide) = &self.slide {
            let elapsed = now.saturating_duration_since(slide.at);
            let out_p = (elapsed.as_secs_f32() / SLIDE_OUT.as_secs_f32()).clamp(0.0, 1.0);
            let out_e = motion::gsap::POWER1_IN.solve(out_p).clamp(0.0, 1.0);
            let in_elapsed = elapsed.saturating_sub(SLIDE_GAP);
            let in_p = (in_elapsed.as_secs_f32() / SLIDE_IN.as_secs_f32()).clamp(0.0, 1.0);
            let in_e = motion::gsap::POWER2_OUT.solve(in_p).clamp(0.0, 1.0);
            let old = self.months_view(slide.from, false, &env, now);
            let new = self.months_view(self.month, true, &env, now);
            body_area = body_area
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left(px(-SLIDE_DISTANCE * f32::from(slide.dir) * out_e))
                        .w_full()
                        .opacity(1.0 - out_e)
                        .child(old),
                )
                .child(
                    div()
                        .relative()
                        .left(px(SLIDE_DISTANCE * f32::from(slide.dir) * (1.0 - in_e)))
                        .opacity(in_e)
                        .w_full()
                        .child(new),
                );
            motion::request_frame(window);
        } else {
            body_area = body_area.child(self.months_view(self.month, true, &env, now));
        }

        if self.wipe.is_some() || self.pop.is_some() || self.shake.is_some() || self.slide.is_some()
        {
            motion::request_frame(window);
        }

        div()
            .id(ElementId::from(SharedString::from(format!(
                "{}-root",
                self.id
            ))))
            .flex()
            .flex_col()
            .gap(px(tokens::space::S3))
            .p(px(tokens::space::S3))
            .rounded(px(20.0))
            .bg(c.surface_1)
            .w_full()
            .max_w_full()
            .font_family(ty.ui_family)
            .text_color(c.text)
            .when(self.disabled, |d| d.opacity(motion::DISABLED_OPACITY))
            .child(self.header(&this))
            .child(
                div()
                    .id(ElementId::from(SharedString::from(format!(
                        "{}-grid",
                        self.id
                    ))))
                    .track_focus(&self.focus)
                    .on_mouse_down(MouseButton::Left, {
                        let handle = self.focus.clone();
                        move |_, window, _| window.focus(&handle)
                    })
                    .on_key_down(cx.listener(|cal, ev: &KeyDownEvent, _, cx| cal.on_key(ev, cx)))
                    .child(body_area),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{click_id, open_window, press};
    use gpui::{Entity, TestAppContext, VisualTestContext};
    use mk_theme::Theme;

    fn d(year: i32, month: u8, day: u8) -> Date {
        Date::from_ymd(year, month, day)
    }

    fn open(cx: &mut TestAppContext) -> (Entity<RangeCalendar>, &mut VisualTestContext) {
        open_window(cx, |_, cx| {
            RangeCalendar::new("range", Theme::dark(), cx)
                .with_today(d(2026, 12, 1))
                .with_month(d(2026, 12, 1))
                .first_day(1)
                .unavailable([d(2026, 12, 12)])
        })
    }

    #[gpui::test]
    fn two_clicks_close_a_range_with_the_band_wipe(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _full = reduced_motion_override(false);
        let (view, vcx) = open(cx);
        settle(vcx);
        assert_idle(vcx);

        click_id(vcx, "2026-12-10");
        assert_eq!(vcx.read(|cx| view.read(cx).anchor()), Some(d(2026, 12, 10)));
        assert_eq!(vcx.read(|cx| view.read(cx).value_range()), None);
        settle(vcx);

        click_id(vcx, "2026-12-11");
        let range = vcx.read(|cx| view.read(cx).value_range()).unwrap();
        assert_eq!(range.start, d(2026, 12, 10));
        assert_eq!(range.end, d(2026, 12, 11));
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "the band draws itself");
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn a_blocked_day_shakes_without_closing_the_range(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _full = reduced_motion_override(false);
        let (view, vcx) = open(cx);
        settle(vcx);
        click_id(vcx, "2026-12-10");
        settle(vcx);

        click_id(vcx, "2026-12-12");
        assert_eq!(vcx.read(|cx| view.read(cx).value_range()), None);
        assert!(vcx.read(|cx| view.read(cx).shake.is_some()));
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "the rejected day shakes");
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn a_range_crossing_a_blocked_day_restarts_the_anchor(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _full = reduced_motion_override(false);
        let (view, vcx) = open(cx);
        settle(vcx);
        click_id(vcx, "2026-12-10");
        settle(vcx);
        click_id(vcx, "2026-12-15");
        assert_eq!(vcx.read(|cx| view.read(cx).value_range()), None);
        assert_eq!(vcx.read(|cx| view.read(cx).anchor()), Some(d(2026, 12, 15)));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn keyboard_picks_anchor_and_end(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _full = reduced_motion_override(false);
        let (view, vcx) = open(cx);
        settle(vcx);

        click_id(vcx, "2026-12-10");
        press(vcx, "right");
        press(vcx, "enter");
        let range = vcx.read(|cx| view.read(cx).value_range()).unwrap();
        assert_eq!((range.start, range.end), (d(2026, 12, 10), d(2026, 12, 11)));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_does_not_run_the_wipe(cx: &mut TestAppContext) {
        let _reduced = reduced_motion_override(true);
        let (view, vcx) = open(cx);
        assert_idle(vcx);
        click_id(vcx, "2026-12-10");
        click_id(vcx, "2026-12-11");
        let range = vcx.read(|cx| view.read(cx).value_range()).unwrap();
        assert_eq!((range.start, range.end), (d(2026, 12, 10), d(2026, 12, 11)));
        assert_idle(vcx);
    }

    #[test]
    fn band_timings_follow_the_web_engine() {
        assert_eq!(band_gap(1), BAND_GAP);
        assert_eq!(band_gap(10), BAND_GAP);
        assert!(band_gap(100) < BAND_GAP);
        assert_eq!(band_duration(1), POP_DURATION);
        assert!(band_duration(14) > BAND_DAY);
        // The spread between the first and the last band never exceeds 350 ms.
        let days = 60;
        assert!(band_gap(days) * (days - 1) as u32 <= BAND_SPREAD);
    }
}
