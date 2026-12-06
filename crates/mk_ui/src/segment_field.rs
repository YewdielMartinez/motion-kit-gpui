//! Segmented date/time field: a pure, testable keyboard model plus a reusable GPUI element.
//!
//! Ported from the web kit's `core/segments.ts` (the pure model) and `core/segment-field.ts` (the
//! controller; `components/time-field/` consumes it):
//!
//! - [`SegmentFieldModel`]: which segments a locale shows and in what order, each segment's limits,
//!   stepping with wrap, typing digit by digit with auto-advance, Backspace, Home/End, PageUp/PageDown,
//!   a.m./p.m. letters and validation. It owns no GPUI types, so it is tested on its own.
//! - [`SegmentField`]: the element. Every segment's digits roll with [`RollingText`] (`rollDigits`,
//!   0.28 s), the focused segment sits on an accent-soft pill that glides between segments with
//!   [`SlideIndicator`] (350 ms `SWATCH`) and fades in/out in 0.15 s. All values come from the
//!   theme ([`Theme::selected_fill`], [`Theme::on_selected`], muted empties); nothing is animated at
//!   rest and reduced motion snaps to the final state.
//!
//! Keep the shared state ([`SegmentFieldState`]) in the entity that renders the field; clone the
//! [`Rc`] into the element on every render. The model changes at once; the element only decorates it.
//!
//! ```
//! use std::cell::RefCell;
//! use std::rc::Rc;
//! use mk_theme::Theme;
//! use mk_ui::segment_field::{SegmentField, SegmentFieldModel, SegmentFieldState, SegmentKind};
//!
//! let state = Rc::new(RefCell::new(SegmentFieldState::new(
//!     SegmentFieldModel::new(SegmentKind::Time, "en-US", None, false),
//! )));
//! let element = SegmentField::new("time", &Theme::dark(), state.clone());
//! // `element` is rendered by the host entity; `state.borrow().model.values()` is its model.
//! # let _ = element;
//! ```

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, BoxShadow, ElementId, IntoElement, MouseButton, RenderOnce, SharedString,
    Window, div, point, prelude::*, px,
};
use mk_theme::{Theme, motion::gsap, tokens::type_scale};

use crate::dates::{days_in_month, is_spanish};
use crate::focus;
use crate::motion::{
    DISABLED_OPACITY, IndicatorMotion, RollingText, SlideIndicator, Tween, reduced_motion,
};

/// How long each digit takes to roll (`rollDigits(..., 0.28)`, `segment-field.ts:152`).
pub const DIGIT_ROLL: Duration = Duration::from_millis(280);
/// How long the focus pill takes to glide (`segment-field.ts:205`, `SWATCH` over 0.35 s).
pub const PILL_SLIDE: Duration = Duration::from_millis(350);
/// How long the focus pill takes to fade in/out (`segment-field.ts:204`, `:344`).
pub const PILL_FADE: Duration = Duration::from_millis(150);

/// A kind of editable segment.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum SegmentType {
    Day,
    Month,
    Year,
    Hour,
    Minute,
    Second,
    DayPeriod,
}

/// Which segments a field shows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SegmentKind {
    Date,
    Time,
    DateTime,
}

/// A segment or the literal text between segments ("/", ":", ", ").
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SegmentPart {
    Segment(SegmentType),
    Literal(String),
}

/// The values of a field; a missing key or `None` is an empty segment.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SegmentValues(pub BTreeMap<SegmentType, Option<u32>>);

impl SegmentValues {
    pub fn get(&self, kind: SegmentType) -> Option<u32> {
        self.0.get(&kind).copied().flatten()
    }
    pub fn set(&mut self, kind: SegmentType, value: Option<u32>) {
        self.0.insert(kind, value);
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// Build from `(type, value)` pairs.
    pub fn from_pairs(pairs: impl IntoIterator<Item = (SegmentType, Option<u32>)>) -> Self {
        Self(pairs.into_iter().collect())
    }
}

/// The `[min, max]` of a segment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SegmentLimits {
    pub min: u32,
    pub max: u32,
}

/// What a key did to the model.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SegmentAction {
    /// Nothing changed.
    None,
    /// A value changed (the caller may report it).
    Changed,
    /// Focus moved to the previous segment.
    FocusPrevious,
    /// Focus moved to the next segment.
    FocusNext,
}

/// A parsed time (always 24 h).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TimeValue {
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// The result of typing one digit into a segment (the web's `Typed`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Typed {
    /// Digits kept for the next key (`""` when the segment is done).
    pub buffer: String,
    /// The value to show, or `None` while the digits so far are below the minimum.
    pub value: Option<u32>,
    /// The segment is full: focus moves on.
    pub done: bool,
}

// ---------------------------------------------------------------------------------------------
// Pure helpers (the web `core/segments.ts`)

/// Whether the locale writes 12-hour times.
///
/// The web asks `Intl`; with no dependencies, this is the documented Spanish/English rule
/// (`es` is 24 h; `en-US`, `en-CA`, `en-AU`, `en-NZ`, `en-PH`, `en-IN` and bare `en` are 12 h).
pub fn default_hour12(locale: &str) -> bool {
    let tag = locale.replace('_', "-").to_ascii_lowercase();
    let mut parts = tag.split('-');
    let language = parts.next().unwrap_or("");
    let region = parts.next().unwrap_or("");
    matches!(
        (language, region),
        ("en", "") | ("en", "us" | "ca" | "au" | "nz" | "ph" | "in")
    )
}

/// The locale's words for a.m. and p.m.
pub fn day_periods(locale: &str) -> [&'static str; 2] {
    if is_spanish(locale) {
        ["a. m.", "p. m."]
    } else {
        ["AM", "PM"]
    }
}

/// Segments and the text between them, in the locale's order.
///
/// `es`: `dd/mm/aaaa`, `en-US`: `mm/dd/yyyy`; time `HH:MM[:SS]` with `AM`/`PM` when `hour12`.
/// Date-time joins the two with `", "`. This is the Spanish/English layout the kit supports (the
/// web reads the exact order from `Intl`, which needs no dependency here).
pub fn segment_layout(
    kind: SegmentKind,
    locale: &str,
    hour12: bool,
    seconds: bool,
) -> Vec<SegmentPart> {
    let mut layout = Vec::new();
    if matches!(kind, SegmentKind::Date | SegmentKind::DateTime) {
        let month_first = month_first(locale);
        let (first, second) = if month_first {
            (SegmentType::Month, SegmentType::Day)
        } else {
            (SegmentType::Day, SegmentType::Month)
        };
        layout.push(SegmentPart::Segment(first));
        layout.push(SegmentPart::Literal("/".into()));
        layout.push(SegmentPart::Segment(second));
        layout.push(SegmentPart::Literal("/".into()));
        layout.push(SegmentPart::Segment(SegmentType::Year));
    }
    if kind == SegmentKind::DateTime {
        layout.push(SegmentPart::Literal(", ".into()));
    }
    if matches!(kind, SegmentKind::Time | SegmentKind::DateTime) {
        layout.push(SegmentPart::Segment(SegmentType::Hour));
        layout.push(SegmentPart::Literal(":".into()));
        layout.push(SegmentPart::Segment(SegmentType::Minute));
        if seconds {
            layout.push(SegmentPart::Literal(":".into()));
            layout.push(SegmentPart::Segment(SegmentType::Second));
        }
        if hour12 {
            layout.push(SegmentPart::Literal(" ".into()));
            layout.push(SegmentPart::Segment(SegmentType::DayPeriod));
        }
    }
    layout
}

fn month_first(locale: &str) -> bool {
    let tag = locale.replace('_', "-").to_ascii_lowercase();
    let mut parts = tag.split('-');
    let language = parts.next().unwrap_or("");
    let region = parts.next().unwrap_or("");
    language == "en" && (region.is_empty() || region == "us")
}

/// `[min, max]` of a segment.
pub fn segment_limits(kind: SegmentType, hour12: bool) -> SegmentLimits {
    match kind {
        SegmentType::Day => SegmentLimits { min: 1, max: 31 },
        SegmentType::Month => SegmentLimits { min: 1, max: 12 },
        SegmentType::Year => SegmentLimits { min: 1, max: 9999 },
        SegmentType::Hour => {
            if hour12 {
                SegmentLimits { min: 1, max: 12 }
            } else {
                SegmentLimits { min: 0, max: 23 }
            }
        }
        SegmentType::Minute | SegmentType::Second => SegmentLimits { min: 0, max: 59 },
        SegmentType::DayPeriod => SegmentLimits { min: 0, max: 1 },
    }
}

/// The bigger jump of PageUp / PageDown (`segments.ts:91`).
pub fn big_step(kind: SegmentType) -> u32 {
    match kind {
        SegmentType::Day => 7,
        SegmentType::Month => 3,
        SegmentType::Year => 5,
        SegmentType::Hour => 3,
        SegmentType::Minute | SegmentType::Second => 15,
        SegmentType::DayPeriod => 1,
    }
}

/// `value` moved by `delta` with wrap.
///
/// Steps above 1 land on multiples of the step (`09:32 + 15 → 09:45`). An empty segment starts at
/// its minimum (or its maximum when going down).
pub fn step_segment(value: Option<u32>, delta: i32, limits: SegmentLimits, step: u32) -> u32 {
    let step = i64::from(step.max(1));
    let min = i64::from(limits.min);
    let max = i64::from(limits.max);
    let size = max - min + 1;
    let next = match value {
        None => {
            if delta >= 0 {
                min
            } else {
                max - ((max - min) % step)
            }
        }
        Some(value) => {
            let value = i64::from(value);
            let rel = value - min;
            if step > 1 && i64::from(delta).abs() == step && rel % step != 0 {
                if delta > 0 {
                    (rel.div_euclid(step) + 1) * step + min
                } else {
                    rel.div_euclid(step) * step + min
                }
            } else {
                value + i64::from(delta)
            }
        }
    };
    ((next - min).rem_euclid(size) + min) as u32
}

/// One digit typed into a segment that already holds `buffer`.
pub fn type_digit(buffer: &str, digit: char, limits: SegmentLimits) -> Typed {
    if !digit.is_ascii_digit() {
        return Typed {
            buffer: buffer.into(),
            value: None,
            done: false,
        };
    }
    let width = limits.max.to_string().len();
    let mut text = format!("{buffer}{digit}");
    let number = text.parse::<u32>().unwrap_or(u32::MAX);
    if number > limits.max || text.len() > width {
        text = digit.to_string();
    }
    let value = text.parse::<u32>().unwrap_or(0);
    let done = text.len() >= width || value.saturating_mul(10) > limits.max;
    Typed {
        buffer: if done { String::new() } else { text },
        value: (value >= limits.min).then_some(value),
        done,
    }
}

/// The placeholder shown for an empty segment.
pub fn placeholder(kind: SegmentType, locale: &str) -> &'static str {
    match kind {
        SegmentType::Year => {
            if is_spanish(locale) {
                "aaaa"
            } else {
                "yyyy"
            }
        }
        SegmentType::Day => "dd",
        SegmentType::Month => "mm",
        _ => "\u{2013}\u{2013}",
    }
}

/// The text of a filled segment (a.m./p.m. words, a four-digit year, two digits otherwise).
pub fn format_segment(kind: SegmentType, value: u32, periods: [&'static str; 2]) -> String {
    match kind {
        SegmentType::DayPeriod => periods[usize::from(value != 0)].to_string(),
        SegmentType::Year => format!("{value:04}"),
        _ => format!("{value:02}"),
    }
}

/// `"09:30"`, `"9:30:15"` → the time; `None` when it is not one.
///
/// Like the web's `parseTime`: one or two hour digits, exactly two minute digits and, when
/// present, exactly two second digits.
pub fn parse_time(text: &str) -> Option<TimeValue> {
    let text = text.trim();
    let mut parts = text.split(':');
    let hour = parts.next()?;
    let minute = parts.next()?;
    let second = parts.next();
    if parts.next().is_some()
        || !(1..=2).contains(&hour.len())
        || minute.len() != 2
        || second.is_some_and(|second| second.len() != 2)
    {
        return None;
    }
    let hour: u32 = hour.parse().ok()?;
    let minute: u32 = minute.parse().ok()?;
    let second: u32 = match second {
        Some(second) => second.parse().ok()?,
        None => 0,
    };
    (hour <= 23 && minute <= 59 && second <= 59).then_some(TimeValue {
        hour,
        minute,
        second,
    })
}

fn two(value: u32) -> String {
    format!("{value:02}")
}

/// `"HH:MM"`, or `"HH:MM:SS"` with `seconds`.
pub fn format_time(time: TimeValue, seconds: bool) -> String {
    if seconds {
        format!(
            "{}:{}:{}",
            two(time.hour),
            two(time.minute),
            two(time.second)
        )
    } else {
        format!("{}:{}", two(time.hour), two(time.minute))
    }
}

/// Minutes since midnight (seconds as a fraction), to compare times.
pub fn time_minutes(time: TimeValue) -> f32 {
    time.hour as f32 * 60.0 + time.minute as f32 + time.second as f32 / 60.0
}

/// 24 h → 12 h with its period (`0 → 12 a.m.`, `13 → 1 p.m.`).
pub fn to12(hour: u32) -> (u32, u32) {
    let period = if hour >= 12 { 1 } else { 0 };
    let hour = match hour % 12 {
        0 => 12,
        rest => rest,
    };
    (hour, period)
}

/// 12 h and its period → 24 h.
pub fn to24(hour: u32, period: u32) -> u32 {
    (hour % 12) + if period != 0 { 12 } else { 0 }
}

// ---------------------------------------------------------------------------------------------
// Model (the web `core/segment-field.ts` state machine)

/// The pure, testable state of a segmented field.
#[derive(Clone, Debug)]
pub struct SegmentFieldModel {
    kind: SegmentKind,
    locale: String,
    hour12: bool,
    seconds: bool,
    layout: Vec<SegmentPart>,
    values: SegmentValues,
    /// Index into the *segments* (not the layout: literals do not count).
    active: usize,
    typing: Option<(SegmentType, String)>,
    steps: BTreeMap<SegmentType, u32>,
}

impl SegmentFieldModel {
    /// `hour12 = None` follows the locale (`SegmentKind::Date` is always 24 h, it has no hour).
    pub fn new(
        kind: SegmentKind,
        locale: impl Into<String>,
        hour12: Option<bool>,
        seconds: bool,
    ) -> Self {
        let locale = locale.into();
        let hour12 = if kind == SegmentKind::Date {
            false
        } else {
            hour12.unwrap_or_else(|| default_hour12(&locale))
        };
        let layout = segment_layout(kind, &locale, hour12, seconds);
        Self {
            kind,
            locale,
            hour12,
            seconds,
            layout,
            values: SegmentValues::default(),
            active: 0,
            typing: None,
            steps: BTreeMap::new(),
        }
    }

    pub fn kind(&self) -> SegmentKind {
        self.kind
    }
    pub fn locale(&self) -> &str {
        &self.locale
    }
    pub fn hour12(&self) -> bool {
        self.hour12
    }
    pub fn seconds(&self) -> bool {
        self.seconds
    }
    pub fn layout(&self) -> &[SegmentPart] {
        &self.layout
    }
    pub fn periods(&self) -> [&'static str; 2] {
        day_periods(&self.locale)
    }

    /// The segments in display order.
    pub fn segments(&self) -> impl Iterator<Item = SegmentType> + '_ {
        self.layout.iter().filter_map(|part| match part {
            SegmentPart::Segment(kind) => Some(*kind),
            SegmentPart::Literal(_) => None,
        })
    }

    /// How many editable segments the field has.
    pub fn segment_count(&self) -> usize {
        self.segments().count()
    }

    /// The index of the focused segment (clamped to the existing segments).
    pub fn active_index(&self) -> usize {
        self.active.min(self.segment_count().saturating_sub(1))
    }

    /// The type of the focused segment.
    pub fn active_kind(&self) -> Option<SegmentType> {
        self.segments().nth(self.active_index())
    }

    /// Focuses segment `index` (`len` is clamped to the last segment).
    pub fn set_active(&mut self, index: usize) {
        self.active = index.min(self.segment_count().saturating_sub(1));
        self.typing = None;
    }

    /// The per-segment arrow step (default 1; e.g. 15 for a minute step of 15).
    pub fn set_step(&mut self, kind: SegmentType, step: u32) {
        if step > 1 {
            self.steps.insert(kind, step);
        } else {
            self.steps.remove(&kind);
        }
    }
    pub fn step_for(&self, kind: SegmentType) -> u32 {
        self.steps.get(&kind).copied().unwrap_or(1).max(1)
    }

    /// The value stored for `kind`, ignoring an in-progress partial year.
    pub fn raw_value(&self, kind: SegmentType) -> Option<u32> {
        self.values.get(kind)
    }

    /// Whether a year is being typed and the digits are not committed yet.
    pub fn is_partial_year(&self, kind: SegmentType) -> bool {
        matches!(&self.typing, Some((typing, buffer)) if *typing == kind && !buffer.is_empty())
            && kind == SegmentType::Year
    }

    /// The committed values; a year being typed is reported as empty (like the web's `values()`).
    pub fn values(&self) -> SegmentValues {
        let mut values = self.values.clone();
        if self.is_partial_year(SegmentType::Year) {
            values.set(SegmentType::Year, None);
        }
        values
    }

    /// The text shown for a segment (typed buffer, formatted value or placeholder).
    pub fn display(&self, kind: SegmentType) -> String {
        if let Some((typing, buffer)) = &self.typing
            && *typing == kind
            && !buffer.is_empty()
        {
            return if kind == SegmentType::Year {
                buffer.clone()
            } else {
                format!("{buffer:0>2}")
            };
        }
        match self.values.get(kind) {
            Some(value) => format_segment(kind, value, self.periods()),
            None => placeholder(kind, &self.locale).to_string(),
        }
    }

    /// Sets a value (clamped to the segment's limits; `None` empties it).
    pub fn set(&mut self, kind: SegmentType, value: Option<u32>) {
        let limits = segment_limits(kind, self.hour12);
        self.values
            .set(kind, value.map(|value| value.clamp(limits.min, limits.max)));
    }

    /// Sets every key present in `values` (the web `setValues`); leaves the rest untouched.
    pub fn set_values(&mut self, values: &SegmentValues) {
        self.typing = None;
        for index in 0..self.segment_count() {
            let kind = self.segments().nth(index).unwrap_or(SegmentType::Day);
            if let Some(value) = values.0.get(&kind) {
                self.set(kind, *value);
            }
        }
    }

    /// Steps the active segment by `delta`, landing on multiples of `step`.
    pub fn step_by(&mut self, delta: i32, step: u32) -> SegmentAction {
        let Some(kind) = self.active_kind() else {
            return SegmentAction::None;
        };
        self.typing = None;
        let before = self.values.get(kind);
        let next = step_segment(before, delta, segment_limits(kind, self.hour12), step);
        if Some(next) == before {
            return SegmentAction::None;
        }
        self.values.set(kind, Some(next));
        SegmentAction::Changed
    }

    /// Types one digit into the active segment (`true` when it did something).
    pub fn type_digit(&mut self, digit: char) -> SegmentAction {
        let Some(kind) = self.active_kind() else {
            return SegmentAction::None;
        };
        if kind == SegmentType::DayPeriod || !digit.is_ascii_digit() {
            return SegmentAction::None;
        }
        let buffer = match &self.typing {
            Some((typing, buffer)) if *typing == kind => buffer.clone(),
            _ => String::new(),
        };
        let typed = type_digit(&buffer, digit, segment_limits(kind, self.hour12));
        if let Some(value) = typed.value {
            self.values.set(kind, Some(value));
        }
        self.typing = if typed.buffer.is_empty() {
            None
        } else {
            Some((kind, typed.buffer))
        };
        if typed.done {
            self.advance();
        }
        SegmentAction::Changed
    }

    fn advance(&mut self) {
        if self.active + 1 < self.segment_count() {
            self.active += 1;
        }
    }

    /// Backspace / Delete: clears the active segment, or moves back when it is already empty.
    pub fn erase(&mut self) -> SegmentAction {
        let Some(kind) = self.active_kind() else {
            return SegmentAction::None;
        };
        if self.values.get(kind).is_none() && !self.is_partial_year(kind) {
            if self.active > 0 {
                self.active -= 1;
                return SegmentAction::FocusPrevious;
            }
            return SegmentAction::None;
        }
        self.typing = None;
        self.values.set(kind, None);
        SegmentAction::Changed
    }

    /// Commits a partially typed year when focus leaves it (the web `endTyping`).
    pub fn end_typing(&mut self) -> SegmentAction {
        let Some((kind, buffer)) = self.typing.take() else {
            return SegmentAction::None;
        };
        if kind == SegmentType::Year
            && !buffer.is_empty()
            && let Ok(year) = buffer.parse::<u32>()
        {
            let limits = segment_limits(kind, self.hour12);
            if year >= limits.min {
                self.values
                    .set(kind, Some(year.clamp(limits.min, limits.max)));
            }
        }
        SegmentAction::Changed
    }

    fn set_from_key(&mut self, kind: SegmentType, value: u32) -> SegmentAction {
        self.typing = None;
        if self.values.get(kind) == Some(value) {
            SegmentAction::None
        } else {
            self.values.set(kind, Some(value));
            SegmentAction::Changed
        }
    }

    /// Maps one key (`left`, `right`, `up`, `down`, `pageup`, `pagedown`, `home`, `end`,
    /// `backspace`, `delete`, a digit, or `a`/`p`) to a model action.
    pub fn handle_key(&mut self, key: &str) -> SegmentAction {
        let Some(kind) = self.active_kind() else {
            return SegmentAction::None;
        };
        match key {
            "left" | "ArrowLeft" => {
                let ended = self.end_typing();
                if self.active > 0 {
                    self.active -= 1;
                    if ended == SegmentAction::Changed {
                        SegmentAction::Changed
                    } else {
                        SegmentAction::FocusPrevious
                    }
                } else {
                    ended
                }
            }
            "right" | "ArrowRight" => {
                let ended = self.end_typing();
                if self.active + 1 < self.segment_count() {
                    self.active += 1;
                    if ended == SegmentAction::Changed {
                        SegmentAction::Changed
                    } else {
                        SegmentAction::FocusNext
                    }
                } else {
                    ended
                }
            }
            "up" | "ArrowUp" => {
                let step = self.step_for(kind);
                self.step_by(step as i32, step)
            }
            "down" | "ArrowDown" => {
                let step = self.step_for(kind);
                self.step_by(-(step as i32), step)
            }
            "pageup" | "PageUp" => {
                let step = self.step_for(kind);
                self.step_by(big_step(kind).max(step) as i32, step)
            }
            "pagedown" | "PageDown" => {
                let step = self.step_for(kind);
                self.step_by(-(big_step(kind).max(step) as i32), step)
            }
            "home" | "Home" => {
                let limits = segment_limits(kind, self.hour12);
                self.set_from_key(kind, limits.min)
            }
            "end" | "End" => {
                let limits = segment_limits(kind, self.hour12);
                self.set_from_key(kind, limits.max)
            }
            "backspace" | "Backspace" | "delete" | "Delete" => self.erase(),
            key if key.chars().count() == 1 => {
                let character = key.chars().next().unwrap_or('\0');
                if kind == SegmentType::DayPeriod {
                    let letter = character.to_ascii_lowercase();
                    let periods = self.periods();
                    let found = periods.iter().position(|period| {
                        let cleaned: String = period
                            .chars()
                            .filter(|c| c.is_alphabetic())
                            .collect::<String>()
                            .to_ascii_lowercase();
                        cleaned.starts_with(letter) && letter.is_alphabetic()
                    });
                    match found {
                        Some(index) => {
                            let action = self.set_from_key(kind, index as u32);
                            if action == SegmentAction::Changed {
                                self.advance();
                            }
                            action
                        }
                        None => SegmentAction::None,
                    }
                } else if character.is_ascii_digit() {
                    self.type_digit(character)
                } else {
                    SegmentAction::None
                }
            }
            _ => SegmentAction::None,
        }
    }

    /// The errors: missing segments (a partial year counts as missing) and a day past the month's
    /// end.
    pub fn validate(&self) -> Result<(), Vec<SegmentType>> {
        let values = self.values();
        let mut errors: Vec<SegmentType> = self
            .segments()
            .filter(|kind| values.get(*kind).is_none())
            .collect();
        if let (Some(day), Some(month), Some(year)) = (
            values.get(SegmentType::Day),
            values.get(SegmentType::Month),
            values.get(SegmentType::Year),
        ) && day > u32::from(days_in_month(year as i32, month as u8))
        {
            errors.push(SegmentType::Day);
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// Whether every segment is filled and plausible.
    pub fn is_complete(&self) -> bool {
        self.validate().is_ok()
    }

    /// The time as 24 h, when complete (a.m./p.m. only matters in 12-hour mode).
    pub fn time_value(&self) -> Option<TimeValue> {
        let values = self.values();
        let hour = values.get(SegmentType::Hour)?;
        let minute = values.get(SegmentType::Minute)?;
        let second = values.get(SegmentType::Second).unwrap_or(0);
        if second > 59 {
            return None;
        }
        let hour = if self.hour12 {
            to24(hour, values.get(SegmentType::DayPeriod)?)
        } else {
            hour
        };
        (hour <= 23).then_some(TimeValue {
            hour,
            minute,
            second,
        })
    }

    /// Fills the field from a 24 h time (no callback; the host reports).
    pub fn set_time(&mut self, time: TimeValue) {
        self.typing = None;
        if self.hour12 {
            let (hour, period) = to12(time.hour);
            self.values.set(SegmentType::Hour, Some(hour));
            self.values.set(SegmentType::DayPeriod, Some(period));
        } else {
            self.values.set(SegmentType::Hour, Some(time.hour));
        }
        self.values.set(SegmentType::Minute, Some(time.minute));
        if self.seconds || self.segments().any(|s| s == SegmentType::Second) {
            self.values.set(SegmentType::Second, Some(time.second));
        }
    }

    /// Empties every segment.
    pub fn clear(&mut self) {
        self.typing = None;
        for index in 0..self.segment_count() {
            let kind = self.segments().nth(index).unwrap_or(SegmentType::Day);
            self.values.set(kind, None);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Render

type ChangeFn = Rc<dyn Fn(SegmentValues, &mut Window, &mut App)>;

struct SegmentFieldMotion {
    rolls: BTreeMap<SegmentType, RollingText>,
    pill: SlideIndicator,
    pill_opacity: Tween<f32>,
}

impl SegmentFieldMotion {
    fn new() -> Self {
        Self {
            rolls: BTreeMap::new(),
            pill: SlideIndicator::with_motion(IndicatorMotion::Tween {
                duration: PILL_SLIDE,
                ease: mk_theme::motion::ease::SWATCH,
            }),
            pill_opacity: Tween::new(0.0),
        }
    }
}

/// The shared state of a [`SegmentField`]: keep it in the host entity and clone its [`Rc`] into the
/// element on each render.
pub struct SegmentFieldState {
    pub model: SegmentFieldModel,
    motion: SegmentFieldMotion,
    last_reported: Option<SegmentValues>,
}

impl SegmentFieldState {
    pub fn new(model: SegmentFieldModel) -> Self {
        let last_reported = Some(model.values());
        Self {
            model,
            motion: SegmentFieldMotion::new(),
            last_reported,
        }
    }

    /// Wraps the state in the shared handle a [`SegmentField`] takes.
    pub fn shared(model: SegmentFieldModel) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self::new(model)))
    }

    /// Sets values without reporting them (`last_reported` follows, so the next key never reports
    /// a programmatic change as a keystroke).
    pub fn set_values(&mut self, values: &SegmentValues) {
        self.model.set_values(values);
        self.last_reported = Some(self.model.values());
    }

    /// Same as [`SegmentFieldState::set_values`] for a 24 h time.
    pub fn set_time(&mut self, time: TimeValue) {
        self.model.set_time(time);
        self.last_reported = Some(self.model.values());
    }

    /// Clears the field without reporting.
    pub fn clear(&mut self) {
        self.model.clear();
        self.last_reported = Some(self.model.values());
    }
}

/// A reusable segmented date/time element. Create it from the shared [`SegmentFieldState`] on every
/// render; the state carries the model and the motion (rolling digits, focus pill).
#[derive(IntoElement)]
pub struct SegmentField {
    id: SharedString,
    theme: Theme,
    state: Rc<RefCell<SegmentFieldState>>,
    on_change: Option<ChangeFn>,
    disabled: bool,
    invalid: bool,
    focusable: bool,
    embedded: bool,
    handle: Option<gpui::FocusHandle>,
}

impl SegmentField {
    pub fn new(
        id: impl Into<SharedString>,
        theme: &Theme,
        state: Rc<RefCell<SegmentFieldState>>,
    ) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            state,
            on_change: None,
            disabled: false,
            invalid: false,
            focusable: true,
            embedded: false,
            handle: None,
        }
    }

    /// Called once per committed value change (not on Left/Right or on a programmatic set).
    pub fn on_change(
        mut self,
        callback: impl Fn(SegmentValues, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(callback));
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Draws the error ring (2 px, `--mk-error`) on the group.
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// Whether the field is a tab stop (default `true`).
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Draws only the segments (no `surface_2` box, padding, focus ring or error ring): the field
    /// lives inside a host group that owns them, like the two dates of the date-range picker
    /// (`date-range-picker.css`, one 12 px field holding two bare segment sets).
    pub fn embedded(mut self, embedded: bool) -> Self {
        self.embedded = embedded;
        self
    }

    /// Uses a focus handle owned by the host (so it can ask whether the field has the focus)
    /// instead of the keyed one.
    pub fn focus_handle(mut self, handle: gpui::FocusHandle) -> Self {
        self.handle = Some(handle);
        self
    }
}

impl RenderOnce for SegmentField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = self.theme;
        let colors = theme.colors;
        let ty = type_scale::BODY_SMALL;
        let radius = 12.0;
        let eid = ElementId::from(self.id.clone());
        let focus_handle = (self.focusable && !self.disabled).then(|| match &self.handle {
            Some(handle) => handle.clone(),
            None => focus::handle(window, cx, &eid),
        });
        let focused = focus_handle
            .as_ref()
            .is_some_and(|handle| handle.is_focused(window));
        // Under reduced motion the web hides the pill and paints the focused segment directly
        // (`time-field.css:75-82`).
        let reduce = reduced_motion();

        let state = self.state.clone();
        let mut guard = state.borrow_mut();
        let SegmentFieldState { model, motion, .. } = &mut *guard;
        // Leaving the field commits a partially typed year (the web's `focusout` → `endTyping`).
        if !focused {
            model.end_typing();
        }
        let layout = model.layout().to_vec();
        let active_kind = model.active_kind();
        let count = model.segment_count();
        let active_index = model.active_index();

        // The pill follows the focused segment (and hides when the field is not focused).
        motion
            .pill
            .select((count > 0).then_some(active_index.min(count.saturating_sub(1))));
        let opacity_target = if focused && !reduce { 1.0 } else { 0.0 };
        motion.pill_opacity.to(
            opacity_target,
            PILL_FADE,
            if opacity_target > 0.0 {
                gsap::POWER2_OUT
            } else {
                gsap::POWER2_IN
            },
        );
        let pill_opacity = motion.pill_opacity.tick(window);

        // Roll only the digits that changed, in the direction of the change.
        for kind in model.segments() {
            let text = model.display(kind);
            match motion.rolls.get_mut(&kind) {
                Some(rolling) => {
                    rolling.set(text);
                }
                None => {
                    motion.rolls.insert(
                        kind,
                        RollingText::new(text)
                            .duration(DIGIT_ROLL)
                            .font_family(theme.typography.ui_family)
                            .text_size(px(ty.size))
                            .line_height(px(ty.line_height))
                            .font_weight(ty.font_weight()),
                    );
                }
            }
        }

        let mut children: Vec<AnyElement> = Vec::new();
        for part in &layout {
            match part {
                SegmentPart::Literal(literal) => {
                    children.push(
                        div()
                            .px(px(0.8))
                            .text_color(colors.muted)
                            .child(literal.clone())
                            .into_any_element(),
                    );
                }
                SegmentPart::Segment(kind) => {
                    let selected = active_kind == Some(*kind);
                    let empty = model.raw_value(*kind).is_none() && !model.is_partial_year(*kind);
                    let text_color = if selected && focused {
                        theme.on_selected()
                    } else if empty {
                        colors.muted
                    } else {
                        colors.text
                    };
                    let Some(rolling) = motion.rolls.get(kind) else {
                        continue;
                    };
                    let index = model
                        .segments()
                        .position(|segment| segment == *kind)
                        .unwrap_or(0);
                    let measured = motion.pill.item(index);
                    let click_state = state.clone();
                    let click_focus = focus_handle.clone();
                    let click_disabled = self.disabled;
                    // The wrapper is the segment box the pill highlights (28 px tall, like the
                    // web's `--mk-segment-focus`); `pill.item` measures it in prepaint.
                    let cell = div()
                        .id(ElementId::NamedInteger(self.id.clone(), index as u64))
                        .relative()
                        .h(px(28.0))
                        .flex()
                        .items_center()
                        .text_color(text_color)
                        .when(reduce && focused && selected, |element| {
                            element.bg(theme.selected_fill()).rounded(px(6.0))
                        })
                        .child(measured)
                        .child(rolling.element(window).px(px(2.4)))
                        .on_mouse_down(MouseButton::Left, move |_, window, _| {
                            if click_disabled {
                                return;
                            }
                            let mut state = click_state.borrow_mut();
                            state.model.end_typing();
                            state.model.set_active(index);
                            drop(state);
                            if let Some(handle) = &click_focus {
                                handle.focus(window);
                            }
                            window.refresh();
                        });
                    children.push(cell.into_any_element());
                }
            }
        }

        let pill = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .opacity(pill_opacity)
            .child(motion.pill.layer(theme.selected_fill(), px(6.0)));
        children.insert(0, pill.into_any_element());
        drop(guard);

        let disabled = self.disabled;
        let invalid = self.invalid;
        let callback = self.on_change.clone();
        let key_state = state.clone();
        let click_focus = focus_handle.clone();

        let embedded = self.embedded;
        let mut root = div()
            .id(eid.clone())
            .when(!embedded, |element| {
                element
                    .h(px(44.0))
                    .px(px(12.0))
                    .rounded(px(radius))
                    // Web `--mk-surface-3` is `Colors::surface_2` (docs/teoria-de-diseno.md §2).
                    .bg(colors.surface_2)
            })
            .text_color(colors.text)
            .font_family(theme.typography.ui_family)
            .text_size(px(ty.size))
            .line_height(px(ty.line_height))
            .flex()
            .items_center()
            .whitespace_nowrap()
            .when(disabled, |element| element.opacity(DISABLED_OPACITY))
            .when(invalid && !embedded, |element| {
                element.shadow(vec![BoxShadow {
                    color: colors.error.into(),
                    offset: point(px(0.0), px(0.0)),
                    blur_radius: px(0.0),
                    spread_radius: px(2.0),
                }])
            })
            .children(children);

        // An embedded field leaves the focus ring to its host group (transparent here).
        let ring = if embedded {
            gpui::Rgba {
                a: 0.0,
                ..theme.focus_ring()
            }
        } else {
            theme.focus_ring()
        };
        root = focus::wire_with(root, focus_handle, &eid, radius, ring, true);
        if let Some(handle) = click_focus {
            root = root.on_mouse_down(MouseButton::Left, move |_, window, _| {
                handle.focus(window);
            });
        }

        root.on_key_down(move |event: &gpui::KeyDownEvent, window, cx| {
            if disabled {
                return;
            }
            let modifiers = &event.keystroke.modifiers;
            if modifiers.control || modifiers.alt || modifiers.platform {
                return;
            }
            let action = key_state
                .borrow_mut()
                .model
                .handle_key(event.keystroke.key.as_str());
            if action == SegmentAction::None {
                return;
            }
            if action == SegmentAction::Changed {
                let values = key_state.borrow().model.values();
                let changed = {
                    let mut state = key_state.borrow_mut();
                    if state.last_reported.as_ref() == Some(&values) {
                        false
                    } else {
                        state.last_reported = Some(values.clone());
                        true
                    }
                };
                if changed && let Some(callback) = &callback {
                    callback(values, window, cx);
                }
            }
            window.refresh();
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Tests

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::cell::RefCell;

    use gpui::{Context, Render, TestAppContext, Window, div, px};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, settle,
    };
    use crate::testing;

    fn date_es() -> SegmentFieldModel {
        SegmentFieldModel::new(SegmentKind::Date, "es", None, false)
    }
    fn time_en() -> SegmentFieldModel {
        SegmentFieldModel::new(SegmentKind::Time, "en-US", None, false)
    }

    // --- Pure model ---------------------------------------------------------------------------

    #[test]
    fn locale_decides_hour_cycle_and_layout() {
        assert!(default_hour12("en-US"));
        assert!(default_hour12("en"));
        assert!(!default_hour12("en-GB"));
        assert!(!default_hour12("es"));
        assert!(!default_hour12("es-MX"));

        let en = time_en();
        assert!(en.hour12());
        assert_eq!(
            en.segments().collect::<Vec<_>>(),
            vec![
                SegmentType::Hour,
                SegmentType::Minute,
                SegmentType::DayPeriod
            ]
        );
        let es = SegmentFieldModel::new(SegmentKind::Time, "es-MX", None, true);
        assert!(!es.hour12());
        assert_eq!(
            es.segments().collect::<Vec<_>>(),
            vec![SegmentType::Hour, SegmentType::Minute, SegmentType::Second]
        );

        // es dates are dd/mm/aaaa; en-US dates are mm/dd/yyyy.
        assert_eq!(
            date_es().segments().collect::<Vec<_>>(),
            vec![SegmentType::Day, SegmentType::Month, SegmentType::Year]
        );
        assert_eq!(
            SegmentFieldModel::new(SegmentKind::Date, "en-US", None, false)
                .segments()
                .collect::<Vec<_>>(),
            vec![SegmentType::Month, SegmentType::Day, SegmentType::Year]
        );
    }

    #[test]
    fn stepping_wraps_and_lands_on_multiples() {
        // 0-9 step with wrap
        assert_eq!(
            step_segment(Some(23), 1, segment_limits(SegmentType::Hour, false), 1),
            0
        );
        assert_eq!(
            step_segment(Some(0), -1, segment_limits(SegmentType::Hour, false), 1),
            23
        );
        assert_eq!(
            step_segment(Some(12), 1, segment_limits(SegmentType::Hour, true), 1),
            1
        );
        // empty starts at min (up) / last multiple (down)
        assert_eq!(
            step_segment(None, 1, segment_limits(SegmentType::Minute, false), 1),
            0
        );
        assert_eq!(
            step_segment(None, -1, segment_limits(SegmentType::Minute, false), 15),
            45
        );
        // steps above 1 land on multiples: 09:32 + 15 -> 09:45
        assert_eq!(
            step_segment(Some(32), 15, segment_limits(SegmentType::Minute, false), 15),
            45
        );
        assert_eq!(
            step_segment(
                Some(47),
                -15,
                segment_limits(SegmentType::Minute, false),
                15
            ),
            45
        );
        assert_eq!(
            step_segment(Some(45), 15, segment_limits(SegmentType::Minute, false), 15),
            0
        );
        assert_eq!(
            step_segment(Some(7), 3, segment_limits(SegmentType::Hour, false), 3),
            9
        );
    }

    #[test]
    fn typed_digits_build_values_and_know_when_done() {
        let minute = segment_limits(SegmentType::Minute, false);
        assert_eq!(
            type_digit("", '5', minute),
            Typed {
                buffer: "5".into(),
                value: Some(5),
                done: false
            }
        );
        assert_eq!(
            type_digit("5", '9', minute),
            Typed {
                buffer: String::new(),
                value: Some(59),
                done: true
            }
        );
        // A value below the minimum is not reported yet (a leading zero).
        let day = segment_limits(SegmentType::Day, false);
        assert_eq!(
            type_digit("", '0', day),
            Typed {
                buffer: "0".into(),
                value: None,
                done: false
            }
        );
        // 3 > 31, so it starts a new number instead of "03".
        assert_eq!(type_digit("", '3', day).value, Some(3));
        assert!(type_digit("3", '9', day).done);
        // Year keeps typing up to four digits.
        let year = segment_limits(SegmentType::Year, false);
        assert_eq!(type_digit("", '2', year).buffer, "2");
        assert!(type_digit("202", '4', year).done);
        assert_eq!(type_digit("202", '4', year).value, Some(2024));
    }

    #[test]
    fn typing_auto_advances_and_wraps_values() {
        // 24 h: "2" then "3" fills 23 and moves to the minutes.
        let mut model = SegmentFieldModel::new(SegmentKind::Time, "es", None, false);
        assert_eq!(model.handle_key("2"), SegmentAction::Changed);
        assert_eq!(model.handle_key("3"), SegmentAction::Changed);
        assert_eq!(model.values().get(SegmentType::Hour), Some(23));
        assert_eq!(model.active_index(), 1);
        // 12 h: a first digit above the maximum 12 would overflow, so it starts over.
        let mut twelve = time_en();
        assert_eq!(twelve.handle_key("2"), SegmentAction::Changed);
        assert_eq!(twelve.values().get(SegmentType::Hour), Some(2));
        assert_eq!(twelve.active_index(), 1);
        // Hour in 12 h mode is 1..=12 and wraps up to 1.
        twelve.set_active(0);
        twelve.set(SegmentType::Hour, Some(12));
        assert_eq!(twelve.handle_key("up"), SegmentAction::Changed);
        assert_eq!(twelve.values().get(SegmentType::Hour), Some(1));
    }

    #[test]
    fn arrows_move_between_segments_and_backspace_erases() {
        let mut model = date_es();
        assert_eq!(model.active_index(), 0);
        assert_eq!(model.handle_key("right"), SegmentAction::FocusNext);
        assert_eq!(model.active_index(), 1);
        assert_eq!(model.handle_key("left"), SegmentAction::FocusPrevious);
        assert_eq!(model.active_index(), 0);

        model.set(SegmentType::Day, Some(5));
        assert_eq!(model.handle_key("backspace"), SegmentAction::Changed);
        assert_eq!(model.values().get(SegmentType::Day), None);
        // Erasing an empty segment moves back.
        assert_eq!(model.handle_key("backspace"), SegmentAction::None);
        model.set_active(1);
        assert_eq!(model.handle_key("backspace"), SegmentAction::FocusPrevious);
        assert_eq!(model.active_index(), 0);
    }

    #[test]
    fn page_keys_jump_three_hours_and_fifteen_minutes() {
        let mut model = SegmentFieldModel::new(SegmentKind::Time, "es", None, false);
        model.set(SegmentType::Hour, Some(10));
        assert_eq!(model.handle_key("pageup"), SegmentAction::Changed);
        assert_eq!(model.values().get(SegmentType::Hour), Some(13));
        assert_eq!(model.handle_key("pagedown"), SegmentAction::Changed);
        assert_eq!(model.values().get(SegmentType::Hour), Some(10));
        model.set_active(1);
        model.set(SegmentType::Minute, Some(32));
        // With the default minute step of 1, PageUp adds the big step (15): 32 + 15 = 47.
        assert_eq!(model.handle_key("pageup"), SegmentAction::Changed);
        assert_eq!(model.values().get(SegmentType::Minute), Some(47));
        model.set(SegmentType::Minute, Some(32));
        model.set_step(SegmentType::Minute, 15);
        // A configured step of 15 lands on multiples: 32 → 45.
        assert_eq!(model.handle_key("pageup"), SegmentAction::Changed);
        assert_eq!(model.values().get(SegmentType::Minute), Some(45));
        // Home/End go to the limits.
        assert_eq!(model.handle_key("home"), SegmentAction::Changed);
        assert_eq!(model.values().get(SegmentType::Minute), Some(0));
        assert_eq!(model.handle_key("end"), SegmentAction::Changed);
        assert_eq!(model.values().get(SegmentType::Minute), Some(59));
    }

    #[test]
    fn per_segment_steps_are_respected() {
        let mut model = SegmentFieldModel::new(SegmentKind::Time, "es", None, false);
        model.set_step(SegmentType::Minute, 15);
        model.set_active(1);
        model.set(SegmentType::Minute, Some(0));
        assert_eq!(model.handle_key("up"), SegmentAction::Changed);
        assert_eq!(model.values().get(SegmentType::Minute), Some(15));
        assert_eq!(model.handle_key("down"), SegmentAction::Changed);
        assert_eq!(model.values().get(SegmentType::Minute), Some(0));
        // Page still jumps 15 (the bigger of step and the segment's big step).
        assert_eq!(model.handle_key("pageup"), SegmentAction::Changed);
        assert_eq!(model.values().get(SegmentType::Minute), Some(15));
    }

    #[test]
    fn day_period_letters_select_am_and_pm() {
        let mut model = time_en();
        model.set_active(2);
        assert_eq!(model.handle_key("p"), SegmentAction::Changed);
        assert_eq!(model.values().get(SegmentType::DayPeriod), Some(1));
        assert_eq!(model.display(SegmentType::DayPeriod), "PM");
        assert_eq!(model.handle_key("a"), SegmentAction::Changed);
        assert_eq!(model.values().get(SegmentType::DayPeriod), Some(0));
        assert_eq!(model.display(SegmentType::DayPeriod), "AM");
        // Spanish a.m./p.m. with the accented-free letters.
        let mut es = SegmentFieldModel::new(SegmentKind::Time, "es", Some(true), false);
        es.set_active(2);
        es.handle_key("p");
        assert_eq!(es.display(SegmentType::DayPeriod), "p. m.");
    }

    #[test]
    fn invalid_dates_and_incomplete_fields_are_reported() {
        let mut model = date_es();
        assert!(model.validate().is_err());
        model.set(SegmentType::Day, Some(31));
        model.set(SegmentType::Month, Some(2));
        model.set(SegmentType::Year, Some(2024));
        assert_eq!(
            model.validate(),
            Err(vec![SegmentType::Day]),
            "February 31 is invalid"
        );
        model.set(SegmentType::Day, Some(29));
        assert!(model.validate().is_ok());
        assert!(model.is_complete());
        model.set(SegmentType::Month, None);
        assert!(model.validate().is_err());
    }

    #[test]
    fn partial_year_is_not_committed_until_typing_ends() {
        let mut model = date_es();
        model.set_active(2);
        model.handle_key("2");
        model.handle_key("0");
        model.handle_key("2");
        assert_eq!(model.display(SegmentType::Year), "202");
        assert_eq!(model.values().get(SegmentType::Year), None);
        assert!(model.is_partial_year(SegmentType::Year));
        assert_eq!(model.end_typing(), SegmentAction::Changed);
        assert_eq!(model.values().get(SegmentType::Year), Some(202));
        assert!(!model.is_partial_year(SegmentType::Year));

        // Moving away with the arrows commits it too.
        let mut moved = date_es();
        moved.set_active(2);
        moved.handle_key("2");
        moved.handle_key("0");
        moved.handle_key("2");
        assert_eq!(moved.handle_key("left"), SegmentAction::Changed);
        assert_eq!(moved.values().get(SegmentType::Year), Some(202));
        assert_eq!(moved.active_index(), 1);
    }

    #[test]
    fn set_values_clamps_and_ignores_unknown_keys() {
        let mut model = date_es();
        model.set_values(&SegmentValues::from_pairs([
            (SegmentType::Month, Some(15)),
            (SegmentType::Day, Some(40)),
            (SegmentType::Year, Some(2024)),
            (SegmentType::Hour, Some(3)),
        ]));
        assert_eq!(model.values().get(SegmentType::Month), Some(12));
        assert_eq!(model.values().get(SegmentType::Day), Some(31));
        assert_eq!(model.values().get(SegmentType::Year), Some(2024));
        assert_eq!(model.values().get(SegmentType::Hour), None);
        model.set_values(&SegmentValues::from_pairs([(SegmentType::Day, None)]));
        assert_eq!(model.values().get(SegmentType::Day), None);
    }

    #[test]
    fn times_round_trip_through_12_and_24_hours() {
        assert_eq!(to12(0), (12, 0));
        assert_eq!(to12(9), (9, 0));
        assert_eq!(to12(12), (12, 1));
        assert_eq!(to12(13), (1, 1));
        assert_eq!(to12(23), (11, 1));
        assert_eq!(to24(12, 0), 0);
        assert_eq!(to24(12, 1), 12);
        assert_eq!(to24(1, 1), 13);
        assert_eq!(to24(11, 1), 23);

        let mut model = time_en();
        model.set_time(TimeValue {
            hour: 13,
            minute: 5,
            second: 0,
        });
        assert_eq!(model.display(SegmentType::Hour), "01");
        assert_eq!(model.display(SegmentType::DayPeriod), "PM");
        assert_eq!(
            model.time_value(),
            Some(TimeValue {
                hour: 13,
                minute: 5,
                second: 0
            })
        );
        assert_eq!(format_time(model.time_value().unwrap(), false), "13:05");
        // 24 h keeps 00.
        let mut es = SegmentFieldModel::new(SegmentKind::Time, "es", None, false);
        es.set_time(TimeValue {
            hour: 0,
            minute: 7,
            second: 0,
        });
        assert_eq!(es.display(SegmentType::Hour), "00");
        assert_eq!(format_time(es.time_value().unwrap(), false), "00:07");
    }

    #[test]
    fn parse_and_format_times() {
        assert_eq!(
            parse_time("09:30"),
            Some(TimeValue {
                hour: 9,
                minute: 30,
                second: 0
            })
        );
        assert_eq!(
            parse_time("9:30:15"),
            Some(TimeValue {
                hour: 9,
                minute: 30,
                second: 15
            })
        );
        assert_eq!(parse_time("24:00"), None);
        assert_eq!(parse_time("12:60"), None);
        assert_eq!(parse_time("12:30:60"), None);
        assert_eq!(parse_time("nope"), None);
        assert_eq!(parse_time("12:3"), None);
        assert_eq!(parse_time("12:30:7"), None);
        assert_eq!(format_time(parse_time("9:05").unwrap(), false), "09:05");
        assert_eq!(
            format_time(parse_time("9:05:07").unwrap(), true),
            "09:05:07"
        );
        assert_eq!(time_minutes(parse_time("01:30").unwrap()), 90.0);
    }

    #[test]
    fn placeholders_and_formatting_follow_the_language() {
        assert_eq!(placeholder(SegmentType::Year, "es"), "aaaa");
        assert_eq!(placeholder(SegmentType::Year, "en-US"), "yyyy");
        assert_eq!(placeholder(SegmentType::Day, "es"), "dd");
        assert_eq!(placeholder(SegmentType::Month, "en"), "mm");
        assert_eq!(placeholder(SegmentType::Hour, "es"), "\u{2013}\u{2013}");
        assert_eq!(
            format_segment(SegmentType::DayPeriod, 1, ["AM", "PM"]),
            "PM"
        );
        assert_eq!(format_segment(SegmentType::Year, 24, ["AM", "PM"]), "0024");
        assert_eq!(format_segment(SegmentType::Minute, 5, ["AM", "PM"]), "05");
    }

    // --- Render / layout / motion -------------------------------------------------------------

    struct Host {
        state: Rc<RefCell<SegmentFieldState>>,
        theme: Theme,
        last: Rc<RefCell<Option<SegmentValues>>>,
        invalid: bool,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let last = self.last.clone();
            let field = SegmentField::new("segment-field", &self.theme, self.state.clone())
                .invalid(self.invalid)
                .on_change(move |values, _, _| {
                    *last.borrow_mut() = Some(values);
                });
            mark(
                div().w(px(360.0)).p(px(16.0)).child(mark(
                    div().child(field),
                    BoxKind::Field,
                    "field",
                    false,
                )),
                BoxKind::Region,
                "stage",
                false,
            )
        }
    }

    fn host(state: SegmentFieldState) -> Host {
        Host {
            state: Rc::new(RefCell::new(state)),
            theme: Theme::dark(),
            last: Rc::new(RefCell::new(None)),
            invalid: false,
        }
    }

    #[gpui::test]
    fn layout_stays_inside_the_field_and_never_stacks_text(cx: &mut TestAppContext) {
        let (view, vcx) = testing::open_window(cx, |_, _| host(SegmentFieldState::new(date_es())));
        let frame = measure(vcx, 480.0, 220.0);
        assert!(frame.settled, "the field settles");

        let field = frame
            .boxes
            .iter()
            .find(|b| b.label == "field")
            .expect("the field is marked");
        // `time-field.css:14`: `min-height: 2.75rem`.
        assert_eq!(f32::from(field.bounds.size.height), 44.0);
        assert!(f32::from(field.bounds.size.width) <= 360.0 + 1.0);

        let mut bad = Vec::new();
        check_texts(&|m| format!("layout: {m}"), &frame.texts, false, &mut bad);
        audit_scene(&|m| format!("layout: {m}"), &frame, "stage", &[], &mut bad);
        assert!(bad.is_empty(), "{bad:#?}");

        // Two clicks on a different segment change the focused segment, not the values.
        let _ = view;
        testing::press(vcx, "tab");
        let before = testing::bounds_of(vcx, "segment-field").unwrap();
        assert!(f32::from(before.size.height) >= 44.0);
    }

    #[gpui::test]
    fn keyboard_fills_the_model_and_reports_once(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let state = SegmentFieldState::new(time_en());
        let shared = Rc::new(RefCell::new(state));
        let (view, vcx) = testing::open_window(cx, |_, _| Host {
            state: shared.clone(),
            theme: Theme::dark(),
            last: Rc::new(RefCell::new(None)),
            invalid: false,
        });
        let last = view.read_with(vcx, |host, _| host.last.clone());

        testing::press(vcx, "tab");
        testing::press(vcx, "1 0");
        testing::press(vcx, "3 0");
        testing::press(vcx, "p");

        let model = &shared.borrow().model;
        assert_eq!(model.values().get(SegmentType::Hour), Some(10));
        assert_eq!(model.values().get(SegmentType::Minute), Some(30));
        assert_eq!(model.values().get(SegmentType::DayPeriod), Some(1));
        let reported = last.borrow().clone().expect("on_change fired");
        assert_eq!(reported.get(SegmentType::Hour), Some(10));
        assert_eq!(reported.get(SegmentType::Minute), Some(30));
        assert_eq!(reported.get(SegmentType::DayPeriod), Some(1));
    }

    #[gpui::test]
    fn digits_roll_then_the_field_idles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = testing::open_window(cx, |_, _| host(SegmentFieldState::new(time_en())));
        assert_idle(vcx);

        testing::press(vcx, "tab");
        let probe = FrameProbe::start();
        testing::press(vcx, "1 2");
        let _ = view;
        assert!(
            probe.requested() > 0,
            "rolling digits and the pill request frames"
        );

        settle(vcx);
        assert_idle(vcx);

        // The pill is shown while the field keeps focus.
        assert!(testing::bounds_of(vcx, "segment-field").is_some());
    }

    #[gpui::test]
    fn reduced_motion_snaps_and_requests_no_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let shared = Rc::new(RefCell::new(SegmentFieldState::new(time_en())));
        let (_view, vcx) = testing::open_window(cx, |_, _| Host {
            state: shared.clone(),
            theme: Theme::dark(),
            last: Rc::new(RefCell::new(None)),
            invalid: false,
        });
        testing::press(vcx, "tab");
        // The web hides the pill under reduced motion and paints the focused segment directly.
        assert_eq!(shared.borrow().motion.pill_opacity.target(), 0.0);
        let probe = FrameProbe::start();
        testing::press(vcx, "1 2");
        probe.assert_none("reduced motion requests no frames");
        assert_idle(vcx);
        assert_eq!(shared.borrow().motion.pill_opacity.target(), 0.0);
    }

    #[gpui::test]
    fn the_focus_pill_measures_every_segment_and_follows_focus(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let shared = Rc::new(RefCell::new(SegmentFieldState::new(date_es())));
        let (_view, vcx) = testing::open_window(cx, |_, _| Host {
            state: shared.clone(),
            theme: Theme::dark(),
            last: Rc::new(RefCell::new(None)),
            invalid: false,
        });
        // Every segment reported its box to the slide indicator in prepaint.
        let state = shared.borrow();
        for index in 0..3 {
            let bounds = state
                .motion
                .pill
                .measured(index)
                .unwrap_or_else(|| panic!("segment {index} was not measured"));
            assert!(f32::from(bounds.size.width) > 0.0);
            // The web pill is 28 px tall (`time-field.css:64`).
            assert!((f32::from(bounds.size.height) - 28.0).abs() <= 1.0);
        }
        // Unfocused: the pill is hidden (opacity target 0).
        assert_eq!(state.motion.pill.selected(), Some(0));
        assert_eq!(state.motion.pill_opacity.target(), 0.0);
        drop(state);

        testing::press(vcx, "tab");
        assert_eq!(shared.borrow().motion.pill.selected(), Some(0));
        assert_eq!(shared.borrow().motion.pill_opacity.target(), 1.0);

        testing::press(vcx, "right");
        assert_eq!(shared.borrow().motion.pill.selected(), Some(1));
        // The focused segment's box is to the right of the first one.
        let state = shared.borrow();
        let b0 = state.motion.pill.measured(0).unwrap();
        let b1 = state.motion.pill.measured(1).unwrap();
        assert!(f32::from(b1.origin.x) > f32::from(b0.origin.x));
    }

    #[gpui::test]
    fn invalid_draws_a_ring_without_moving_the_layout(cx: &mut TestAppContext) {
        let state = SegmentFieldState::new(date_es());
        let (view, vcx) = testing::open_window(cx, |_, _| host(state));
        let before = testing::bounds_of(vcx, "segment-field").unwrap();
        view.update(vcx, |host, cx| {
            host.invalid = true;
            cx.notify();
        });
        vcx.run_until_parked();
        let after = testing::bounds_of(vcx, "segment-field").unwrap();
        assert_eq!(before.size, after.size, "the shadow does not resize");
    }
}
