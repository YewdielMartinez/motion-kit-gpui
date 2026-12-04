//! Pure calendar-date helpers shared by the calendar, date-range and segmented-field
//! primitives.
//!
//! Ported from the web kit's `core/dates.ts` and `core/date-range.ts` (`packages/motion-kit/src`),
//! **without external crates**: the web builds on JavaScript's `Date`, here on a small, explicit
//! proleptic-Gregorian calendar (days are compared by their `YYYY-MM-DD` key). Everything works on
//! local *day numbers* — no time zones, no clock.
//!
//! - [`Date`]: a validated year/month/day with chronological [`Ord`].
//! - Month grids: [`start_of_week`], [`week_days`], [`month_weeks`], [`days_in_month`].
//! - Arithmetic: [`Date::add_days`], [`Date::add_months`] (the same day clamped to the month's
//!   length, `2024-01-31 + 1 mes → 2024-02-29`).
//! - Ranges: [`DateRange`], [`to_range`], [`is_pickable`] / [`range_is_pickable`] / [`pick_day`].
//! - Names in Spanish and English (`es` / `en`), long, short and narrow.

use std::fmt;
use std::str::FromStr;

/// A calendar day, validated (month `1..=12`, day within the month).
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Date {
    year: i32,
    month: u8,
    day: u8,
}

impl Date {
    /// The date when it exists in the proleptic Gregorian calendar.
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        (month != 0 && month <= 12 && day != 0 && day <= days_in_month(year, month))
            .then_some(Self { year, month, day })
    }

    /// Same as [`Date::new`] but panics on an invalid date (tests and constant tables).
    #[track_caller]
    pub fn from_ymd(year: i32, month: u8, day: u8) -> Self {
        Self::new(year, month, day)
            .unwrap_or_else(|| panic!("invalid date {year:04}-{month:02}-{day:02}"))
    }

    pub const fn year(self) -> i32 {
        self.year
    }
    pub const fn month(self) -> u8 {
        self.month
    }
    pub const fn day(self) -> u8 {
        self.day
    }

    /// The first day of this date's month.
    pub fn start_of_month(self) -> Self {
        Self { day: 1, ..self }
    }

    /// The last day of this date's month.
    pub fn end_of_month(self) -> Self {
        Self {
            day: days_in_month(self.year, self.month),
            ..self
        }
    }

    /// `days` later (`negative` goes back), rolling over months and years.
    pub fn add_days(self, days: i32) -> Self {
        if days >= 0 {
            (0..days).fold(self, |date, _| next_day(date))
        } else {
            (0..days.unsigned_abs()).fold(self, |date, _| previous_day(date))
        }
    }

    /// The same day number in the target month, clamped to that month's length.
    pub fn add_months(self, months: i32) -> Self {
        let absolute = self.year * 12 + i32::from(self.month) - 1 + months;
        let year = absolute.div_euclid(12);
        let month = (absolute.rem_euclid(12) + 1) as u8;
        Self {
            year,
            month,
            day: self.day.min(days_in_month(year, month)),
        }
    }

    /// `YYYY-MM-DD` of the local day (zero-padded).
    pub fn day_key(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// Sunday = 0 through Saturday = 6.
    pub fn weekday(self) -> u8 {
        weekday_of(self)
    }

    /// The proleptic-Gregorian day `days` after 1970-01-01 (negative goes before).
    pub fn from_days_since_epoch(days: i32) -> Self {
        // Howard Hinnant's `civil_from_days`: shift the epoch to 0000-03-01 so the leap day is
        // the last of the year and the 400-year cycle divides evenly.
        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = mp + if mp < 10 { 3 } else { -9 };
        let year = y + i32::from(month <= 2);
        Self {
            year,
            month: month as u8,
            day: day as u8,
        }
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.day_key())
    }
}

impl FromStr for Date {
    type Err = ();

    /// Strict `YYYY-MM-DD` (the format [`Date::day_key`] writes).
    fn from_str(input: &str) -> Result<Self, Self::Err> {
        parse_date(input).ok_or(())
    }
}

/// Strict `YYYY-MM-DD` (four-digit year, two-digit month and day), or `None`.
pub fn parse_date(input: &str) -> Option<Date> {
    let mut parts = input.trim().split('-');
    let (Some(y), Some(m), Some(d)) = (parts.next(), parts.next(), parts.next()) else {
        return None;
    };
    if parts.next().is_some() || y.len() != 4 || m.len() != 2 || d.len() != 2 {
        return None;
    }
    Date::new(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)
}

/// Alias of [`parse_date`] (the web's `toDate` for string input).
pub fn to_date(input: &str) -> Option<Date> {
    parse_date(input)
}

/// Today in UTC: the system clock's unix seconds turned into a calendar day.
///
/// The kit has no time-zone database on purpose (no external crates); demos and tests pass their
/// own day with `with_today`, and apps that need the local day derive it themselves.
pub fn today_utc() -> Date {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0);
    Date::from_days_since_epoch(seconds.div_euclid(86_400) as i32)
}

pub fn start_of_day(date: Date) -> Date {
    date
}
pub fn add_days(date: Date, days: i32) -> Date {
    date.add_days(days)
}
pub fn add_months(date: Date, months: i32) -> Date {
    date.add_months(months)
}
pub fn start_of_month(date: Date) -> Date {
    date.start_of_month()
}
pub fn end_of_month(date: Date) -> Date {
    date.end_of_month()
}

/// Same calendar day.
pub fn same_day(a: Date, b: Date) -> bool {
    a == b
}
/// Same calendar month and year.
pub fn same_month(a: Date, b: Date) -> bool {
    a.year == b.year && a.month == b.month
}

/// `YYYY-MM-DD` of the local day.
pub fn day_key(date: Date) -> String {
    date.day_key()
}

/// The number of days in `month` (`1..=12`) of `year`; `0` for a month outside the range.
pub fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Proleptic Gregorian leap year (`4`, except centuries, except multiples of `400`).
pub const fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// `first_day` is Sunday = 0 through Saturday = 6; anything outside that range falls back to
/// Sunday (the web's `clampFirstDay`).
pub fn clamp_first_day(first_day: i32) -> u8 {
    if (0..=6).contains(&first_day) {
        first_day as u8
    } else {
        0
    }
}

/// The start (Sunday .. Saturday, per `first_day`) of the week that contains `date`.
pub fn start_of_week(date: Date, first_day: u8) -> Date {
    let first_day = clamp_first_day(i32::from(first_day));
    let shift = (weekday_of(date) + 7 - first_day) % 7;
    date.add_days(-i32::from(shift))
}

/// The seven days of `date`'s week, starting on `first_day`.
pub fn week_days(date: Date, first_day: u8) -> [Date; 7] {
    let start = start_of_week(date, first_day);
    std::array::from_fn(|i| start.add_days(i as i32))
}

/// The weeks shown for a month: from the week of the 1st to the week of the last day (4–6 rows of
/// seven days, including the leading/trailing days of the neighbouring months).
pub fn month_weeks(date: Date, first_day: u8) -> Vec<[Date; 7]> {
    let first = start_of_week(date.start_of_month(), first_day);
    let last = Date {
        day: days_in_month(date.year, date.month),
        ..date
    };
    let mut weeks = Vec::new();
    let mut start = first;
    while start <= last {
        weeks.push(std::array::from_fn(|i| start.add_days(i as i32)));
        start = start.add_days(7);
    }
    weeks
}

/// Sunday = 0 .. Saturday = 6 (Sakamoto's method; valid for the Gregorian calendar).
fn weekday_of(date: Date) -> u8 {
    const TABLE: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let mut year = date.year;
    if date.month < 3 {
        year -= 1;
    }
    let sum = year + year.div_euclid(4) - year.div_euclid(100)
        + year.div_euclid(400)
        + TABLE[date.month as usize - 1]
        + i32::from(date.day);
    sum.rem_euclid(7) as u8
}

fn next_day(date: Date) -> Date {
    if date.day < days_in_month(date.year, date.month) {
        Date {
            day: date.day + 1,
            ..date
        }
    } else if date.month < 12 {
        Date {
            year: date.year,
            month: date.month + 1,
            day: 1,
        }
    } else {
        Date {
            year: date.year + 1,
            month: 1,
            day: 1,
        }
    }
}

fn previous_day(date: Date) -> Date {
    if date.day > 1 {
        Date {
            day: date.day - 1,
            ..date
        }
    } else if date.month > 1 {
        let month = date.month - 1;
        Date {
            year: date.year,
            month,
            day: days_in_month(date.year, month),
        }
    } else {
        Date {
            year: date.year - 1,
            month: 12,
            day: 31,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Names

/// How wide a weekday or month name is rendered (`Intl.DateTimeFormatOptions.weekday`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NameWidth {
    Long,
    Short,
    Narrow,
}

pub const MONTH_NAMES_EN: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
pub const MONTH_NAMES_ES: [&str; 12] = [
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
];
pub const MONTH_NAMES_SHORT_EN: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
pub const MONTH_NAMES_SHORT_ES: [&str; 12] = [
    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic",
];
pub const WEEKDAY_NAMES_EN: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
pub const WEEKDAY_NAMES_ES: [&str; 7] = [
    "domingo",
    "lunes",
    "martes",
    "miércoles",
    "jueves",
    "viernes",
    "sábado",
];
pub const WEEKDAY_NAMES_SHORT_EN: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
pub const WEEKDAY_NAMES_SHORT_ES: [&str; 7] = ["dom", "lun", "mar", "mié", "jue", "vie", "sáb"];
pub const WEEKDAY_NAMES_NARROW_EN: [&str; 7] = ["S", "M", "T", "W", "T", "F", "S"];
pub const WEEKDAY_NAMES_NARROW_ES: [&str; 7] = ["D", "L", "M", "X", "J", "V", "S"];

/// `true` when `locale` is Spanish (`es`, `es-MX`, …).
pub fn is_spanish(locale: &str) -> bool {
    locale.to_ascii_lowercase().starts_with("es")
}

/// `true` when `locale` writes dates month first (`en-US`, bare `en`).
pub fn is_month_first(locale: &str) -> bool {
    let tag = locale.replace('_', "-").to_ascii_lowercase();
    let mut parts = tag.split('-');
    let language = parts.next().unwrap_or("");
    let region = parts.next().unwrap_or("");
    language == "en" && (region.is_empty() || region == "us")
}

/// The language's long month name for `month` (`1..=12`), or `None` outside the range.
pub fn month_name(month: u8, locale: &str) -> Option<&'static str> {
    let table = if is_spanish(locale) {
        &MONTH_NAMES_ES
    } else {
        &MONTH_NAMES_EN
    };
    month
        .checked_sub(1)
        .and_then(|i| table.get(i as usize))
        .copied()
}

/// The language's short month name for `month` (`1..=12`), or `None` outside the range.
pub fn month_name_short(month: u8, locale: &str) -> Option<&'static str> {
    let table = if is_spanish(locale) {
        &MONTH_NAMES_SHORT_ES
    } else {
        &MONTH_NAMES_SHORT_EN
    };
    month
        .checked_sub(1)
        .and_then(|i| table.get(i as usize))
        .copied()
}

/// The language's long weekday name for `index` (Sunday = 0).
pub fn weekday_name(index: u8, locale: &str) -> Option<&'static str> {
    weekday_table(locale, NameWidth::Long)
        .get(index as usize)
        .copied()
}

/// The language's seven weekday names in display order, starting on `first_day`
/// (Sunday = 0 .. Saturday = 6). `weekday_names("es-MX", 1, Long)[0] == "lunes"`.
pub fn weekday_names(locale: &str, first_day: u8, width: NameWidth) -> [&'static str; 7] {
    let table = weekday_table(locale, width);
    let first_day = clamp_first_day(i32::from(first_day));
    std::array::from_fn(|i| table[usize::from((first_day + i as u8) % 7)])
}

fn weekday_table(locale: &str, width: NameWidth) -> &'static [&'static str; 7] {
    match (is_spanish(locale), width) {
        (true, NameWidth::Long) => &WEEKDAY_NAMES_ES,
        (true, NameWidth::Short) => &WEEKDAY_NAMES_SHORT_ES,
        (true, NameWidth::Narrow) => &WEEKDAY_NAMES_NARROW_ES,
        (false, NameWidth::Long) => &WEEKDAY_NAMES_EN,
        (false, NameWidth::Short) => &WEEKDAY_NAMES_SHORT_EN,
        (false, NameWidth::Narrow) => &WEEKDAY_NAMES_NARROW_EN,
    }
}

/// `text` with its first character upper-cased (`Intl` month names are lower-case in Spanish).
pub fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

// ---------------------------------------------------------------------------------------------
// Ranges

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DateRange {
    pub start: Date,
    pub end: Date,
}

impl DateRange {
    /// The range with `start <= end`.
    pub fn ordered(self) -> Self {
        if self.start <= self.end {
            self
        } else {
            Self {
                start: self.end,
                end: self.start,
            }
        }
    }

    /// Whether `day` is inside the range (both ends included).
    pub fn contains(self, day: Date) -> bool {
        day >= self.start && day <= self.end
    }

    /// Days from start to end, both included (ordered, so it never under-flows).
    pub fn len(self) -> u32 {
        days_between(self.start, self.end)
    }

    /// A range always contains at least the anchor day, so it is never empty.
    pub fn is_empty(self) -> bool {
        false
    }
}

fn days_between(start: Date, end: Date) -> u32 {
    if start > end {
        return days_between(end, start);
    }
    let mut n = 0;
    let mut day = start;
    while day < end {
        day = next_day(day);
        n += 1;
    }
    n + 1
}

/// An ordered range; `None` when either end is missing.
pub fn to_range(start: Option<Date>, end: Option<Date>) -> Option<DateRange> {
    Some(
        DateRange {
            start: start?,
            end: end?,
        }
        .ordered(),
    )
}

/// `(start_key, end_key)` of the range.
pub fn range_keys(range: DateRange) -> (String, String) {
    (range.start.day_key(), range.end.day_key())
}

/// Whether `day` is in `range` (a missing range contains nothing).
pub fn in_range(day: Date, range: Option<DateRange>) -> bool {
    range.is_some_and(|r| r.contains(day))
}

/// Days from start to end, both included.
pub fn range_length(range: DateRange) -> u32 {
    let range = range.ordered();
    days_between(range.start, range.end)
}

/// Which days can be picked: `min`/`max` bounds and an optional `is_unavailable` predicate.
#[derive(Default)]
pub struct DayRules<'a> {
    pub min: Option<Date>,
    pub max: Option<Date>,
    pub is_unavailable: Option<&'a dyn Fn(Date) -> bool>,
}

/// Whether `day` respects the rules.
pub fn is_pickable(day: Date, rules: &DayRules<'_>) -> bool {
    rules.min.is_none_or(|min| day >= min)
        && rules.max.is_none_or(|max| day <= max)
        && !rules.is_unavailable.is_some_and(|f| f(day))
}

/// Whether every day of `range` can be picked.
pub fn range_is_pickable(range: DateRange, rules: &DayRules<'_>) -> bool {
    let range = range.ordered();
    let mut day = range.start;
    while day <= range.end {
        if !is_pickable(day, rules) {
            return false;
        }
        day = day.add_days(1);
    }
    true
}

/// One click of a two-click range pick.
///
/// Without an anchor, `day` becomes it. With one, the range closes (ordered); if it would cross a
/// day that cannot be picked, `day` becomes the new anchor instead. Clicking the anchor again makes
/// a one-day range.
pub fn pick_day(
    anchor: Option<Date>,
    day: Date,
    rules: &DayRules<'_>,
) -> (Option<Date>, Option<DateRange>) {
    let Some(anchor) = anchor else {
        return (Some(day), None);
    };
    let range = DateRange {
        start: anchor,
        end: day,
    }
    .ordered();
    if !same_day(anchor, day) && !range_is_pickable(range, rules) {
        (Some(day), None)
    } else {
        (None, Some(range))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_ymd(y, m, day)
    }

    #[test]
    fn validation_rejects_impossible_dates() {
        assert!(Date::new(2024, 2, 29).is_some());
        assert!(Date::new(2023, 2, 29).is_none());
        assert!(Date::new(2024, 2, 30).is_none());
        assert!(Date::new(2024, 0, 1).is_none());
        assert!(Date::new(2024, 13, 1).is_none());
        assert!(Date::new(2024, 4, 31).is_none());
        assert!(Date::new(2024, 1, 0).is_none());
    }

    #[test]
    fn leap_years_follow_the_gregorian_rule() {
        assert!(is_leap_year(2024));
        assert!(is_leap_year(2000));
        assert!(!is_leap_year(1900));
        assert!(!is_leap_year(2023));
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2023, 2), 28);
        assert_eq!(days_in_month(2024, 4), 30);
        assert_eq!(days_in_month(2024, 12), 31);
        assert_eq!(days_in_month(2024, 0), 0);
    }

    #[test]
    fn parse_is_strict_round_trip() {
        assert_eq!(parse_date("2024-01-31"), Some(d(2024, 1, 31)));
        assert_eq!(parse_date(" 2024-02-29 "), Some(d(2024, 2, 29)));
        assert_eq!(parse_date("2024-2-9"), None);
        assert_eq!(parse_date("2024-02-30"), None);
        assert_eq!(parse_date("2024-02-29extra"), None);
        assert_eq!("2024-06-07".parse::<Date>(), Ok(d(2024, 6, 7)));
        assert_eq!(d(2024, 6, 7).to_string(), "2024-06-07");
        assert_eq!(day_key(d(9, 1, 2)), "0009-01-02");
    }

    #[test]
    fn add_days_rolls_over_months_and_years() {
        assert_eq!(d(2024, 1, 31).add_days(1), d(2024, 2, 1));
        assert_eq!(d(2024, 2, 28).add_days(1), d(2024, 2, 29));
        assert_eq!(d(2023, 2, 28).add_days(1), d(2023, 3, 1));
        assert_eq!(d(2024, 12, 31).add_days(1), d(2025, 1, 1));
        assert_eq!(d(2024, 1, 1).add_days(-1), d(2023, 12, 31));
        assert_eq!(d(2024, 3, 1).add_days(-1), d(2024, 2, 29));
        assert_eq!(d(2024, 1, 1).add_days(366), d(2025, 1, 1));
        assert_eq!(d(2024, 12, 1).add_days(31), d(2025, 1, 1));
    }

    #[test]
    fn add_months_clamps_the_day() {
        assert_eq!(d(2024, 1, 31).add_months(1), d(2024, 2, 29));
        assert_eq!(d(2023, 1, 31).add_months(1), d(2023, 2, 28));
        assert_eq!(d(2024, 3, 31).add_months(-1), d(2024, 2, 29));
        assert_eq!(d(2024, 5, 31).add_months(-2), d(2024, 3, 31));
        assert_eq!(d(2024, 12, 15).add_months(1), d(2025, 1, 15));
        assert_eq!(d(2024, 12, 15).add_months(-12), d(2023, 12, 15));
        assert_eq!(d(2024, 1, 31).add_months(-13), d(2022, 12, 31));
        assert_eq!(d(2024, 6, 10).add_months(12 * 3), d(2027, 6, 10));
    }

    #[test]
    fn weekdays_match_known_dates() {
        // 2024-09-01 was a Sunday, 2024-09-02 a Monday, 2024-11-23 a Saturday.
        assert_eq!(d(2024, 9, 1).weekday(), 0);
        assert_eq!(d(2024, 9, 2).weekday(), 1);
        assert_eq!(d(2024, 11, 23).weekday(), 6);
        assert_eq!(d(1970, 1, 1).weekday(), 4); // Thursday
        assert_eq!(d(2000, 1, 1).weekday(), 6); // Saturday
        assert_eq!(d(1969, 7, 20).weekday(), 0); // Sunday, Apollo 11
    }

    #[test]
    fn start_of_week_respects_the_first_day() {
        let saturday = d(2024, 11, 23);
        assert_eq!(start_of_week(saturday, 0), d(2024, 11, 17)); // Sunday
        assert_eq!(start_of_week(saturday, 1), d(2024, 11, 18)); // Monday
        assert_eq!(start_of_week(saturday, 6), d(2024, 11, 23)); // Saturday
        assert_eq!(start_of_week(d(2024, 9, 1), 1), d(2024, 8, 26));
        // A first day above six is clamped, not panicking.
        assert_eq!(start_of_week(saturday, 9), start_of_week(saturday, 0));
    }

    #[test]
    fn week_days_are_seven_consecutive_days() {
        let week = week_days(d(2024, 9, 4), 1);
        assert_eq!(week[0], d(2024, 9, 2));
        assert_eq!(week[6], d(2024, 9, 8));
        for pair in week.windows(2) {
            assert_eq!(pair[1], pair[0].add_days(1));
        }
    }

    #[test]
    fn month_grid_covers_the_whole_month() {
        let weeks = month_weeks(d(2024, 9, 15), 1);
        assert_eq!(weeks[0][0], d(2024, 8, 26));
        assert_eq!(weeks.last().unwrap()[6], d(2024, 10, 6));
        assert!(weeks.iter().all(|w| w.len() == 7));
        // September 2024 starts on a Sunday: with Monday first there are 6 rows.
        assert_eq!(weeks.len(), 6);
        // February 2021 (28 days, starts Monday): exactly 4 rows with Monday first.
        let feb = month_weeks(d(2021, 2, 1), 1);
        assert_eq!(feb.len(), 4);
        assert_eq!(feb[0][0], d(2021, 2, 1));
        assert_eq!(feb[3][6], d(2021, 2, 28));
        // Every day of the month appears exactly once.
        let month_days: Vec<Date> = weeks
            .iter()
            .flatten()
            .copied()
            .filter(|x| same_month(*x, d(2024, 9, 1)))
            .collect();
        assert_eq!(month_days.len(), 30);
        assert_eq!(month_days.first(), Some(&d(2024, 9, 1)));
        assert_eq!(month_days.last(), Some(&d(2024, 9, 30)));
    }

    #[test]
    fn comparisons_and_month_boundaries() {
        assert!(d(2024, 1, 1) < d(2024, 1, 2));
        assert!(d(2024, 2, 1) > d(2024, 1, 31));
        assert!(d(2025, 1, 1) > d(2024, 12, 31));
        assert!(same_day(d(2024, 5, 1), d(2024, 5, 1)));
        assert!(!same_day(d(2024, 5, 1), d(2024, 5, 2)));
        assert!(same_month(d(2024, 5, 1), d(2024, 5, 31)));
        assert!(!same_month(d(2024, 5, 1), d(2024, 6, 1)));
    }

    #[test]
    fn ranges_order_measure_and_contain() {
        let a = d(2024, 5, 10);
        let b = d(2024, 5, 8);
        let range = to_range(Some(a), Some(b)).unwrap();
        assert_eq!(range, DateRange { start: b, end: a });
        assert_eq!(range_length(range), 3);
        assert_eq!(DateRange { start: b, end: a }.len(), 3);
        assert!(range.contains(a) && range.contains(b));
        assert!(range.contains(d(2024, 5, 9)));
        assert!(!range.contains(d(2024, 5, 7)));
        // Across a month and a year, counting both ends.
        assert_eq!(
            range_length(DateRange {
                start: d(2023, 12, 30),
                end: d(2024, 1, 2)
            }),
            4
        );
        assert_eq!(
            range_length(DateRange {
                start: d(2024, 1, 1),
                end: d(2024, 3, 1)
            }),
            61 // 31 (Jan) + 29 (Feb) + 1 (Mar)
        );
        assert_eq!(to_range(None, Some(a)), None);
        assert!(in_range(d(2024, 5, 9), Some(range)));
        assert!(!in_range(d(2024, 5, 9), None));
        let (s, e) = range_keys(range);
        assert_eq!((s.as_str(), e.as_str()), ("2024-05-08", "2024-05-10"));
    }

    #[test]
    fn day_rules_bounds_and_unavailable_days() {
        let rules = DayRules {
            min: Some(d(2024, 5, 5)),
            max: Some(d(2024, 5, 20)),
            is_unavailable: None,
        };
        assert!(!is_pickable(d(2024, 5, 4), &rules));
        assert!(is_pickable(d(2024, 5, 5), &rules));
        assert!(is_pickable(d(2024, 5, 20), &rules));
        assert!(!is_pickable(d(2024, 5, 21), &rules));

        let blocked = |day: Date| day.weekday() == 0; // Sundays
        let weekend_rules = DayRules {
            is_unavailable: Some(&blocked),
            ..Default::default()
        };
        assert!(!is_pickable(d(2024, 9, 1), &weekend_rules)); // Sunday
        assert!(is_pickable(d(2024, 9, 2), &weekend_rules)); // Monday
        assert!(!range_is_pickable(
            DateRange {
                start: d(2024, 8, 31),
                end: d(2024, 9, 2)
            },
            &weekend_rules
        ));
        assert!(range_is_pickable(
            DateRange {
                start: d(2024, 9, 2),
                end: d(2024, 9, 6)
            },
            &weekend_rules
        ));
    }

    #[test]
    fn picking_closes_ranges_and_restarts_on_blocked_days() {
        let a = d(2024, 5, 10);
        let b = d(2024, 5, 8);
        let blocked = |day: Date| day.day() == 9;
        let rules = DayRules {
            is_unavailable: Some(&blocked),
            ..Default::default()
        };
        // First click anchors.
        assert_eq!(pick_day(None, a, &DayRules::default()), (Some(a), None));
        // A clean second click closes the range (ordered).
        assert_eq!(
            pick_day(Some(a), b, &DayRules::default()),
            (None, Some(DateRange { start: b, end: a }))
        );
        // Clicking the anchor makes a one-day range even with blocked days inside.
        assert_eq!(
            pick_day(Some(a), a, &rules),
            (None, Some(DateRange { start: a, end: a }))
        );
        // Crossing an unavailable day restarts the anchor on the clicked day.
        assert_eq!(pick_day(Some(a), b, &rules), (Some(b), None));
        // Without blocked days in between, it closes.
        assert_eq!(
            pick_day(Some(a), d(2024, 5, 12), &rules),
            (
                None,
                Some(DateRange {
                    start: a,
                    end: d(2024, 5, 12)
                })
            )
        );
    }

    #[test]
    fn names_are_localized_in_spanish_and_english() {
        assert_eq!(month_name(2, "es-MX"), Some("febrero"));
        assert_eq!(month_name(2, "en-US"), Some("February"));
        assert_eq!(month_name(9, "es"), Some("septiembre"));
        assert_eq!(month_name(0, "es"), None);
        assert_eq!(month_name(13, "en"), None);
        assert_eq!(month_name_short(2, "es"), Some("feb"));
        assert_eq!(month_name_short(2, "en"), Some("Feb"));
        assert_eq!(weekday_name(0, "en-US"), Some("Sunday"));
        assert_eq!(weekday_name(3, "es-MX"), Some("miércoles"));
        assert_eq!(weekday_name(7, "en"), None);

        // Display order starts on the requested first day.
        let es = weekday_names("es", 1, NameWidth::Long);
        assert_eq!(es[0], "lunes");
        assert_eq!(es[6], "domingo");
        let en = weekday_names("en-US", 0, NameWidth::Short);
        assert_eq!(en[0], "Sun");
        assert_eq!(en[6], "Sat");
        let en_wide = weekday_names("en-US", 0, NameWidth::Narrow);
        assert_eq!(en_wide, ["S", "M", "T", "W", "T", "F", "S"]);
        assert_eq!(capitalize("febrero"), "Febrero");
    }
}
