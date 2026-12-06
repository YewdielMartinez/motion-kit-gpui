//! `Calendar`: the Melon Mind month / week grid with event chips.
//!
//! Ported from the web kit's `components/calendar` (`engine.ts`, `calendar.css`, `README.md`).
//! The header shows the month (or the week range) with a month / week toggle, the navigation
//! arrows and a "today" button; the grid marks today, the selection (`selected_fill()`, the user's
//! selection colour) and the days of the neighbouring months. Event chips carry a status
//! (pending / done / cancelled), an optional time and an optional colour.
//!
//! # Motion (web parity)
//!
//! - **First load** (`calendar/engine.ts:81-82`): the day cells flow in 5 ms apart (500 ms each,
//!   y −20) and then the events 20 ms apart after a 100 ms delay ([`FlowIn`]).
//! - **Month / week change** (`:77-80`, `:287-288`): the old grid slides out 30 px in 120 ms
//!   `power1.in`; after a 100 ms gap the new one slides in from the other side in 250 ms
//!   `power2.out`. They run in sequence so two dense months never cross-fade. Afterwards the
//!   event chips flow back in.
//! - The cells' background and the numbers use the web `NAV_MOVE` feel; the press squash of the
//!   arrows is a small opacity step.
//!
//! # Keyboard
//!
//! The grid is one tab stop with a roving day: `←` / `→` move a day, `↑` / `↓` a week, `Home` /
//! `End` the week's first / last day, `PageUp` / `PageDown` a month (`Shift`: a year) and `Enter`
//! / `Space` select the focused day. Moving outside the visible weeks slides the grid.
//!
//! ```ignore
//! let calendar = cx.new(|cx| {
//!     Calendar::new("team", theme, cx)
//!         .first_day(1)
//!         .events(items)
//!         .with_today(Date::from_ymd(2026, 12, 4))
//! });
//! cx.subscribe(&calendar, |this, _, ev: &CalendarEvent, cx| match ev {
//!     CalendarEvent::Selected(day) => this.pick(*day, cx),
//!     CalendarEvent::EventClicked(id) => this.open(id.clone(), cx),
//!     CalendarEvent::Navigated { .. } => {}
//! });
//! ```

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, ElementId, EventEmitter, FocusHandle, Focusable, IntoElement,
    KeyDownEvent, MouseButton, Render, Rgba, SharedString, Window, div, prelude::*, px,
};
use mk_theme::{Theme, tokens};

use crate::dates::{
    Date, DateRange, NameWidth, add_days, add_months, capitalize, clamp_first_day, month_name,
    month_name_short, month_weeks, same_day, same_month, start_of_week, today_utc, week_days,
    weekday_names,
};
use crate::focus;
use crate::motion::{self, FlowIn};

/// Gap between the day cells (`--mk-calendar-gap`, `calendar.css:3`).
pub const CELL_GAP: f32 = 6.0;
/// Day height in the month view (`--mk-calendar-day-height`, `calendar.css:5`).
pub const DAY_HEIGHT: f32 = 112.0;
/// Corner radius of a day cell (`--mk-calendar-radius`, `calc(var(--mk-radius-lg))` = 24).
pub const DAY_RADIUS: f32 = 24.0;
/// Distance the grids slide (`SLIDE = 30`, `calendar/engine.ts:68`).
pub const SLIDE_DISTANCE: f32 = 30.0;
/// Outgoing grid duration (`SLIDE_OUT = 0.12`, `calendar/engine.ts:69`).
pub const SLIDE_OUT: Duration = Duration::from_millis(120);
/// Gap between the outgoing and the incoming grid (`SLIDE_GAP = 0.1`, `:70`).
pub const SLIDE_GAP: Duration = Duration::from_millis(100);
/// Incoming grid duration (`SLIDE_DURATION = 0.25`, `:71`).
pub const SLIDE_IN: Duration = Duration::from_millis(250);
/// Whole month change: out + gap + in.
pub const SLIDE_TOTAL: Duration = Duration::from_millis(350);
/// Day-cell stagger of the first flow-in (`CELL_STAGGER = 0.005`, `:72`).
pub const CELL_STAGGER: Duration = Duration::from_millis(5);
/// Event-chip stagger (`EVENT_STAGGER = 0.02`, `:73`).
pub const EVENT_STAGGER: Duration = Duration::from_millis(20);
/// Duration of each flow-in item (the web `search-result-item-in`: `.5s`).
pub const FLOW_DURATION: Duration = Duration::from_millis(500);
/// Delay before the event chips start (first load: `0.1`, `engine.ts:283`).
pub const EVENT_FLOW_DELAY: Duration = Duration::from_millis(100);
/// Vertical distance the cells / events travel in (`flowIn` offset).
pub const FLOW_OFFSET_Y: f32 = -20.0;
/// Chips per day in the month view before "+N más" (`maxEvents`, default 3).
pub const DEFAULT_MAX_EVENTS: usize = 3;

/// `month` or `week`, as in the web engine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CalendarView {
    /// A month of weeks (`monthWeeks`).
    #[default]
    Month,
    /// A single week (`weekDays`).
    Week,
}

/// The state a chip shows (`CalendarEventStatus` in the web).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CalendarEntryStatus {
    #[default]
    Pending,
    Done,
    Cancelled,
}

/// One event chip. `start`/`end` are calendar days (the web's `DateInput` datetime is split into
/// the day plus the display-only [`time`](CalendarEntry::time)).
#[derive(Clone, Debug, PartialEq)]
pub struct CalendarEntry {
    pub id: SharedString,
    pub title: SharedString,
    /// First day the chip appears on.
    pub start: Date,
    /// Last day of a multi-day event (inclusive); `None` for a single day.
    pub end: Option<Date>,
    /// No time shown (`allDay`).
    pub all_day: bool,
    /// Display-only time ("10:00"); the kit's dates have no clock.
    pub time: Option<SharedString>,
    pub status: CalendarEntryStatus,
    /// Chip colour for pending events; defaults to the theme accent.
    pub color: Option<Rgba>,
}

impl CalendarEntry {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>, start: Date) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            start,
            end: None,
            all_day: false,
            time: None,
            status: CalendarEntryStatus::Pending,
            color: None,
        }
    }

    pub fn end(mut self, end: Date) -> Self {
        self.end = Some(end);
        self
    }

    pub fn all_day(mut self, all_day: bool) -> Self {
        self.all_day = all_day;
        self
    }

    pub fn time(mut self, time: impl Into<SharedString>) -> Self {
        self.time = Some(time.into());
        self
    }

    pub fn status(mut self, status: CalendarEntryStatus) -> Self {
        self.status = status;
        self
    }

    pub fn color(mut self, color: Rgba) -> Self {
        self.color = Some(color);
        self
    }

    /// Every day the chip covers (at most 62, like the web engine).
    fn days(&self) -> Vec<Date> {
        let end = self
            .end
            .filter(|end| *end > self.start)
            .unwrap_or(self.start);
        let mut days = Vec::new();
        let mut day = self.start;
        for _ in 0..62 {
            days.push(day);
            if day >= end {
                break;
            }
            day = day.add_days(1);
        }
        days
    }
}

/// What a [`Calendar`] tells its owner.
#[derive(Clone, Debug, PartialEq)]
pub enum CalendarEvent {
    /// A day was picked.
    Selected(Date),
    /// An event chip was clicked (its id).
    EventClicked(SharedString),
    /// The visible range changed (month / week navigation or a view switch).
    Navigated {
        start: Date,
        end: Date,
        view: CalendarView,
    },
}

struct MonthSlide {
    from: Date,
    dir: i8,
    at: Instant,
}

#[derive(Clone, Copy)]
struct GridAnim {
    enter: Option<(Instant, FlowIn)>,
    events: Option<(Instant, FlowIn)>,
}

impl GridAnim {
    const NONE: Self = Self {
        enter: None,
        events: None,
    };
}

/// The calendar entity. See the [module docs](crate::calendar).
pub struct Calendar {
    id: SharedString,
    theme: Theme,
    locale: SharedString,
    first_day: u8,
    view: CalendarView,
    date: Date,
    selected: Option<Date>,
    today: Date,
    focus_day: Date,
    entries: Vec<CalendarEntry>,
    by_day: HashMap<Date, Vec<usize>>,
    max_events: usize,
    disabled: bool,
    month_label: SharedString,
    week_label: SharedString,
    today_label: SharedString,
    focus: FocusHandle,
    entered_at: Option<Instant>,
    events_at: Option<Instant>,
    slide: Option<MonthSlide>,
}

impl EventEmitter<CalendarEvent> for Calendar {}

impl Focusable for Calendar {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn mix(fg: Rgba, bg: Rgba, alpha: f32) -> Rgba {
    let a = alpha.clamp(0.0, 1.0);
    Rgba {
        r: fg.r * a + bg.r * (1.0 - a),
        g: fg.g * a + bg.g * (1.0 - a),
        b: fg.b * a + bg.b * (1.0 - a),
        a: bg.a,
    }
}

impl Calendar {
    pub fn new(id: impl Into<SharedString>, theme: Theme, cx: &mut Context<Self>) -> Self {
        let today = today_utc();
        Self {
            id: id.into(),
            theme,
            locale: SharedString::new_static("es"),
            first_day: 0,
            view: CalendarView::Month,
            date: today,
            selected: None,
            today,
            focus_day: today,
            entries: Vec::new(),
            by_day: HashMap::new(),
            max_events: DEFAULT_MAX_EVENTS,
            disabled: false,
            month_label: SharedString::new_static("Mes"),
            week_label: SharedString::new_static("Semana"),
            today_label: SharedString::new_static("Hoy"),
            focus: cx.focus_handle().tab_stop(true),
            entered_at: Some(motion::now()),
            events_at: Some(motion::now()),
            slide: None,
        }
    }

    // ----- builders ------------------------------------------------------------------------

    /// Date the calendar opens on (default today).
    pub fn with_date(mut self, date: Date) -> Self {
        self.date = date;
        self.focus_day = date;
        self
    }

    pub fn with_view(mut self, view: CalendarView) -> Self {
        self.view = view;
        self
    }

    /// 0 = Sunday … 6 = Saturday (the web `firstDay`, default Sunday).
    pub fn first_day(mut self, first_day: u8) -> Self {
        self.first_day = clamp_first_day(i32::from(first_day));
        self
    }

    pub fn locale(mut self, locale: impl Into<SharedString>) -> Self {
        self.locale = locale.into();
        self
    }

    pub fn events(mut self, entries: impl IntoIterator<Item = CalendarEntry>) -> Self {
        self.entries = entries.into_iter().collect();
        self.index();
        self
    }

    /// Chips per day in the month view before "+N más" (default 3).
    pub fn max_events(mut self, max: usize) -> Self {
        self.max_events = max;
        self
    }

    pub fn selected(mut self, date: Option<Date>) -> Self {
        self.selected = date;
        if let Some(day) = date {
            self.focus_day = day;
        }
        self
    }

    /// Overrides "today" (demos and tests).
    pub fn with_today(mut self, today: Date) -> Self {
        let was_default = self.date == self.today;
        self.today = today;
        if was_default {
            self.date = today;
            self.focus_day = today;
        }
        self
    }

    pub fn labels(
        mut self,
        month: impl Into<SharedString>,
        week: impl Into<SharedString>,
        today: impl Into<SharedString>,
    ) -> Self {
        self.month_label = month.into();
        self.week_label = week.into();
        self.today_label = today.into();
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

    pub fn date(&self) -> Date {
        self.date
    }

    pub fn view(&self) -> CalendarView {
        self.view
    }

    pub fn selected_day(&self) -> Option<Date> {
        self.selected
    }

    pub fn today(&self) -> Date {
        self.today
    }

    /// The visible range: a month's full weeks, or the shown week.
    pub fn range(&self) -> DateRange {
        match self.view {
            CalendarView::Month => {
                let weeks = month_weeks(self.date, self.first_day);
                DateRange {
                    start: weeks[0][0],
                    end: weeks[weeks.len() - 1][6],
                }
            }
            CalendarView::Week => {
                let week = week_days(self.date, self.first_day);
                DateRange {
                    start: week[0],
                    end: week[6],
                }
            }
        }
    }

    pub fn entries(&self) -> &[CalendarEntry] {
        &self.entries
    }

    pub fn set_events(
        &mut self,
        entries: impl IntoIterator<Item = CalendarEntry>,
        cx: &mut Context<Self>,
    ) {
        self.entries = entries.into_iter().collect();
        self.index();
        cx.notify();
    }

    fn index(&mut self) {
        self.by_day.clear();
        for (ix, entry) in self.entries.iter().enumerate() {
            for day in entry.days() {
                self.by_day.entry(day).or_default().push(ix);
            }
        }
    }

    pub fn select(&mut self, day: Option<Date>, cx: &mut Context<Self>) {
        let changed = self.selected != day;
        self.selected = day;
        if let Some(day) = day {
            self.focus_day = day;
        }
        if changed {
            if let Some(day) = day {
                cx.emit(CalendarEvent::Selected(day));
            }
            cx.notify();
        }
    }

    fn visible(&self, day: Date) -> bool {
        match self.view {
            CalendarView::Month => same_month(day, self.date),
            CalendarView::Week => {
                start_of_week(day, self.first_day) == start_of_week(self.date, self.first_day)
            }
        }
    }

    fn navigate_to(&mut self, to: Date, direction: i8, focus: bool, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        let moved = match self.view {
            CalendarView::Month => !same_month(to, self.date),
            CalendarView::Week => {
                start_of_week(to, self.first_day) != start_of_week(self.date, self.first_day)
            }
        };
        if moved {
            if !motion::reduced_motion() {
                self.slide = Some(MonthSlide {
                    from: self.date,
                    dir: direction,
                    at: motion::now(),
                });
            } else {
                self.slide = None;
            }
            self.date = to;
            self.events_at = None;
        }
        self.focus_day = to;
        if focus {
            cx.notify();
        }
        let range = self.range();
        cx.emit(CalendarEvent::Navigated {
            start: range.start,
            end: range.end,
            view: self.view,
        });
        cx.notify();
    }

    pub fn next(&mut self, cx: &mut Context<Self>) {
        let to = match self.view {
            CalendarView::Month => add_months(self.date, 1),
            CalendarView::Week => add_days(self.date, 7),
        };
        self.navigate_to(to, 1, true, cx);
    }

    pub fn prev(&mut self, cx: &mut Context<Self>) {
        let to = match self.view {
            CalendarView::Month => add_months(self.date, -1),
            CalendarView::Week => add_days(self.date, -7),
        };
        self.navigate_to(to, -1, true, cx);
    }

    pub fn go_today(&mut self, cx: &mut Context<Self>) {
        let to = self.today;
        let dir = if to >= self.date { 1 } else { -1 };
        self.navigate_to(to, dir, true, cx);
    }

    pub fn set_date(&mut self, date: Date, cx: &mut Context<Self>) {
        let dir = if date >= self.date { 1 } else { -1 };
        self.navigate_to(date, dir, true, cx);
    }

    pub fn set_view(&mut self, view: CalendarView, cx: &mut Context<Self>) {
        if self.disabled || view == self.view {
            return;
        }
        self.view = view;
        self.date = self.focus_day;
        self.slide = None;
        self.events_at = Some(motion::now());
        let range = self.range();
        cx.emit(CalendarEvent::Navigated {
            start: range.start,
            end: range.end,
            view,
        });
        cx.notify();
    }

    pub fn focus(&self, window: &mut Window) {
        window.focus(&self.focus);
    }

    fn pick_day(&mut self, day: Date, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        self.focus_day = day;
        let changed = self.selected != Some(day);
        self.selected = Some(day);
        if changed {
            cx.emit(CalendarEvent::Selected(day));
        }
        cx.notify();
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
                self.pick_day(day, cx);
                return;
            }
            _ => return,
        };
        let page = key.starts_with("page");
        if !page && self.visible(to) {
            self.focus_day = to;
            cx.notify();
        } else {
            let dir = if to >= day { 1 } else { -1 };
            self.navigate_to(to, dir, true, cx);
        }
    }

    fn title(&self) -> String {
        match self.view {
            CalendarView::Month => {
                let name = month_name(self.date.month(), self.locale.as_ref()).unwrap_or("");
                format!("{} {}", capitalize(name), self.date.year())
            }
            CalendarView::Week => {
                let week = week_days(self.date, self.first_day);
                let (start, end) = (week[0], week[6]);
                let left = month_name_short(start.month(), self.locale.as_ref()).unwrap_or("");
                let right = month_name_short(end.month(), self.locale.as_ref()).unwrap_or("");
                format!(
                    "{} {} – {} {} {}",
                    start.day(),
                    capitalize(left),
                    end.day(),
                    capitalize(right),
                    end.year()
                )
            }
        }
    }

    fn entry_color(&self, entry: &CalendarEntry) -> Rgba {
        entry.color.unwrap_or(self.theme.colors.accent)
    }
}

struct GridEnv<'a> {
    this: &'a gpui::Entity<Calendar>,
    base: &'a SharedString,
    handle: &'a FocusHandle,
    focused: bool,
}

impl GridEnv<'_> {
    fn day_id(&self, day: Date) -> SharedString {
        SharedString::from(format!("{}-{}", self.base, day.day_key()))
    }
}

impl Calendar {
    fn grid(&self, date: Date, anim: GridAnim, interactive: bool, env: &GridEnv<'_>) -> AnyElement {
        let theme = self.theme;
        let c = theme.colors;
        let ty = theme.typography;
        let first_day = self.first_day;
        let weeks = match self.view {
            CalendarView::Month => month_weeks(date, first_day),
            CalendarView::Week => vec![week_days(date, first_day)],
        };
        let total_days = weeks.len() * 7;
        let days_head = {
            let long = weekday_names(self.locale.as_ref(), first_day, NameWidth::Short);
            let mut row = div().flex().flex_row().gap(px(CELL_GAP)).w_full();
            for name in long {
                row = row.child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .py(px(8.0))
                        .px(px(4.0))
                        .rounded(px(16.0))
                        .bg(c.surface_2)
                        .text_color(c.text)
                        .text_size(px(ty.ui_size_body))
                        .flex()
                        .justify_center()
                        .whitespace_nowrap()
                        .child(SharedString::from(name)),
                );
            }
            row
        };

        let min_h = if self.view == CalendarView::Week {
            DAY_HEIGHT * 3.0
        } else {
            DAY_HEIGHT
        };
        let mut body = div().flex().flex_col().gap(px(CELL_GAP)).w_full();
        let mut cell_ix = 0usize;
        for week in &weeks {
            let mut row = div().flex().flex_row().gap(px(CELL_GAP)).w_full();
            for &day in week {
                let key = day.day_key();
                let is_selected = self.selected == Some(day);
                let is_today = same_day(day, self.today);
                let is_focused = env.focused && same_day(day, self.focus_day);
                let outside = self.view == CalendarView::Month && !same_month(day, date);
                let cell_bg = if is_selected {
                    theme.selected_fill()
                } else if outside {
                    c.surface_1
                } else {
                    c.surface_3
                };
                let cell_fg = if is_selected {
                    theme.on_selected()
                } else if outside {
                    c.muted
                } else {
                    c.text
                };
                let hover_bg = if is_selected {
                    theme.selected_fill()
                } else if outside {
                    c.surface_2
                } else {
                    c.surface_4
                };

                // First-load / return flow-in: y −20, opacity follows e² (the blur stand-in).
                let (opacity, offset_y) = match anim.enter {
                    Some((at, preset)) => {
                        let pose = preset.pose(
                            cell_ix,
                            total_days,
                            motion::now().saturating_duration_since(at),
                        );
                        (pose.opacity, pose.y)
                    }
                    None => (1.0, 0.0),
                };

                let number_bg = if is_today {
                    c.accent
                } else {
                    Rgba { a: 0.0, ..c.text }
                };
                let number_fg = if is_today { c.on_accent } else { cell_fg };
                let ring = if is_focused {
                    theme.focus_ring()
                } else {
                    Rgba { a: 0.0, ..c.text }
                };
                let mut cell = div()
                    .id(ElementId::from(env.day_id(day)))
                    .debug_selector(move || key)
                    .relative()
                    .flex_1()
                    .min_w(px(0.0))
                    .h(px(min_h))
                    .p(px(6.0))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .overflow_hidden()
                    .rounded(px(DAY_RADIUS))
                    .bg(cell_bg)
                    .text_color(cell_fg)
                    .opacity(opacity)
                    .top(px(offset_y))
                    .when(interactive && !self.disabled, |d| {
                        d.cursor_pointer().hover(move |s| s.bg(hover_bg))
                    });

                let number = div()
                    .w(px(34.0))
                    .h(px(34.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(number_bg)
                    .text_color(number_fg)
                    .text_size(px(18.0))
                    .border_2()
                    .border_color(ring)
                    .child(SharedString::from(day.day().to_string()));
                let number_row = div().flex().flex_row().justify_end().child(number);
                cell = cell.child(number_row);

                if let Some(list) = self.by_day.get(&day) {
                    let shown = if self.view == CalendarView::Week {
                        list.len()
                    } else {
                        list.len().min(self.max_events)
                    };
                    if shown > 0 {
                        let mut chips = div().flex().flex_col().gap(px(3.0)).min_w(px(0.0));
                        for (rank, &entry_ix) in list.iter().take(shown).enumerate() {
                            let entry = &self.entries[entry_ix];
                            let (e_opacity, e_offset) = match anim.events {
                                Some((at, preset)) => {
                                    let pose = preset.pose(
                                        cell_ix * 4 + rank,
                                        total_days * 4,
                                        motion::now().saturating_duration_since(at),
                                    );
                                    (pose.opacity, pose.y)
                                }
                                None => (1.0, 0.0),
                            };
                            chips = chips.child(self.event_chip(
                                entry,
                                cell_ix * 4 + rank,
                                e_opacity,
                                e_offset,
                                interactive,
                                env,
                            ));
                        }
                        if shown < list.len() {
                            let more = div()
                                .id(ElementId::from(SharedString::from(format!(
                                    "{}-more",
                                    env.day_id(day)
                                ))))
                                .w_full()
                                .py(px(4.0))
                                .rounded(px(10.0))
                                .flex()
                                .justify_center()
                                .text_color(c.muted)
                                .text_size(px(ty.ui_size_md))
                                .child(SharedString::from(format!("+{} más", list.len() - shown)));
                            let more = if interactive && !self.disabled {
                                more.cursor_pointer().on_click({
                                    let this = env.this.clone();
                                    let handle = env.handle.clone();
                                    move |_, window, cx| {
                                        window.focus(&handle);
                                        this.update(cx, |cal, cx| cal.pick_day(day, cx));
                                    }
                                })
                            } else {
                                more
                            };
                            chips = chips.child(more);
                        }
                        cell = cell.child(chips);
                    }
                }

                if interactive && !self.disabled {
                    let this = env.this.clone();
                    let handle = env.handle.clone();
                    cell = cell.on_click(move |_, window, cx| {
                        window.focus(&handle);
                        this.update(cx, |cal, cx| cal.pick_day(day, cx));
                    });
                }
                row = row.child(cell);
                cell_ix += 1;
            }
            body = body.child(row);
        }

        let mut grid = div().flex().flex_col().gap(px(CELL_GAP)).w_full();
        grid = grid.child(days_head).child(body);
        grid.into_any_element()
    }

    fn event_chip(
        &self,
        entry: &CalendarEntry,
        chip_ix: usize,
        opacity: f32,
        offset_y: f32,
        interactive: bool,
        env: &GridEnv<'_>,
    ) -> AnyElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let color = self.entry_color(entry);
        let bg = match entry.status {
            CalendarEntryStatus::Pending => mix(color, c.surface_3, 0.30),
            CalendarEntryStatus::Done | CalendarEntryStatus::Cancelled => c.surface_4,
        };
        let time = if entry.all_day {
            SharedString::default()
        } else {
            entry.time.clone().unwrap_or_default()
        };
        let dot = div()
            .flex_none()
            .w(px(12.8))
            .h(px(12.8))
            .rounded_full()
            .border_2()
            .border_color(c.text)
            .when(entry.status == CalendarEntryStatus::Done, |d| d.bg(c.text));
        let title = div()
            .flex_1()
            .min_w(px(0.0))
            .overflow_hidden()
            .text_ellipsis()
            .whitespace_nowrap()
            .child(entry.title.clone())
            .when(entry.status == CalendarEntryStatus::Cancelled, |d| {
                d.opacity(0.6)
            });
        let chip = div()
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .min_w(px(0.0))
            .py(px(5.0))
            .px(px(8.0))
            .rounded(px(10.0))
            .bg(bg)
            .text_color(c.text)
            .text_size(px(ty.ui_size_sm))
            .opacity(opacity)
            .top(px(offset_y))
            .child(dot)
            .child(title)
            .when(!time.is_empty(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_size(px(ty.ui_size_sm))
                        .opacity(0.85)
                        .child(time),
                )
            });
        if interactive && !self.disabled {
            let this = env.this.clone();
            let id = entry.id.clone();
            return chip
                .id(ElementId::from(SharedString::from(format!(
                    "{}-ev-{}",
                    env.base, chip_ix
                ))))
                .block_mouse_except_scroll()
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    this.update(cx, |_, cx| {
                        cx.emit(CalendarEvent::EventClicked(id.clone()));
                    });
                })
                .into_any_element();
        }
        chip.into_any_element()
    }

    fn nav_button(
        &self,
        id: &'static str,
        label: SharedString,
        on_click: impl Fn(&mut Calendar, &mut Context<Calendar>) + 'static,
        this: &gpui::Entity<Calendar>,
    ) -> AnyElement {
        let c = self.theme.colors;
        let this = this.clone();
        div()
            .id(ElementId::from(SharedString::new_static(id)))
            .debug_selector(move || id.to_string())
            .h(px(44.0))
            .min_w(px(44.0))
            .px(px(12.0))
            .rounded_full()
            .bg(c.surface_3)
            .text_color(c.text)
            .flex()
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .cursor_pointer()
            .when(self.disabled, |d| d.opacity(motion::DISABLED_OPACITY))
            .hover(|s| s.bg(c.surface_4))
            .active(|s| s.opacity(0.85))
            .on_click(move |_, _, cx| {
                this.update(cx, |cal, cx| on_click(cal, cx));
            })
            .child(label)
            .into_any_element()
    }

    fn header(&self, this: &gpui::Entity<Calendar>) -> AnyElement {
        let c = self.theme.colors;
        let theme = self.theme;
        let title = self.title();
        let view_ix = usize::from(self.view == CalendarView::Week);
        let views = crate::SegmentedControl::new(
            SharedString::from(format!("{}-views", self.id)),
            &theme,
            [self.month_label.clone(), self.week_label.clone()],
        )
        .selected(view_ix)
        .compact(true)
        .disabled(self.disabled)
        .on_change({
            let this = this.clone();
            move |ix, _, cx| {
                let view = if ix == 1 {
                    CalendarView::Week
                } else {
                    CalendarView::Month
                };
                this.update(cx, |cal, cx| cal.set_view(view, cx));
            }
        });

        let prev = self.nav_button(
            "mk-calendar-prev",
            SharedString::new_static("←"),
            |cal, cx| cal.prev(cx),
            this,
        );
        let next = self.nav_button(
            "mk-calendar-next",
            SharedString::new_static("→"),
            |cal, cx| cal.next(cx),
            this,
        );
        let today = self.nav_button(
            "mk-calendar-today",
            self.today_label.clone(),
            |cal, cx| cal.go_today(cx),
            this,
        );

        let skip = div()
            .text_size(px(22.0))
            .font_weight(gpui::FontWeight::NORMAL)
            .text_color(c.text)
            .whitespace_nowrap()
            .child(SharedString::from(title))
            .into_any_element();

        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .w_full()
            .child(div().flex_1().min_w(px(160.0)).child(skip))
            .child(views)
            .child(prev)
            .child(today)
            .child(next)
            .into_any_element()
    }
}

impl Render for Calendar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::ensure_init(cx);
        let this = cx.entity();
        let now = motion::now();
        let ty = self.theme.typography;

        // Finish the slide when its whole run is over; the events flow back in then.
        if let Some(slide) = &self.slide
            && now.saturating_duration_since(slide.at) >= SLIDE_TOTAL
        {
            self.slide = None;
            self.events_at = Some(now);
        }

        let focused = self.focus.is_focused(window)
            && focus::ring_visible(true, focus::input_modality(), false);
        let env = GridEnv {
            this: &this,
            base: &self.id,
            handle: &self.focus,
            focused,
        };

        let enter = self.entered_at.map(|at| {
            (
                at,
                FlowIn::form()
                    .with_duration(FLOW_DURATION)
                    .with_stagger(CELL_STAGGER, Duration::ZERO)
                    .with_start_scale(1.0)
                    .with_offset_y(FLOW_OFFSET_Y),
            )
        });
        let events = self.events_at.map(|at| {
            (
                at,
                FlowIn::form()
                    .with_duration(FLOW_DURATION)
                    .with_stagger(EVENT_STAGGER, EVENT_FLOW_DELAY)
                    .with_start_scale(1.0)
                    .with_offset_y(FLOW_OFFSET_Y * 0.5),
            )
        });

        let mut grid_area = div().relative().w_full();
        if let Some(slide) = &self.slide {
            let elapsed = now.saturating_duration_since(slide.at);
            let anim = GridAnim::NONE;
            let old = self.grid(slide.from, anim, false, &env);
            let out_p = (elapsed.as_secs_f32() / SLIDE_OUT.as_secs_f32()).clamp(0.0, 1.0);
            let out_e = motion::gsap::POWER1_IN.solve(out_p).clamp(0.0, 1.0);
            let in_elapsed = elapsed.saturating_sub(SLIDE_GAP);
            let in_p = (in_elapsed.as_secs_f32() / SLIDE_IN.as_secs_f32()).clamp(0.0, 1.0);
            let in_e = motion::gsap::POWER2_OUT.solve(in_p).clamp(0.0, 1.0);
            let new = self.grid(
                self.date,
                GridAnim {
                    enter: None,
                    events: None,
                },
                true,
                &env,
            );
            grid_area = grid_area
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
            let visible_days = match self.view {
                CalendarView::Month => month_weeks(self.date, self.first_day).len() * 7,
                CalendarView::Week => 7,
            };
            let anim = GridAnim {
                enter: enter.filter(|(at, preset)| {
                    preset.running(visible_days, now.saturating_duration_since(*at))
                }),
                events: events.filter(|(at, preset)| {
                    preset.running(visible_days * 4, now.saturating_duration_since(*at))
                }),
            };
            if anim.enter.is_some() || anim.events.is_some() {
                motion::request_frame(window);
            }
            // Once the entrance lands, stop carrying its start instant around (0 frames at rest).
            if let Some((at, _)) = enter {
                let cells = FLOW_DURATION + CELL_STAGGER * visible_days as u32;
                if now.saturating_duration_since(at) >= cells {
                    self.entered_at = None;
                }
            }
            if let Some((at, _)) = events {
                let chips =
                    EVENT_FLOW_DELAY + FLOW_DURATION + EVENT_STAGGER * (visible_days * 4) as u32;
                if now.saturating_duration_since(at) >= chips {
                    self.events_at = None;
                }
            }
            grid_area = grid_area.child(self.grid(self.date, anim, true, &env));
        }

        let disabled = self.disabled;
        div()
            .id(ElementId::from(SharedString::from(format!(
                "{}-root",
                self.id
            ))))
            .flex()
            .flex_col()
            .gap(px(tokens::space::S3))
            .w_full()
            .font_family(ty.ui_family)
            .text_color(self.theme.colors.text)
            .when(disabled, |d| d.opacity(motion::DISABLED_OPACITY))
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
                    .child(grid_area),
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

    fn open(cx: &mut TestAppContext, day: Date) -> (Entity<Calendar>, &mut VisualTestContext) {
        open_window(cx, move |_, cx| {
            Calendar::new("cal", Theme::dark(), cx)
                .with_date(day)
                .with_today(day)
                .first_day(0)
                .events([
                    CalendarEntry::new("a", "Ana", day).time("10:00"),
                    CalendarEntry::new("b", "Luis", day.add_days(1))
                        .status(CalendarEntryStatus::Done),
                    CalendarEntry::new("c", "Multi", day.add_days(-2))
                        .end(day.add_days(1))
                        .status(CalendarEntryStatus::Cancelled),
                ])
        })
    }

    #[gpui::test]
    fn first_load_flows_in_and_then_rests(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _full = reduced_motion_override(false);
        let (view, vcx) = open(cx, d(2026, 12, 15));

        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "the first load asks for frames");
        settle(vcx);
        assert_idle(vcx);
        assert_eq!(vcx.read(|cx| view.read(cx).date()), d(2026, 12, 15));
    }

    #[gpui::test]
    fn clicking_a_day_selects_it(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _full = reduced_motion_override(false);
        let (view, vcx) = open(cx, d(2026, 12, 15));
        settle(vcx);
        assert_idle(vcx);

        click_id(vcx, "2026-12-17");
        assert_eq!(
            vcx.read(|cx| view.read(cx).selected_day()),
            Some(d(2026, 12, 17))
        );
        assert_idle(vcx);
    }

    #[gpui::test]
    fn keyboard_moves_the_roving_day_and_pages_the_month(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _full = reduced_motion_override(false);
        let (view, vcx) = open(cx, d(2026, 12, 15));
        settle(vcx);

        click_id(vcx, "2026-12-15");
        vcx.update(|window, cx| view.read(cx).focus(window));
        let handle = vcx.read(|cx| view.read(cx).focus.clone());
        assert!(
            crate::testing::is_focused(vcx, &handle),
            "the grid takes focus"
        );
        press(vcx, "right right");
        assert_eq!(vcx.read(|cx| view.read(cx).focus_day), d(2026, 12, 17));

        press(vcx, "down");
        assert_eq!(vcx.read(|cx| view.read(cx).focus_day), d(2026, 12, 24));

        press(vcx, "home");
        assert_eq!(vcx.read(|cx| view.read(cx).focus_day), d(2026, 12, 20));

        press(vcx, "pagedown");
        assert_eq!(vcx.read(|cx| view.read(cx).date()), d(2027, 1, 20));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn month_change_slides_then_rests(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _full = reduced_motion_override(false);
        let (view, vcx) = open(cx, d(2026, 12, 15));
        settle(vcx);
        assert_idle(vcx);

        view.update(vcx, |cal, cx| cal.next(cx));
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "the month change runs");
        assert_eq!(vcx.read(|cx| view.read(cx).date()), d(2027, 1, 15));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_lands_at_once_and_stays_idle(cx: &mut TestAppContext) {
        let _reduced = reduced_motion_override(true);
        let (view, vcx) = open(cx, d(2026, 12, 15));
        assert_idle(vcx);

        view.update(vcx, |cal, cx| cal.next(cx));
        assert_eq!(vcx.read(|cx| view.read(cx).date()), d(2027, 1, 15));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn multi_day_entries_appear_on_every_day_they_cover(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _full = reduced_motion_override(false);
        let (view, vcx) = open(cx, d(2026, 12, 15));
        settle(vcx);
        let counts = vcx.read(|cx| {
            let cal = view.read(cx);
            (
                cal.by_day.get(&d(2026, 12, 13)).map(Vec::len),
                cal.by_day.get(&d(2026, 12, 14)).map(Vec::len),
                cal.by_day.get(&d(2026, 12, 15)).map(Vec::len),
                cal.by_day.get(&d(2026, 12, 16)).map(Vec::len),
                cal.by_day.get(&d(2026, 12, 17)).map(Vec::len),
            )
        });
        // "Multi" covers the 13th–16th, "Ana" the 15th and "Luis" the 16th.
        assert_eq!(counts, (Some(1), Some(1), Some(2), Some(2), None));
    }
}
