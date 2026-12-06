//! `DateRangePicker`: two segmented dates (start - end) and a calendar button; the button opens a
//! [`RangeCalendar`] in an anchored panel.
//!
//! Ported from the web kit's `components/date-range-picker` (`engine.ts`, `date-range-picker.css`,
//! `README.md`):
//!
//! - One 12 px field on `surface_2` (web `--mk-surface-3`) holds the two dates in the locale's order
//!   (dd/mm/aaaa in Spanish), a dash and an 8 px calendar button (`date-range-picker.css:15-27,
//!   108-120`). Focus inside draws a 3 px accent ring at 35 % (`:30`); invalid draws a 2 px error
//!   ring and the reason below (`:34,143`).
//! - The button opens the panel (a [`Popover`]: it grows out of the button and its content flows in
//!   with `FlowIn::menu()`, `engine.ts:289`). Two months from 680 px of window, one below
//!   (`engine.ts:262`). Optional preset chips sit above the calendar (`css:150-165`).
//! - Typing two complete dates validates them (`engine.ts:219-228`): an end before the start, a day
//!   out of `min`/`max` or a range crossing an unavailable day marks the field invalid and explains
//!   why; the field shakes once when focus leaves it (`engine.ts:231-233`, `shake` 4 px, 0.5 s).
//!   Only valid ranges are reported.
//! - Picking in the calendar fills both fields (the digits roll), keeps the panel while the band
//!   draws plus [`SETTLE`], then folds it back and returns the focus to the button; touching the
//!   panel meanwhile keeps it open (`engine.ts:255-274`). A preset applies and closes at once.
//! - `Esc` or a press outside closes the panel and the focus goes back to the button.
//!
//! The week starts on Monday (`firstDay` is not passed to the web range-calendar, whose default is
//! `1`, `range-calendar/engine.ts:84`), for every locale including `es`.
//!
//! ```ignore
//! let picker = cx.new(|cx| DateRangePicker::new("viaje", theme, cx).presets(vec![
//!     DateRangePreset::new("Puente de diciembre", Date::from_ymd(2026, 12, 5), Date::from_ymd(2026, 12, 8)),
//! ]));
//! cx.subscribe(&picker, |this, _, ev: &DateRangePickerEvent, cx| match ev {
//!     DateRangePickerEvent::Changed(range) => this.set_trip(*range, cx),
//! });
//! ```

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, BoxShadow, Context, ElementId, Entity, EventEmitter, FocusHandle, Focusable,
    IntoElement, ParentElement, Render, Rgba, SharedString, Subscription, Window, div, point,
    prelude::*, px,
};
use mk_theme::Theme;

use crate::dates::{Date, DateRange, DayRules, is_pickable, is_spanish, range_is_pickable};
use crate::focus;
use crate::motion::{self, DISABLED_OPACITY, SHAKE_AMPLITUDE};
use crate::popover::{Placement, Popover};
use crate::press_wiring::{ButtonRoot, Press};
use crate::range_calendar::{RangeCalendar, RangeCalendarEvent, band_duration};
use crate::segment_field::{
    SegmentField, SegmentFieldModel, SegmentFieldState, SegmentKind, SegmentType, SegmentValues,
};

/// Seconds the picked range stays in view after its band has drawn (`SETTLE = 0.35`,
/// `date-range-picker/engine.ts:62`).
pub const SETTLE: Duration = Duration::from_millis(350);
/// Window width from which the panel shows two months (`matchMedia('(min-width: 680px)')`,
/// `engine.ts:262`).
pub const WIDE_FROM: f32 = 680.0;
/// Field corner radius (`date-range-picker.css:25`).
pub const FIELD_RADIUS: f32 = 12.0;
/// Field minimum height (`min-height: 2.75rem`, `css:21`).
pub const FIELD_HEIGHT: f32 = 44.0;
/// Calendar button side (`2.25rem`, `css:109-110`) and radius (`css:114`).
pub const BUTTON_SIZE: f32 = 36.0;
pub const BUTTON_RADIUS: f32 = 8.0;
/// Focus-within ring (`0 0 0 3px` accent at 35 %, `css:30`) and error ring (`2px`, `css:34`).
pub const FOCUS_RING: f32 = 3.0;
pub const ERROR_RING: f32 = 2.0;
/// Preset chip: `min-height 2rem`, `0 .8rem` padding, 8 px radius, 13 px text (`css:150-165`).
pub const CHIP_HEIGHT: f32 = 32.0;
pub const CHIP_PAD: f32 = 12.8;
pub const CHIP_RADIUS: f32 = 8.0;
pub const CHIP_GAP: f32 = 6.4;
/// Panel corner radius (`--mk-dialog-radius: 20px`, `css:139`).
pub const PANEL_RADIUS: f32 = 20.0;
/// Space between the group and the error text (`margin: .4rem 0 0`, `css:130`).
pub const ERROR_GAP: f32 = 6.4;

/// Why the typed range is not valid (`ERRORS`, `engine.ts:46-50`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateRangeError {
    /// The end is before the start.
    Order,
    /// A date outside `min` / `max`.
    Bounds,
    /// The range crosses an unavailable day.
    Blocked,
}

impl DateRangeError {
    /// The message under the field (Spanish for `es`, English otherwise).
    pub fn message(self, locale: &str) -> &'static str {
        let es = is_spanish(locale);
        match (self, es) {
            (Self::Order, true) => "La fecha de fin es anterior a la de inicio",
            (Self::Bounds, true) => "Fecha fuera del rango permitido",
            (Self::Blocked, true) => "El rango incluye días no disponibles",
            (Self::Order, false) => "The end date is before the start date",
            (Self::Bounds, false) => "Date outside the allowed range",
            (Self::Blocked, false) => "The range includes unavailable days",
        }
    }
}

/// A shortcut chip above the calendar.
#[derive(Clone, Debug)]
pub struct DateRangePreset {
    pub label: SharedString,
    pub start: Date,
    pub end: Date,
}

impl DateRangePreset {
    pub fn new(label: impl Into<SharedString>, start: Date, end: Date) -> Self {
        Self {
            label: label.into(),
            start,
            end,
        }
    }
}

/// What a [`DateRangePicker`] reports (`onChange`: only valid ranges, or `None` when cleared).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateRangePickerEvent {
    Changed(Option<DateRange>),
}

/// The pure validation of a typed range (`check`, `engine.ts:196-202`).
pub fn check_range(
    range: DateRange,
    min: Option<Date>,
    max: Option<Date>,
    unavailable: &[Date],
) -> Option<DateRangeError> {
    if range.end < range.start {
        return Some(DateRangeError::Order);
    }
    let blocked = |day: Date| unavailable.contains(&day);
    let bounds = DayRules {
        min,
        max,
        is_unavailable: None,
    };
    if !is_pickable(range.start, &bounds) || !is_pickable(range.end, &bounds) {
        return Some(DateRangeError::Bounds);
    }
    let rules = DayRules {
        min,
        max,
        is_unavailable: Some(&blocked),
    };
    if !range_is_pickable(range, &rules) {
        return Some(DateRangeError::Blocked);
    }
    None
}

/// A complete date from the segments, or `None` (`dateOf`, `engine.ts:68-75`).
pub fn date_of(values: &SegmentValues) -> Option<Date> {
    let day = values.get(SegmentType::Day)?;
    let month = values.get(SegmentType::Month)?;
    let year = values.get(SegmentType::Year)?;
    Date::new(
        year as i32,
        u8::try_from(month).ok()?,
        u8::try_from(day).ok()?,
    )
}

fn segments_of(date: Option<Date>) -> SegmentValues {
    SegmentValues::from_pairs([
        (SegmentType::Day, date.map(|d| u32::from(d.day()))),
        (SegmentType::Month, date.map(|d| u32::from(d.month()))),
        (SegmentType::Year, date.map(|d| d.year().max(0) as u32)),
    ])
}

/// The date-range-picker entity. See the [module docs](crate::date_range_picker).
pub struct DateRangePicker {
    id: SharedString,
    theme: Theme,
    locale: SharedString,
    first_day: u8,
    today: Date,
    min: Option<Date>,
    max: Option<Date>,
    unavailable: Vec<Date>,
    presets: Vec<DateRangePreset>,
    disabled: bool,
    value: Option<DateRange>,
    start: Rc<RefCell<SegmentFieldState>>,
    end: Rc<RefCell<SegmentFieldState>>,
    calendar: Option<Entity<RangeCalendar>>,
    calendar_months: usize,
    _calendar_sub: Option<Subscription>,
    open: bool,
    focus_calendar: bool,
    closing_at: Option<Instant>,
    error: Option<DateRangeError>,
    shook_at: Option<Instant>,
    was_focused: bool,
    button_focus: Option<FocusHandle>,
    start_focus: FocusHandle,
    end_focus: FocusHandle,
}

impl EventEmitter<DateRangePickerEvent> for DateRangePicker {}

impl DateRangePicker {
    pub fn new(id: impl Into<SharedString>, theme: Theme, cx: &mut Context<Self>) -> Self {
        let model = || SegmentFieldModel::new(SegmentKind::Date, "es", None, false);
        Self {
            id: id.into(),
            theme,
            locale: SharedString::new_static("es"),
            first_day: 1,
            today: crate::dates::today_utc(),
            min: None,
            max: None,
            unavailable: Vec::new(),
            presets: Vec::new(),
            disabled: false,
            value: None,
            start: SegmentFieldState::shared(model()),
            end: SegmentFieldState::shared(model()),
            calendar: None,
            calendar_months: 0,
            _calendar_sub: None,
            open: false,
            focus_calendar: false,
            closing_at: None,
            error: None,
            shook_at: None,
            was_focused: false,
            button_focus: None,
            start_focus: cx.focus_handle().tab_stop(true),
            end_focus: cx.focus_handle().tab_stop(true),
        }
    }

    // ----- builders ------------------------------------------------------------------------

    pub fn value(mut self, range: Option<DateRange>) -> Self {
        self.value = range.map(DateRange::ordered);
        self.fill();
        self
    }

    /// Orders the segments (`es`: dd/mm/aaaa, `en-US`: mm/dd/yyyy) and names the errors.
    pub fn locale(mut self, locale: impl Into<SharedString>) -> Self {
        self.locale = locale.into();
        let model =
            || SegmentFieldModel::new(SegmentKind::Date, self.locale.to_string(), None, false);
        self.start = SegmentFieldState::shared(model());
        self.end = SegmentFieldState::shared(model());
        self.fill();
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

    /// First weekday of the calendar, Sunday = 0 (default `1`, Monday, as the web).
    pub fn first_day(mut self, first_day: u8) -> Self {
        self.first_day = first_day;
        self
    }

    pub fn with_today(mut self, today: Date) -> Self {
        self.today = today;
        self
    }

    pub fn presets(mut self, presets: Vec<DateRangePreset>) -> Self {
        self.presets = presets;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        if self.theme != theme {
            self.theme = theme;
            if let Some(calendar) = &self.calendar {
                calendar.update(cx, |calendar, cx| calendar.set_theme(theme, cx));
            }
            cx.notify();
        }
    }

    // ----- state ---------------------------------------------------------------------------

    pub fn value_range(&self) -> Option<DateRange> {
        self.value
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The reason the typed range is invalid, if it is.
    pub fn error(&self) -> Option<DateRangeError> {
        self.error
    }

    /// The text of the start and end fields (`dd/mm/aaaa`), for hosts and tests.
    pub fn field_values(&self) -> (SegmentValues, SegmentValues) {
        (
            self.start.borrow().model.values(),
            self.end.borrow().model.values(),
        )
    }

    /// Sets the range from outside (no event, like the web `setValue`).
    pub fn set_value(&mut self, range: Option<DateRange>, cx: &mut Context<Self>) {
        self.value = range.map(DateRange::ordered);
        self.fill();
        self.error = None;
        self.sync_calendar(false, cx);
        cx.notify();
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        if self.disabled || self.open {
            return;
        }
        // The calendar shows the range (or today) before the panel is placed; a half-picked range
        // is dropped (`engine.ts:300`).
        self.sync_calendar(true, cx);
        if let Some(calendar) = &self.calendar {
            let day = self.start_day();
            calendar.update(cx, |calendar, cx| calendar.focus_day(day, false, cx));
        }
        self.open = true;
        self.focus_calendar = true;
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        self.open = false;
        self.closing_at = None;
        self.focus_calendar = false;
        cx.notify();
    }

    // ----- internals -----------------------------------------------------------------------

    fn start_day(&self) -> Date {
        self.value.map_or(self.today, |range| range.start)
    }

    fn fill(&mut self) {
        self.start
            .borrow_mut()
            .set_values(&segments_of(self.value.map(|range| range.start)));
        self.end
            .borrow_mut()
            .set_values(&segments_of(self.value.map(|range| range.end)));
    }

    /// Points the calendar at the value; `force` also drops a half-picked range.
    fn sync_calendar(&mut self, force: bool, cx: &mut Context<Self>) {
        let value = self.value;
        if let Some(calendar) = &self.calendar {
            calendar.update(cx, |calendar, cx| {
                if force || calendar.value_range() != value {
                    calendar.set_value(value, false, cx);
                }
            });
        }
    }

    fn commit(&mut self, range: Option<DateRange>, fill: bool, cx: &mut Context<Self>) {
        let same = self.value == range;
        self.value = range;
        if fill {
            self.fill();
            self.error = None;
        }
        if same {
            return;
        }
        self.sync_calendar(false, cx);
        cx.emit(DateRangePickerEvent::Changed(range));
        cx.notify();
    }

    /// Typing: validate as soon as both dates are complete; report only a new valid range.
    fn typed(&mut self, cx: &mut Context<Self>) {
        let start = date_of(&self.start.borrow().model.values());
        let end = date_of(&self.end.borrow().model.values());
        let (Some(start), Some(end)) = (start, end) else {
            self.error = None;
            cx.notify();
            return;
        };
        let range = DateRange { start, end };
        self.error = check_range(range, self.min, self.max, &self.unavailable);
        if self.error.is_none() {
            self.commit(Some(range), false, cx);
        }
        cx.notify();
    }

    fn on_calendar(&mut self, range: DateRange, cx: &mut Context<Self>) {
        self.commit(Some(range), true, cx);
        if motion::reduced_motion() {
            self.close(cx);
        } else {
            let settle = band_duration(range.len() as usize) + SETTLE;
            self.closing_at = Some(motion::now() + settle);
        }
        cx.notify();
    }

    fn ensure_calendar(&mut self, wide: bool, cx: &mut Context<Self>) -> Entity<RangeCalendar> {
        let months = if wide { 2 } else { 1 };
        if let Some(calendar) = &self.calendar
            && self.calendar_months == months
        {
            return calendar.clone();
        }
        let theme = self.theme;
        let (value, min, max, today, first_day) =
            (self.value, self.min, self.max, self.today, self.first_day);
        let unavailable = self.unavailable.clone();
        let locale = self.locale.clone();
        let id = SharedString::from(format!("{}-calendar", self.id));
        let calendar = cx.new(|cx| {
            RangeCalendar::new(id, theme, cx)
                .visible_months(months)
                .first_day(first_day)
                .locale(locale)
                .min(min)
                .max(max)
                .unavailable(unavailable)
                .with_today(today)
                .value(value)
        });
        self._calendar_sub = Some(cx.subscribe(
            &calendar,
            |this, _, event: &RangeCalendarEvent, cx| {
                if let RangeCalendarEvent::Changed(range) = event {
                    this.on_calendar(*range, cx);
                }
            },
        ));
        self.calendar_months = months;
        self.calendar = Some(calendar.clone());
        calendar
    }

    fn chip(
        &self,
        index: usize,
        preset: &DateRangePreset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let id = ElementId::from(SharedString::from(format!("{}-preset-{index}", self.id)));
        let handle = focus::handle(window, cx, &id);
        let press = Press::new(window, cx, &id, true);
        let this = cx.entity();
        let (start, end) = (preset.start, preset.end);
        let el = div()
            .id(id.clone())
            .min_h(px(CHIP_HEIGHT))
            .px(px(CHIP_PAD))
            .flex()
            .flex_none()
            .items_center()
            .rounded(px(CHIP_RADIUS))
            .bg(c.surface_2)
            .text_color(c.text)
            .text_size(px(13.0))
            .font_family(ty.ui_family)
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(move |s| s.bg(c.surface_3))
            .child(preset.label.clone())
            .on_click(move |_, _, cx| {
                this.update(cx, |picker, cx| {
                    // A preset applies and closes at once, like a menu option (`engine.ts:315`).
                    picker.commit(Some(DateRange { start, end }), true, cx);
                    picker.close(cx);
                });
            });
        press.finish(
            el,
            ButtonRoot {
                id: &id,
                focus: Some(handle),
                ring_radius: CHIP_RADIUS,
                ring_color: self.theme.focus_ring(),
            },
            window,
        )
    }
}

impl Render for DateRangePicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::ensure_init(cx);
        let theme = self.theme;
        let c = theme.colors;
        let ty = theme.typography;
        let this = cx.entity();
        let wide = f32::from(window.viewport_size().width) >= WIDE_FROM;
        let calendar = self.ensure_calendar(wide, cx);

        let start_id = SharedString::from(format!("{}-start", self.id));
        let end_id = SharedString::from(format!("{}-end", self.id));
        let button_id = ElementId::from(SharedString::from(format!("{}-button", self.id)));
        let start_handle = self.start_focus.clone();
        let end_handle = self.end_focus.clone();
        let button_handle = focus::handle(window, cx, &button_id);
        self.button_focus = Some(button_handle.clone());

        // The panel folds back once the picked range has been seen (`engine.ts:269-273`).
        if let Some(at) = self.closing_at {
            if motion::now() >= at {
                self.closing_at = None;
                self.open = false;
                window.focus(&button_handle);
            } else {
                motion::request_frame(window);
            }
        }
        if self.open && self.focus_calendar {
            // One frame later: the popover remembers who had the focus when it opened.
            self.focus_calendar = false;
            let target = calendar.read(cx).focus_handle(cx);
            window.on_next_frame(move |window, _| window.focus(&target));
        }

        // The shake waits until focus leaves the field, so it never fires mid-typing
        // (`engine.ts:231-233`).
        let focused = start_handle.is_focused(window)
            || end_handle.is_focused(window)
            || button_handle.is_focused(window);
        if self.was_focused && !focused && self.error.is_some() {
            self.shook_at = Some(motion::now());
        }
        self.was_focused = focused;

        let disabled = self.disabled;
        let make_field =
            |id: SharedString, state: &Rc<RefCell<SegmentFieldState>>, handle: FocusHandle| {
                let this = this.clone();
                SegmentField::new(id, &theme, state.clone())
                    .focus_handle(handle)
                    .embedded(true)
                    .disabled(disabled)
                    .on_change(move |_, _, cx| {
                        this.update(cx, |picker, cx| picker.typed(cx));
                    })
            };

        // The calendar button (web `[data-mk-range-button]`).
        let press = Press::new(window, cx, &button_id, !disabled);
        let toggle = this.clone();
        let button = div()
            .id(button_id.clone())
            .size(px(BUTTON_SIZE))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(BUTTON_RADIUS))
            // Web `--mk-surface-1` is `surface_0`.
            .bg(c.surface_0)
            .text_color(c.text)
            .when(!disabled, |d| d.cursor_pointer())
            .child(mk_icons::icon_in(
                mk_icons::IconSet::Stroke,
                mk_icons::Icon::Calendar,
                20.0,
                c.text,
            ))
            .when(!disabled, |d| {
                d.on_click(move |_, _, cx| {
                    toggle.update(cx, |picker, cx| {
                        if picker.open {
                            picker.close(cx);
                        } else {
                            picker.open(cx);
                        }
                    });
                })
            });
        let button = press.finish(
            button,
            ButtonRoot {
                id: &button_id,
                focus: (!disabled).then(|| button_handle.clone()),
                ring_radius: BUTTON_RADIUS,
                ring_color: theme.focus_ring(),
            },
            window,
        );

        // Panel: presets, then the calendar (the web draws them in one dialog, no gap between).
        let months = if wide { 2.0 } else { 1.0 };
        let panel_width = months * 7.0 * crate::range_calendar::RANGE_DAY
            + (months - 1.0) * crate::range_calendar::MONTH_GAP
            + 24.0;
        let dismiss = this.clone();
        let cancel_a = this.clone();
        let cancel_b = this.clone();
        let mut popover = Popover::new(format!("{}-popover", self.id), &theme)
            .open(self.open)
            .placement(Placement::BottomEnd)
            .width(panel_width)
            .padding(0.0)
            .esc_interceptor(true)
            .on_dismiss(move |window, cx| {
                dismiss.update(cx, |picker, cx| {
                    if picker.open
                        && let Some(handle) = picker.button_focus.clone()
                    {
                        window.focus(&handle);
                    }
                    picker.close(cx);
                });
            })
            .trigger(button);
        if !self.presets.is_empty() {
            let mut chips = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(CHIP_GAP))
                .px(px(12.0))
                .pt(px(12.0))
                // The calendar carries its own 12 px padding; the web has no gap between them.
                .mb(px(-12.0));
            let presets = self.presets.clone();
            for (index, preset) in presets.iter().enumerate() {
                chips = chips.child(self.chip(index, preset, window, cx));
            }
            popover = popover.child(chips.into_any_element());
        }
        // Touching the panel while a picked range settles keeps it open (`engine.ts:277-278`).
        let calendar_host = div()
            .w_full()
            .capture_any_mouse_down(move |_, _, cx| {
                cancel_a.update(cx, |picker, _| picker.closing_at = None);
            })
            .capture_key_down(move |_, _, cx| {
                cancel_b.update(cx, |picker, _| picker.closing_at = None);
            })
            .child(calendar);
        popover = popover.child(calendar_host.into_any_element());

        let ring = if self.error.is_some() {
            Some((c.error, ERROR_RING))
        } else if focused {
            Some((
                Rgba {
                    a: 0.35,
                    ..c.accent
                },
                FOCUS_RING,
            ))
        } else {
            None
        };
        let group = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(5.6))
            .min_h(px(FIELD_HEIGHT))
            .py(px(4.0))
            .pr(px(4.0))
            .pl(px(12.0))
            .rounded(px(FIELD_RADIUS))
            // Web `--mk-surface-3` is `surface_2`.
            .bg(c.surface_2)
            .text_color(c.text)
            .font_family(ty.ui_family)
            .when(disabled, |d| d.opacity(DISABLED_OPACITY))
            .when_some(ring, |d, (color, spread)| {
                d.shadow(vec![BoxShadow {
                    color: color.into(),
                    offset: point(px(0.0), px(0.0)),
                    blur_radius: px(0.0),
                    spread_radius: px(spread),
                }])
            })
            .child(make_field(start_id, &self.start, start_handle))
            .child(div().text_color(c.muted).child("–"))
            .child(make_field(end_id, &self.end, end_handle))
            .child(popover);
        let group = motion::shake(group, self.shook_at, SHAKE_AMPLITUDE);

        let mut root = div()
            .id(ElementId::from(self.id.clone()))
            .flex()
            .flex_col()
            .child(group);
        if let Some(error) = self.error {
            root = root.child(
                div()
                    .mt(px(ERROR_GAP))
                    .text_color(c.error)
                    .text_size(px(13.0))
                    .font_family(ty.ui_family)
                    .child(error.message(self.locale.as_ref())),
            );
        }
        root
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use gpui::{TestAppContext, VisualTestContext};

    use super::*;
    use crate::motion::SHAKE_DURATION;
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{click_id, open_window};

    fn d(year: i32, month: u8, day: u8) -> Date {
        Date::from_ymd(year, month, day)
    }

    struct Host {
        picker: Entity<DateRangePicker>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().p(px(24.0)).w(px(420.0)).child(self.picker.clone())
        }
    }

    fn host(cx: &mut TestAppContext) -> (Entity<DateRangePicker>, &mut VisualTestContext) {
        let (view, vcx) = open_window(cx, |_, cx| Host {
            picker: cx.new(|cx| {
                DateRangePicker::new("drp", Theme::dark(), cx)
                    .with_today(d(2026, 12, 1))
                    .unavailable([d(2026, 12, 20)])
                    .presets(vec![DateRangePreset::new(
                        "Puente",
                        d(2026, 12, 5),
                        d(2026, 12, 8),
                    )])
            }),
        });
        let picker = view.read_with(vcx, |host, _| host.picker.clone());
        (picker, vcx)
    }

    fn type_range(
        picker: &Entity<DateRangePicker>,
        vcx: &mut VisualTestContext,
        start: Date,
        end: Date,
    ) {
        picker.update(vcx, |p, cx| {
            p.start
                .borrow_mut()
                .model
                .set_values(&segments_of(Some(start)));
            p.end.borrow_mut().model.set_values(&segments_of(Some(end)));
            p.typed(cx);
        });
    }

    #[test]
    fn validation_orders_bounds_and_blocked_days() {
        let range = |a: Date, b: Date| DateRange { start: a, end: b };
        let blocked = [d(2026, 12, 20)];
        assert_eq!(
            check_range(range(d(2026, 12, 9), d(2026, 12, 5)), None, None, &blocked),
            Some(DateRangeError::Order)
        );
        assert_eq!(
            check_range(
                range(d(2026, 11, 1), d(2026, 12, 5)),
                Some(d(2026, 11, 10)),
                None,
                &blocked
            ),
            Some(DateRangeError::Bounds)
        );
        assert_eq!(
            check_range(
                range(d(2026, 12, 18), d(2026, 12, 22)),
                None,
                None,
                &blocked
            ),
            Some(DateRangeError::Blocked)
        );
        assert_eq!(
            check_range(range(d(2026, 12, 5), d(2026, 12, 8)), None, None, &blocked),
            None
        );
        assert_eq!(
            DateRangeError::Order.message("es"),
            "La fecha de fin es anterior a la de inicio"
        );
    }

    #[test]
    fn dates_come_from_complete_segments_only() {
        assert_eq!(
            date_of(&segments_of(Some(d(2026, 2, 28)))),
            Some(d(2026, 2, 28))
        );
        assert_eq!(date_of(&segments_of(None)), None);
        let impossible = SegmentValues::from_pairs([
            (SegmentType::Day, Some(30)),
            (SegmentType::Month, Some(2)),
            (SegmentType::Year, Some(2026)),
        ]);
        assert_eq!(date_of(&impossible), None);
    }

    #[test]
    fn web_constants_match() {
        assert_eq!(SETTLE, Duration::from_millis(350));
        assert_eq!(WIDE_FROM, 680.0);
        assert_eq!(FIELD_RADIUS, 12.0);
        assert_eq!(BUTTON_SIZE, 36.0);
        assert_eq!(BUTTON_RADIUS, 8.0);
        assert_eq!(PANEL_RADIUS, 20.0);
    }

    #[gpui::test]
    fn typing_validates_and_reports_only_valid_ranges(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (picker, vcx) = host(cx);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sink = seen.clone();
        vcx.update(|_, cx| {
            cx.subscribe(&picker, move |_, event: &DateRangePickerEvent, _| {
                sink.borrow_mut().push(*event);
            })
            .detach();
        });
        type_range(&picker, vcx, d(2026, 12, 9), d(2026, 12, 5));
        assert_eq!(
            picker.read_with(vcx, |p, _| p.error()),
            Some(DateRangeError::Order)
        );
        assert!(seen.borrow().is_empty());
        type_range(&picker, vcx, d(2026, 12, 18), d(2026, 12, 22));
        assert_eq!(
            picker.read_with(vcx, |p, _| p.error()),
            Some(DateRangeError::Blocked)
        );
        type_range(&picker, vcx, d(2026, 12, 5), d(2026, 12, 8));
        assert_eq!(picker.read_with(vcx, |p, _| p.error()), None);
        let want = DateRange {
            start: d(2026, 12, 5),
            end: d(2026, 12, 8),
        };
        assert_eq!(picker.read_with(vcx, |p, _| p.value_range()), Some(want));
        assert_eq!(
            *seen.borrow(),
            vec![DateRangePickerEvent::Changed(Some(want))]
        );
        render_frame(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn button_opens_and_a_pick_fills_both_fields_and_closes(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (picker, vcx) = host(cx);
        click_id(vcx, "drp-button");
        render_frame(vcx);
        assert!(picker.read_with(vcx, |p, _| p.is_open()));
        click_id(vcx, "2026-12-10");
        click_id(vcx, "2026-12-14");
        let want = DateRange {
            start: d(2026, 12, 10),
            end: d(2026, 12, 14),
        };
        assert_eq!(picker.read_with(vcx, |p, _| p.value_range()), Some(want));
        // Reduced motion: it closes as soon as the range is picked.
        assert!(!picker.read_with(vcx, |p, _| p.is_open()));
        let (start, end) = picker.read_with(vcx, |p, _| p.field_values());
        assert_eq!(date_of(&start), Some(want.start));
        assert_eq!(date_of(&end), Some(want.end));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn a_pick_keeps_the_panel_while_the_band_draws_and_settles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (picker, vcx) = host(cx);
        click_id(vcx, "drp-button");
        settle(vcx);
        click_id(vcx, "2026-12-10");
        click_id(vcx, "2026-12-12");
        assert!(picker.read_with(vcx, |p, _| p.is_open()));
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "the settle waits with frames");
        // Band (<= 0.35 s) + SETTLE (0.35 s): still open at 0.5 s, folded after 1.1 s.
        advance(Duration::from_millis(500));
        render_frame(vcx);
        assert!(picker.read_with(vcx, |p, _| p.is_open()));
        advance(Duration::from_millis(600));
        render_frame(vcx);
        assert!(!picker.read_with(vcx, |p, _| p.is_open()));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn a_preset_applies_and_closes_at_once(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (picker, vcx) = host(cx);
        click_id(vcx, "drp-button");
        render_frame(vcx);
        click_id(vcx, "drp-preset-0");
        assert_eq!(
            picker.read_with(vcx, |p, _| p.value_range()),
            Some(DateRange {
                start: d(2026, 12, 5),
                end: d(2026, 12, 8)
            })
        );
        assert!(!picker.read_with(vcx, |p, _| p.is_open()));
    }

    #[gpui::test]
    fn escape_closes_the_panel(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (picker, vcx) = host(cx);
        click_id(vcx, "drp-button");
        render_frame(vcx);
        assert!(picker.read_with(vcx, |p, _| p.is_open()));
        crate::testing::press(vcx, "escape");
        assert!(!picker.read_with(vcx, |p, _| p.is_open()));
    }

    #[gpui::test]
    fn the_field_shakes_once_when_focus_leaves_while_invalid(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (picker, vcx) = host(cx);
        settle(vcx);
        assert_idle(vcx);
        click_id(vcx, "drp-start");
        render_frame(vcx);
        assert!(picker.read_with(vcx, |p, _| p.was_focused), "start focused");
        type_range(&picker, vcx, d(2026, 12, 9), d(2026, 12, 5));
        render_frame(vcx);
        assert!(picker.read_with(vcx, |p, _| p.shook_at.is_none()));
        vcx.update(|window, _| window.blur());
        render_frame(vcx);
        assert!(picker.read_with(vcx, |p, _| p.shook_at.is_some()));
        advance(SHAKE_DURATION + Duration::from_millis(50));
        settle(vcx);
        assert_idle(vcx);
    }
}
