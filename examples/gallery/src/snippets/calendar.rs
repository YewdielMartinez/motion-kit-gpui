//! Snippets of the `calendar` page (compile-checked; see `snippets/mod.rs`).

use gpui::{AppContext as _, Context, Entity};
use mk_theme::Theme;
use mk_ui::dates::Date;
use mk_ui::{
    Calendar, CalendarEntry, CalendarEntryStatus, CalendarEvent, RangeCalendar, RangeCalendarEvent,
};

use super::Settings;

fn calendar_example(theme: Theme, today: Date, cx: &mut Context<Settings>) -> Entity<Calendar> {
    // [calendar]
    let calendar = cx.new(|cx| {
        Calendar::new("agenda", theme, cx).events([
            CalendarEntry::new("review", "Revisión", today.add_days(1)).time("10:00"),
            CalendarEntry::new("launch", "Lanzamiento", today.add_days(3))
                .end(today.add_days(5))
                .all_day(true),
            CalendarEntry::new("done", "Informe", today.add_days(-2))
                .status(CalendarEntryStatus::Done),
        ])
    });
    cx.subscribe(&calendar, |_this, _calendar, event: &CalendarEvent, _cx| {
        if let CalendarEvent::Selected(_day) = event {}
    })
    .detach();
    // [/]
    calendar
}

fn range_example(
    theme: Theme,
    today: Date,
    cx: &mut Context<Settings>,
) -> Entity<RangeCalendar> {
    // [range-calendar]
    let range = cx.new(|cx| {
        RangeCalendar::new("stay", theme, cx)
            .visible_months(2)
            .min(Some(today))
            .unavailable([today.add_days(4)])
    });
    cx.subscribe(&range, |_this, _range, event: &RangeCalendarEvent, _cx| {
        if let RangeCalendarEvent::Changed(_range) = event {
        }
    })
    .detach();
    // [/]
    range
}
