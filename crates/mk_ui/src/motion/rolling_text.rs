//! Lote 1c: [`RollingText`] (web `rollDigits` and the `slot-text` recipe) and [`TweenNumber`] (web
//! `countTo` / `tweenNumber`), plus [`NumberFormat`] for locale separators.
//!
//! - **`RollingText`** writes a string into a row of fixed cells, one per character. When the text
//!   changes **only the cells whose character changed roll** (the old one leaves, the new one
//!   enters, `±1` line height, with a fade), in the direction of the change (up when the number
//!   grew, down when it shrank) and with a per-cell stagger. Digits all use the width of the widest
//!   digit (tabular), so a number never shifts sideways while it rolls; separators (`,` `.` ` `)
//!   keep their own width and stay put when they do not change, so `1,234` -> `1,239` rolls one
//!   cell and `999` -> `1,000` rolls the new cells in, whatever the locale.
//! - **`TweenNumber`** counts a number to its new value (`countTo`, 0.6 s with the `FLOW` curve),
//!   always continuing from the value shown, and formats it with a callback.
//!
//! Both follow the motion layer rules (`motion/mod.rs`, "Extension points"): time comes from
//! [`now`], frames from [`request_frame`] only while something moves (0 frames at rest), state is
//! an `Option<Instant>` / a [`Tween`], and under reduced motion the final state is immediate.
//!
//! # Differences from the web
//!
//! The web blurs the rolling characters (`blur(4px)`) and tilts `slot-text` letters up to 5 deg;
//! gpui has no per-element filter or text rotation, so the cells fade and slide only. The cell
//! width eases between the old and the new character (like the slot letter boxes) so a number that
//! gains a digit does not jump.
//!
//! ```
//! use mk_ui::motion::{NumberFormat, RollingText, TweenNumber};
//!
//! // In a view's state:
//! let mut price = RollingText::new("1,234");
//! price.set("1,239"); // only the last digit rolls
//! assert_eq!(price.text(), "1,239");
//! // in `render`: `price.element(window)` is a `Div` you can style further.
//!
//! // A counter that eases to its target and formats it for the locale:
//! let mut balance = TweenNumber::new(0.0).number_format(NumberFormat::EN.decimals(2));
//! balance.to(1234.5);
//! // in `render`: `let text = balance.text(window);` -> "0.00" ... "1,234.50"
//! # let _ = balance;
//! ```

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    Context, Div, FontWeight, Hsla, IntoElement, Pixels, Render, SharedString, Styled, Window, div,
    prelude::*, px,
};
use mk_theme::Theme;
use mk_theme::motion::Ease;

use super::{Lerp, Stagger, Tween, ease, now, reduced_motion, request_frame};

// ---------------------------------------------------------------------------------------------
// Pure model: which cells roll

/// Which way the characters roll.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RollDirection {
    /// The old character leaves through the top and the new one enters from the bottom: the
    /// number **grew** (web `direction = 1`).
    #[default]
    Up,
    /// The old character leaves through the bottom and the new one enters from the top: the number
    /// **shrank** (web `direction = -1`).
    Down,
}

impl RollDirection {
    /// `+1.0` for [`Up`](RollDirection::Up) (the new character starts below), `-1.0` for `Down`.
    pub fn sign(self) -> f32 {
        match self {
            Self::Up => 1.0,
            Self::Down => -1.0,
        }
    }

    /// The direction of a change `before` -> `after` of numbers written as text: [`Up`] when the
    /// digits grew, [`Down`] when they shrank (a leading `-` flips the order), `fallback` when
    /// neither has digits or they are equal.
    ///
    /// The digit sequences are compared as integers, which is exact for integers and for formats
    /// with a fixed number of decimals (`"1.50"` -> `"1.25"`); with a varying number of decimals
    /// (`"1.5"` -> `"1.25"`) pass the direction yourself ([`RollingText::set_with`]).
    ///
    /// ```
    /// use mk_ui::motion::RollDirection;
    /// let up = RollDirection::Up;
    /// assert_eq!(RollDirection::infer("1,239", "1,234", up), RollDirection::Down);
    /// assert_eq!(RollDirection::infer("99", "1.000", up), RollDirection::Up);
    /// assert_eq!(RollDirection::infer("-5", "-9", up), RollDirection::Down);
    /// assert_eq!(RollDirection::infer("abc", "abd", RollDirection::Down), RollDirection::Down);
    /// ```
    ///
    /// [`Up`]: RollDirection::Up
    /// [`Down`]: RollDirection::Down
    pub fn infer(before: &str, after: &str, fallback: Self) -> Self {
        let (Some(a), Some(b)) = (Magnitude::parse(before), Magnitude::parse(after)) else {
            return fallback;
        };
        match a.order(&b) {
            std::cmp::Ordering::Less => Self::Up,
            std::cmp::Ordering::Greater => Self::Down,
            std::cmp::Ordering::Equal => fallback,
        }
    }
}

/// A number read out of a string for ordering: sign and digits without leading zeros.
#[derive(Debug, PartialEq, Eq)]
struct Magnitude {
    negative: bool,
    digits: String,
}

impl Magnitude {
    fn parse(text: &str) -> Option<Self> {
        let digits: String = text.chars().filter(char::is_ascii_digit).collect();
        if digits.is_empty() {
            return None;
        }
        let first_digit = text.find(|c: char| c.is_ascii_digit())?;
        let negative = text[..first_digit].contains(['-', '\u{2212}']);
        let digits = digits.trim_start_matches('0').to_string();
        Some(Self { negative, digits })
    }

    fn order(&self, other: &Self) -> std::cmp::Ordering {
        let magnitude = |m: &Self| (m.digits.len(), m.digits.clone());
        let order = magnitude(self).cmp(&magnitude(other));
        let zero = |m: &Self| m.digits.is_empty();
        match (self.negative && !zero(self), other.negative && !zero(other)) {
            (false, false) => order,
            (true, true) => order.reverse(),
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
        }
    }
}

/// How the old and the new text line up cell by cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RollAlign {
    /// Align on the right edge so digits keep their place value (`999` -> `1,000` rolls the three
    /// units and brings the new cells in on the left). `rollDigits`. The default.
    #[default]
    Right,
    /// Align on the left edge, like running text (`slot-text`).
    Left,
}

/// One column of the old and the new text: the character that is there before and after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RollCell {
    pub before: Option<char>,
    pub after: Option<char>,
}

impl RollCell {
    /// Whether the cell animates: its visible character changes. A column that is blank in both
    /// (padding against a space) does not.
    pub fn rolls(&self) -> bool {
        let blank = |c: Option<char>| c.is_none_or(|c| c == ' ');
        self.before != self.after && !(blank(self.before) && blank(self.after))
    }
}

/// Lines `before` and `after` up (padding the shorter one) and returns every column of the result,
/// without the columns that are padding in both. Only the cells with [`RollCell::rolls`] move.
///
/// ```
/// use mk_ui::motion::{RollAlign, roll_diff};
/// let rolls = |a: &str, b: &str| -> Vec<char> {
///     roll_diff(a, b, RollAlign::Right).iter().filter(|c| c.rolls()).filter_map(|c| c.after).collect()
/// };
/// assert_eq!(rolls("1,234", "1,239"), ['9']);       // one digit
/// assert_eq!(rolls("1,299", "1,300"), ['3', '0', '0']); // tens carry
/// assert_eq!(rolls("999", "1,000"), ['1', ',', '0', '0', '0']);
/// ```
pub fn roll_diff(before: &str, after: &str, align: RollAlign) -> Vec<RollCell> {
    let old: Vec<char> = before.chars().collect();
    let new: Vec<char> = after.chars().collect();
    let width = old.len().max(new.len());
    let pick = |v: &[char], i: usize| -> Option<char> {
        let index = match align {
            RollAlign::Right => (i + v.len()).checked_sub(width)?,
            RollAlign::Left => i,
        };
        v.get(index).copied()
    };
    (0..width)
        .map(|i| RollCell {
            before: pick(&old, i),
            after: pick(&new, i),
        })
        .collect()
}

/// A [`RollCell`] at one instant: how far along it is and where its two characters are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RollFrame {
    pub cell: RollCell,
    /// Eased progress of this cell, `0..=1` (it may overshoot with a springy curve). `1.0` at rest.
    pub eased: f32,
}

impl RollFrame {
    /// Vertical offset of the old character, in line heights, positive downward.
    pub fn before_offset(&self, dir: RollDirection) -> f32 {
        -dir.sign() * self.eased
    }

    /// Vertical offset of the new character, in line heights, positive downward.
    pub fn after_offset(&self, dir: RollDirection) -> f32 {
        dir.sign() * (1.0 - self.eased)
    }

    /// Opacity of the old character.
    pub fn before_alpha(&self) -> f32 {
        (1.0 - self.eased).clamp(0.0, 1.0)
    }

    /// Opacity of the new character.
    pub fn after_alpha(&self) -> f32 {
        self.eased.clamp(0.0, 1.0)
    }
}

// ---------------------------------------------------------------------------------------------
// RollingText

/// Digits that roll (web `rollDigits`) or letters that roll (`slot-text`): a string written into a
/// row of fixed-width character cells where **only the cells that changed move**.
///
/// Keep it in your view's state and call [`set`](Self::set) when the text changes (calling it with
/// the same text is a no-op, so it is safe from `render`); in `render` use
/// [`element`](Self::element). It is also a view: `cx.new(|_| RollingText::new("0"))` and put the
/// entity in a `child(..)`; after `entity.update(cx, |t, cx| { t.set("42"); cx.notify(); })` it
/// animates itself.
///
/// - Presets: the default is `rollDigits` (500 ms, [`SIGNATURE`](ease::SIGNATURE), 30 ms between
///   cells, right-aligned); [`RollingText::slot`] is `slot-text` (300 ms, [`SLOT`](ease::SLOT), 45
///   ms between cells, left-aligned).
/// - **Tabular:** every digit cell is as wide as the widest digit of the font, so `1` and `0` take
///   the same room and the number does not shift while it rolls. Separators keep their own width
///   (locale separators included: `1.234,5`, `1 234,5`, `1,234.5`).
/// - **Cheap:** one animation for the whole row (one start instant, one frame request per frame),
///   no frames once the last cell lands, and under
///   [`reduced_motion`](super::reduced_motion) the text changes at once.
/// - Set the font explicitly (`.themed(&theme)` or the individual builders) so the cells are
///   measured with the font that paints them; otherwise the window's default text style is used.
///
/// ```
/// use std::time::Duration;
/// use mk_ui::motion::{RollDirection, RollingText};
///
/// let mut count = RollingText::new("1,234").stagger(Duration::from_millis(30));
/// assert!(count.set("1,235"));                  // the 4 rolls up: the number grew
/// assert_eq!(count.last_direction(), RollDirection::Up);
/// assert!(!count.set("1,235"));                 // same text: nothing to do
/// count.set_with("1,000", RollDirection::Down); // an explicit direction
///
/// let mut word = RollingText::slot("Save");     // slot-text
/// word.set("Saved");
/// ```
#[derive(Clone, Debug)]
pub struct RollingText {
    text: String,
    previous: String,
    start: Option<Instant>,
    total: Duration,
    direction: RollDirection,
    fallback: RollDirection,
    align: RollAlign,
    duration: Duration,
    stagger: Duration,
    ease: Ease,
    family: Option<SharedString>,
    size: Option<Pixels>,
    line_height: Option<Pixels>,
    weight: Option<FontWeight>,
    color: Option<Hsla>,
    metrics: RefCell<Metrics>,
}

/// Character advances for one font and size (measured once, reused every frame).
#[derive(Clone, Debug, Default)]
struct Metrics {
    key: Option<(SharedString, u32, u32)>,
    digit: f32,
    chars: HashMap<char, f32>,
}

impl RollingText {
    /// `rollDigits` timing: 500 ms per cell.
    pub const DIGITS_DURATION: Duration = Duration::from_millis(500);
    /// `rollDigits` timing: 30 ms between consecutive rolling cells.
    pub const DIGITS_STAGGER: Duration = Duration::from_millis(30);
    /// `slot-text` timing (`TIMING.slot`): 300 ms per letter.
    pub const SLOT_DURATION: Duration = Duration::from_millis(300);
    /// `slot-text` timing: 45 ms between letters.
    pub const SLOT_STAGGER: Duration = Duration::from_millis(45);

    /// `rollDigits` showing `text` with no animation.
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            previous: text.clone(),
            text,
            start: None,
            total: Duration::ZERO,
            direction: RollDirection::Up,
            fallback: RollDirection::Up,
            align: RollAlign::Right,
            duration: Self::DIGITS_DURATION,
            stagger: Self::DIGITS_STAGGER,
            ease: ease::SIGNATURE,
            family: None,
            size: None,
            line_height: None,
            weight: None,
            color: None,
            metrics: RefCell::default(),
        }
    }

    /// `slot-text` showing `text`: letters roll left-aligned, 300 ms each, 45 ms apart, with the
    /// springy `SLOT` curve, [`Down`](RollDirection::Down) when the text is not a number.
    pub fn slot(text: impl Into<String>) -> Self {
        Self::new(text)
            .align(RollAlign::Left)
            .duration(Self::SLOT_DURATION)
            .stagger(Self::SLOT_STAGGER)
            .ease(ease::SLOT)
            .direction(RollDirection::Down)
    }

    /// How long each cell takes to roll.
    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = duration;
        self
    }

    /// Delay between consecutive rolling cells (left to right).
    pub fn stagger(mut self, gap: Duration) -> Self {
        self.stagger = gap;
        self
    }

    /// The curve of each cell (default [`SIGNATURE`](ease::SIGNATURE)).
    pub fn ease(mut self, ease: Ease) -> Self {
        self.ease = ease;
        self
    }

    /// How old and new text line up (default [`RollAlign::Right`]).
    pub fn align(mut self, align: RollAlign) -> Self {
        self.align = align;
        self
    }

    /// The direction [`set`](Self::set) uses when the change is not numeric (or the numbers are
    /// equal). Default [`Up`](RollDirection::Up).
    pub fn direction(mut self, fallback: RollDirection) -> Self {
        self.fallback = fallback;
        self
    }

    /// Font family of the cells.
    pub fn font_family(mut self, family: impl Into<SharedString>) -> Self {
        self.family = Some(family.into());
        self
    }

    /// Font size of the cells.
    pub fn text_size(mut self, size: Pixels) -> Self {
        self.size = Some(size);
        self
    }

    /// Height of a cell (a line). Default 1.3 times the font size.
    pub fn line_height(mut self, height: Pixels) -> Self {
        self.line_height = Some(height);
        self
    }

    /// Font weight of the cells.
    pub fn font_weight(mut self, weight: FontWeight) -> Self {
        self.weight = Some(weight);
        self
    }

    /// Text colour of the cells.
    pub fn text_color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// The theme's UI font, body size and text colour.
    pub fn themed(self, theme: &Theme) -> Self {
        let ty = theme.typography;
        self.font_family(ty.ui_family)
            .text_size(px(ty.ui_size_md))
            .text_color(theme.colors.text)
    }

    /// The theme's monospace font and size (every glyph already has the same width).
    pub fn monospace(self, theme: &Theme) -> Self {
        let ty = theme.typography;
        self.font_family(ty.mono_family)
            .text_size(px(ty.mono_size))
            .text_color(theme.colors.text)
    }

    /// The text being shown (the target while it rolls).
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The direction of the last roll (see [`direction`](Self::direction) for the fallback).
    pub fn last_direction(&self) -> RollDirection {
        self.direction
    }

    /// Changes the text, rolling the cells that differ in the direction of the change (see
    /// [`RollDirection::infer`]). Returns whether a roll started. A running roll lands at once and
    /// the new one starts from the finished text (like the web). Under reduced motion the text
    /// changes at once and nothing rolls.
    pub fn set(&mut self, text: impl Into<String>) -> bool {
        let text = text.into();
        let dir = RollDirection::infer(&self.text, &text, self.fallback);
        self.set_with(text, dir)
    }

    /// [`set`](Self::set) with an explicit direction.
    pub fn set_with(&mut self, text: impl Into<String>, direction: RollDirection) -> bool {
        let text = text.into();
        if text == self.text {
            return false;
        }
        let rolling = roll_diff(&self.text, &text, self.align)
            .iter()
            .filter(|c| c.rolls())
            .count();
        self.previous = std::mem::replace(&mut self.text, text);
        if reduced_motion() || rolling == 0 || self.duration.is_zero() {
            self.previous.clone_from(&self.text);
            self.start = None;
            self.total = Duration::ZERO;
            return false;
        }
        self.direction = direction;
        self.total = Stagger::new(self.duration, self.stagger, Duration::ZERO).total(rolling);
        self.start = Some(now());
        true
    }

    /// Shows `text` at once, with no roll (initial value, a reset).
    pub fn jump_to(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.previous.clone_from(&self.text);
        self.start = None;
        self.total = Duration::ZERO;
    }

    /// Whether a roll is still going on now.
    pub fn is_rolling(&self) -> bool {
        self.is_rolling_at(now())
    }

    /// Whether a roll is still going on at `at`.
    pub fn is_rolling_at(&self, at: Instant) -> bool {
        !reduced_motion()
            && self
                .start
                .is_some_and(|s| at.saturating_duration_since(s) < self.total)
    }

    /// Every column at `at` (the old and the new character and how far each is). At rest every
    /// frame has `before == after` and `eased == 1.0`.
    pub fn cells_at(&self, at: Instant) -> Vec<RollFrame> {
        let (Some(start), true) = (self.start, self.is_rolling_at(at)) else {
            return roll_diff(&self.text, &self.text, self.align)
                .into_iter()
                .map(|cell| RollFrame { cell, eased: 1.0 })
                .collect();
        };
        let elapsed = at.saturating_duration_since(start);
        let gap = Stagger::new(self.duration, self.stagger, Duration::ZERO);
        let mut rank = 0;
        roll_diff(&self.previous, &self.text, self.align)
            .into_iter()
            .map(|cell| {
                if !cell.rolls() {
                    return RollFrame {
                        cell: RollCell {
                            before: cell.after,
                            after: cell.after,
                        },
                        eased: 1.0,
                    };
                }
                let t = gap.progress(elapsed, rank);
                rank += 1;
                RollFrame {
                    cell,
                    eased: self.ease.solve(t),
                }
            })
            .collect()
    }

    /// The row as a [`Div`] (so you can keep styling it): a horizontal strip of character cells.
    /// Asks for the next frame only while a roll is running.
    pub fn element(&self, window: &Window) -> Div {
        let at = now();
        if self.is_rolling_at(at) {
            request_frame(window);
        }

        let mut style = window.text_style();
        if let Some(family) = &self.family {
            style.font_family = family.clone();
        }
        if let Some(weight) = self.weight {
            style.font_weight = weight;
        }
        let size = self
            .size
            .unwrap_or_else(|| style.font_size.to_pixels(window.rem_size()));
        let line = self
            .line_height
            .unwrap_or_else(|| px((f32::from(size) * 1.3).round()));
        let lh = f32::from(line);
        let font = style.font();

        self.metrics_for(window, &font, size);
        let dir = self.direction;
        let frames = self.cells_at(at);
        let cells = frames
            .iter()
            .filter_map(|f| self.cell(f, dir, lh, window, &font, size));

        div()
            .flex()
            .flex_row()
            .flex_none()
            .items_start()
            .whitespace_nowrap()
            .h(line)
            .font_family(style.font_family.clone())
            .font_weight(style.font_weight)
            .text_size(size)
            .line_height(line)
            .when_some(self.color, |d, c| d.text_color(c))
            .children(cells)
    }

    fn metrics_for(&self, window: &Window, font: &gpui::Font, size: Pixels) {
        let key = (
            font.family.clone(),
            f32::from(size).to_bits(),
            font.weight.0.to_bits(),
        );
        let mut m = self.metrics.borrow_mut();
        if m.key.as_ref() == Some(&key) {
            return;
        }
        *m = Metrics {
            key: Some(key),
            digit: 0.0,
            chars: HashMap::new(),
        };
        let font_id = window.text_system().resolve_font(font);
        let advance = |ch: char| {
            window
                .text_system()
                .advance(font_id, size, ch)
                .map_or(f32::from(size) * 0.55, |s| f32::from(s.width))
        };
        m.digit = ('0'..='9').map(advance).fold(0.0, f32::max);
    }

    /// Width of `ch` in the measured font: every digit as wide as the widest one.
    fn width_of(&self, ch: char, window: &Window, font: &gpui::Font, size: Pixels) -> f32 {
        let mut m = self.metrics.borrow_mut();
        if ch.is_ascii_digit() {
            return m.digit;
        }
        if let Some(w) = m.chars.get(&ch) {
            return *w;
        }
        let font_id = window.text_system().resolve_font(font);
        let w = window
            .text_system()
            .advance(font_id, size, ch)
            .map_or(f32::from(size) * 0.55, |s| f32::from(s.width));
        m.chars.insert(ch, w);
        w
    }

    fn cell(
        &self,
        frame: &RollFrame,
        dir: RollDirection,
        lh: f32,
        window: &Window,
        font: &gpui::Font,
        size: Pixels,
    ) -> Option<Div> {
        let width = |c: Option<char>| c.map_or(0.0, |c| self.width_of(c, window, font, size));
        let glyph = |c: char, w: f32, top: f32, alpha: f32| {
            div()
                .absolute()
                .top(px(top * lh))
                .left_0()
                .w(px(w))
                .h(px(lh))
                .text_center()
                .opacity(alpha)
                .child(c.to_string())
        };
        let cell = frame.cell;
        if !cell.rolls() {
            let ch = cell.after?;
            let w = width(Some(ch));
            return Some(
                div()
                    .flex_none()
                    .w(px(w))
                    .h(px(lh))
                    .text_center()
                    .child(ch.to_string()),
            );
        }
        let (wb, wa) = (width(cell.before), width(cell.after));
        let e = frame.eased;
        let cell_w = f32::lerp(wb, wa, e.clamp(0.0, 1.0));
        let mut out = div()
            .relative()
            .flex_none()
            .overflow_hidden()
            .w(px(cell_w))
            .h(px(lh));
        if let Some(b) = cell.before.filter(|_| frame.before_alpha() > 0.0) {
            out = out.child(glyph(b, wb, frame.before_offset(dir), frame.before_alpha()));
        }
        if let Some(a) = cell.after.filter(|_| frame.after_alpha() > 0.0) {
            out = out.child(glyph(a, wa, frame.after_offset(dir), frame.after_alpha()));
        }
        Some(out)
    }
}

impl Render for RollingText {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.element(window)
    }
}

// ---------------------------------------------------------------------------------------------
// NumberFormat

/// Formats a number with grouping and decimal separators (the part of `Intl.NumberFormat` a counter
/// needs). The presets cover the common locales; [`TweenNumber::number_format`] and
/// [`NumberFormat::format`] take it, and any `Fn(f64) -> String` works too.
///
/// ```
/// use mk_ui::motion::NumberFormat;
/// assert_eq!(NumberFormat::EN.format(1234567.891), "1,234,568");
/// assert_eq!(NumberFormat::ES.decimals(2).format(1234.5), "1.234,50");
/// assert_eq!(NumberFormat::FR.decimals(1).format(-1234.56), "-1\u{202f}234,6");
/// assert_eq!(NumberFormat::EN.decimals(2).prefix("$").format(9.5), "$9.50");
/// assert_eq!(NumberFormat::NONE.format(1234.0), "1234");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumberFormat {
    group: &'static str,
    decimal: &'static str,
    decimals: usize,
    prefix: &'static str,
    suffix: &'static str,
}

impl NumberFormat {
    /// No grouping, a dot, no decimals: `1234`.
    pub const NONE: Self = Self::new("", ".");
    /// `1,234.5` (English, Mexican Spanish).
    pub const EN: Self = Self::new(",", ".");
    /// `1.234,5` (Spanish, German, Italian, Portuguese).
    pub const ES: Self = Self::new(".", ",");
    /// `1 234,5` with a narrow no-break space (French).
    pub const FR: Self = Self::new("\u{202f}", ",");

    /// A format with the given group and decimal separators and no decimals.
    pub const fn new(group: &'static str, decimal: &'static str) -> Self {
        Self {
            group,
            decimal,
            decimals: 0,
            prefix: "",
            suffix: "",
        }
    }

    /// Digits after the decimal separator (rounded, always shown).
    #[must_use]
    pub const fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = decimals;
        self
    }

    /// Text before the number (a currency symbol), after the sign.
    #[must_use]
    pub const fn prefix(mut self, prefix: &'static str) -> Self {
        self.prefix = prefix;
        self
    }

    /// Text after the number (`%`, ` ms`).
    #[must_use]
    pub const fn suffix(mut self, suffix: &'static str) -> Self {
        self.suffix = suffix;
        self
    }

    /// `value` as text. Non-finite values give `"-"`.
    pub fn format(&self, value: f64) -> String {
        if !value.is_finite() {
            return "-".to_string();
        }
        let fixed = format!("{:.*}", self.decimals, value.abs());
        let (int, frac) = fixed.split_once('.').unwrap_or((&fixed, ""));
        let mut out = String::with_capacity(fixed.len() + 8);
        let negative = value < 0.0 && fixed.bytes().any(|b| b.is_ascii_digit() && b != b'0');
        if negative {
            out.push('-');
        }
        out.push_str(self.prefix);
        let n = int.len();
        for (i, ch) in int.chars().enumerate() {
            if i > 0 && (n - i) % 3 == 0 {
                out.push_str(self.group);
            }
            out.push(ch);
        }
        if !frac.is_empty() {
            out.push_str(self.decimal);
            out.push_str(frac);
        }
        out.push_str(self.suffix);
        out
    }

    /// This format as a callback for [`TweenNumber::format`].
    pub fn callback(self) -> impl Fn(f64) -> String + 'static {
        move |v| self.format(v)
    }
}

// ---------------------------------------------------------------------------------------------
// TweenNumber

/// An `f64` that [`Lerp`]s with `f64` precision (so a large balance is exact when it lands).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Num(f64);

impl Lerp for Num {
    fn lerp(a: Self, b: Self, t: f32) -> Self {
        Self(a.0 + (b.0 - a.0) * f64::from(t))
    }
}

/// A number that counts to its new value (web `countTo` / `tweenNumber`): 0.6 s with the `FLOW`
/// curve, always **continuing from the value shown** (retargeting mid-count never jumps), formatted
/// by a callback. Keep it in your view's state; it is a [`Tween`] underneath.
///
/// - [`to`](Self::to) counts to a new target (the same target is a no-op, safe from `render`);
///   [`set`](Self::set) jumps.
/// - [`text`](Self::text) (in `render`) returns the formatted current value and asks for the next
///   frame only while it is counting; at rest it asks for nothing.
/// - The format is any `Fn(f64) -> String` ([`format`](Self::format)) or a [`NumberFormat`]
///   ([`number_format`](Self::number_format)); the default rounds to an integer.
/// - Under reduced motion it shows the target at once.
/// - Pair it with [`RollingText`] to roll the digits of the settled value instead of counting.
///
/// ```
/// use mk_ui::motion::TweenNumber;
///
/// let mut visits = TweenNumber::new(0.0).format(|v| format!("{v:.0} visits"));
/// visits.to(1250.0);
/// assert_eq!(visits.target(), 1250.0);
/// // in `render`: `div().child(visits.text(window))`
/// assert_eq!(visits.format_value(3.0), "3 visits");
/// ```
#[derive(Clone)]
pub struct TweenNumber {
    tween: Tween<Num>,
    duration: Duration,
    ease: Ease,
    format: Rc<dyn Fn(f64) -> String>,
}

impl fmt::Debug for TweenNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TweenNumber")
            .field("value", &self.value())
            .field("target", &self.target())
            .field("duration", &self.duration)
            .finish_non_exhaustive()
    }
}

impl TweenNumber {
    /// `TIMING.number`: 0.6 s.
    pub const DURATION: Duration = Duration::from_millis(600);

    /// At rest on `value`, formatted as an integer.
    pub fn new(value: f64) -> Self {
        Self {
            tween: Tween::new(Num(value)),
            duration: Self::DURATION,
            ease: ease::FLOW,
            format: Rc::new(|v| format!("{}", v.round())),
        }
    }

    /// The formatting callback (default: round to an integer).
    pub fn format(mut self, format: impl Fn(f64) -> String + 'static) -> Self {
        self.format = Rc::new(format);
        self
    }

    /// Formats with a [`NumberFormat`].
    pub fn number_format(self, format: NumberFormat) -> Self {
        self.format(format.callback())
    }

    /// How long counting takes (default 0.6 s; the web uses 0.7 s for prices).
    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = duration;
        self
    }

    /// The curve of the count (default [`FLOW`](ease::FLOW)).
    pub fn ease(mut self, ease: Ease) -> Self {
        self.ease = ease;
        self
    }

    /// Counts to `target` from the value shown now. A non-finite target jumps.
    pub fn to(&mut self, target: f64) {
        if !target.is_finite() {
            self.set(0.0);
            return;
        }
        self.tween.to(Num(target), self.duration, self.ease);
    }

    /// Shows `value` at once.
    pub fn set(&mut self, value: f64) {
        self.tween.set(Num(value));
    }

    /// The value shown now.
    pub fn value(&self) -> f64 {
        self.tween.value().0
    }

    /// The value shown at `at`.
    pub fn value_at(&self, at: Instant) -> f64 {
        self.tween.value_at(at).0
    }

    /// Where it is counting to (the value at rest).
    pub fn target(&self) -> f64 {
        self.tween.target().0
    }

    /// Whether it is still counting now.
    pub fn is_running(&self) -> bool {
        self.tween.is_running()
    }

    /// `value` through the formatting callback.
    pub fn format_value(&self, value: f64) -> String {
        (self.format)(value)
    }

    /// For `render`: the value now, plus a frame request while it is counting.
    pub fn tick(&self, window: &Window) -> f64 {
        self.tween.tick(window).0
    }

    /// For `render`: the formatted value now, plus a frame request while it is counting.
    pub fn text(&self, window: &Window) -> String {
        (self.format)(self.tick(window))
    }

    /// The formatted value at `at` (no frame request).
    pub fn text_at(&self, at: Instant) -> String {
        (self.format)(self.value_at(at))
    }
}

// ---------------------------------------------------------------------------------------------
// Tests

#[cfg(test)]
mod tests {
    use gpui::{AppContext, TestAppContext};

    use super::*;
    use crate::motion::testing::{
        self, FrameProbe, advance, freeze_clock, reduced_motion_override,
    };

    const MS: fn(u64) -> Duration = Duration::from_millis;

    fn rolls(a: &str, b: &str) -> Vec<(usize, char)> {
        roll_diff(a, b, RollAlign::Right)
            .iter()
            .enumerate()
            .filter(|(_, c)| c.rolls())
            .filter_map(|(i, c)| c.after.map(|ch| (i, ch)))
            .collect()
    }

    // --- which cells roll ---

    #[test]
    fn only_the_changed_digits_roll() {
        assert_eq!(rolls("1,234", "1,239"), [(4, '9')]);
        assert_eq!(rolls("1,234", "1,284"), [(3, '8')]);
        assert_eq!(rolls("1,234", "1,234"), []);
        // the separator and the untouched digits never move
        let cells = roll_diff("1,234", "1,239", RollAlign::Right);
        assert_eq!(cells.iter().filter(|c| c.rolls()).count(), 1);
        assert_eq!(cells.len(), 5);
    }

    #[test]
    fn digits_align_on_the_right_when_the_length_changes() {
        // 99 -> 100: the new leading cell rolls in, both units roll, nothing else
        let cells = roll_diff("99", "100", RollAlign::Right);
        assert_eq!(cells.len(), 3);
        assert_eq!(
            cells[0],
            RollCell {
                before: None,
                after: Some('1')
            }
        );
        assert!(cells.iter().all(RollCell::rolls));
        // 100 -> 99: the leading cell leaves
        let cells = roll_diff("100", "99", RollAlign::Right);
        assert_eq!(
            cells[0],
            RollCell {
                before: Some('1'),
                after: None
            }
        );
        // 1,000 -> 999 keeps the three units aligned
        let all = roll_diff("1,000", "999", RollAlign::Right);
        assert_eq!(all.iter().filter(|c| c.rolls()).count(), 5);
        // 10 -> 11 only the units roll
        assert_eq!(rolls("10", "11"), [(1, '1')]);
    }

    #[test]
    fn locale_separators_are_just_cells() {
        // 1.234,5 -> 1.234,9 (Spanish): one cell
        assert_eq!(rolls("1.234,5", "1.234,9"), [(6, '9')]);
        // 1 234 -> 1 239 (French narrow no-break space): one cell
        assert_eq!(rolls("1\u{202f}234", "1\u{202f}239"), [(4, '9')]);
        // a separator that changes (dot -> comma) rolls on its own
        assert_eq!(rolls("1.5", "1,5"), [(1, ',')]);
    }

    #[test]
    fn padding_against_a_space_does_not_roll() {
        // blank in both: no roll
        let c = RollCell {
            before: None,
            after: Some(' '),
        };
        assert!(!c.rolls());
        let c = RollCell {
            before: Some(' '),
            after: Some('7'),
        };
        assert!(c.rolls());
    }

    #[test]
    fn left_alignment_for_slot_text() {
        let cells = roll_diff("Save", "Saved", RollAlign::Left);
        assert_eq!(cells.iter().filter(|c| c.rolls()).count(), 1);
        assert_eq!(
            cells[4],
            RollCell {
                before: None,
                after: Some('d')
            }
        );
    }

    #[test]
    fn direction_follows_the_change() {
        let up = RollDirection::Up;
        assert_eq!(
            RollDirection::infer("1,234", "1,235", up),
            RollDirection::Up
        );
        assert_eq!(
            RollDirection::infer("1,235", "1,234", up),
            RollDirection::Down
        );
        assert_eq!(RollDirection::infer("99", "100", up), RollDirection::Up);
        assert_eq!(RollDirection::infer("100", "99", up), RollDirection::Down);
        assert_eq!(RollDirection::infer("-3", "-5", up), RollDirection::Down);
        assert_eq!(
            RollDirection::infer("-3", "2", RollDirection::Down),
            RollDirection::Up
        );
        assert_eq!(
            RollDirection::infer("007", "7", RollDirection::Down),
            RollDirection::Down
        );
        assert_eq!(
            RollDirection::infer("Save", "Saved", RollDirection::Down),
            RollDirection::Down
        );
    }

    // --- timeline ---

    #[test]
    fn rolling_cells_stagger_and_land() {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let mut t = RollingText::new("1,299");
        assert!(t.set("1,300"));
        assert_eq!(t.direction, RollDirection::Up);
        let t0 = now();
        // three cells roll (3, 0, 0): 500 ms each, 30 ms apart
        assert_eq!(t.total, MS(560));
        assert!(t.is_rolling_at(t0));

        let frames = t.cells_at(t0 + MS(100));
        let rolling: Vec<&RollFrame> = frames.iter().filter(|f| f.cell.rolls()).collect();
        assert_eq!(rolling.len(), 3);
        assert!(rolling[0].eased > rolling[1].eased && rolling[1].eased > rolling[2].eased);
        // cells that do not change are at rest
        assert!(
            frames
                .iter()
                .filter(|f| !f.cell.rolls())
                .all(|f| f.eased == 1.0)
        );

        // old and new are offset by one line height in opposite ways, and cross-fade
        let f = rolling[0];
        assert!(
            f.before_offset(RollDirection::Up) < 0.0 && f.after_offset(RollDirection::Up) > 0.0
        );
        assert!(
            f.before_offset(RollDirection::Down) > 0.0 && f.after_offset(RollDirection::Down) < 0.0
        );
        assert!((f.before_alpha() + f.after_alpha() - 1.0).abs() < 1e-6);

        // after the last cell lands the roll is over and the frames are plain
        advance(MS(560));
        assert!(!t.is_rolling());
        assert!(
            t.cells_at(now())
                .iter()
                .all(|f| !f.cell.rolls() && f.eased == 1.0)
        );
        assert_eq!(t.text(), "1,300");
    }

    #[test]
    fn setting_while_rolling_finishes_the_previous_roll() {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let mut t = RollingText::new("10");
        t.set("20");
        advance(MS(100));
        t.set("25");
        // the new roll starts from the text that was being shown as the target: only the units
        let frames = t.cells_at(now());
        assert_eq!(frames.iter().filter(|f| f.cell.rolls()).count(), 1);
        assert_eq!(frames[0].cell.before, Some('2'));
    }

    #[test]
    fn reduced_motion_changes_the_text_at_once() {
        let _r = reduced_motion_override(true);
        let mut t = RollingText::new("1,234");
        assert!(!t.set("1,239"));
        assert_eq!(t.text(), "1,239");
        assert!(!t.is_rolling());
        assert!(t.cells_at(now()).iter().all(|f| !f.cell.rolls()));
    }

    // --- NumberFormat ---

    #[test]
    fn number_format_handles_locales_signs_and_rounding() {
        assert_eq!(NumberFormat::EN.format(0.0), "0");
        assert_eq!(NumberFormat::EN.format(999.0), "999");
        assert_eq!(NumberFormat::EN.format(1000.0), "1,000");
        assert_eq!(NumberFormat::EN.format(-1234567.0), "-1,234,567");
        assert_eq!(NumberFormat::EN.decimals(2).format(1234.5), "1,234.50");
        assert_eq!(NumberFormat::ES.decimals(1).format(1234.56), "1.234,6");
        assert_eq!(
            NumberFormat::FR.format(1_000_000.0),
            "1\u{202f}000\u{202f}000"
        );
        // -0.4 rounds to 0 and loses its sign
        assert_eq!(NumberFormat::EN.format(-0.4), "0");
        assert_eq!(NumberFormat::EN.suffix("%").format(12.0), "12%");
        assert_eq!(NumberFormat::EN.format(f64::NAN), "-");
    }

    // --- TweenNumber ---

    #[test]
    fn tween_number_counts_retargets_without_jumping_and_lands_exactly() {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let mut n = TweenNumber::new(0.0);
        n.to(1000.0);
        let t0 = now();
        assert_eq!(n.value_at(t0), 0.0);
        let mid = n.value_at(t0 + MS(200));
        assert!(mid > 0.0 && mid < 1000.0, "{mid}");
        advance(MS(200));
        let before = n.value();
        n.to(-500.0);
        assert!((n.value() - before).abs() < 1e-9, "jumped");
        advance(TweenNumber::DURATION);
        assert_eq!(n.value(), -500.0);
        assert!(!n.is_running());
        // same target: no restart
        n.to(-500.0);
        assert!(!n.is_running());
    }

    #[test]
    fn tween_number_precision_and_format() {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let mut n = TweenNumber::new(0.0).number_format(NumberFormat::EN.decimals(2));
        n.to(123_456_789.123);
        advance(MS(700));
        assert_eq!(n.value(), 123_456_789.123);
        assert_eq!(n.text_at(now()), "123,456,789.12");
        let default = TweenNumber::new(41.6);
        assert_eq!(default.text_at(now()), "42");
    }

    #[test]
    fn tween_number_under_reduced_motion_is_instant() {
        let _r = reduced_motion_override(true);
        let mut n = TweenNumber::new(0.0);
        n.to(99.0);
        assert_eq!(n.value(), 99.0);
        assert!(!n.is_running());
    }

    // --- in a gpui window ---

    /// Both widgets in a window; the wrapper has no width of its own (it hugs the row).
    struct Host {
        rolling: RollingText,
        count: TweenNumber,
        counted: String,
    }

    impl Host {
        fn new(text: &str) -> Self {
            Self {
                rolling: RollingText::new(text)
                    .font_family("Test")
                    .text_size(px(10.0))
                    .line_height(px(12.0)),
                count: TweenNumber::new(0.0),
                counted: String::new(),
            }
        }
    }

    impl Render for Host {
        fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            self.counted = self.count.text(window);
            div().size_full().child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .debug_selector(|| "roll".to_string())
                    .child(self.rolling.element(window)),
            )
        }
    }

    fn roll_width(vcx: &mut gpui::VisualTestContext) -> f32 {
        let b = vcx.debug_bounds("roll").expect("roll bounds");
        f32::from(b.size.width)
    }

    #[gpui::test]
    fn the_row_never_shifts_while_digits_roll_and_rests_at_zero_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Host::new("1,234"));
        let rest = roll_width(vcx);
        assert!(rest > 0.0);
        testing::assert_idle(vcx);

        // same length: every frame of the roll has exactly the width of the text at rest
        view.update(vcx, |v, _| v.rolling.set("1,239"));
        let probe = FrameProbe::start();
        for _ in 0..8 {
            testing::render_frame(vcx);
            assert!((roll_width(vcx) - rest).abs() < 0.01, "shifted");
            advance(MS(80));
        }
        assert!(probe.requested() > 0, "a roll asks for frames");
        testing::settle(vcx);
        assert!((roll_width(vcx) - rest).abs() < 0.01);
        testing::assert_idle(vcx);

        // one more digit: the row grows smoothly to the new width, never past it
        view.update(vcx, |v, _| v.rolling.jump_to("999"));
        testing::render_frame(vcx);
        let three = roll_width(vcx);
        view.update(vcx, |v, _| v.rolling.set("1,000"));
        let final_w = three + 2.0 * (rest - three) / 2.0; // five cells: 1 , 0 0 0
        let mut last = 0.0;
        for _ in 0..12 {
            testing::render_frame(vcx);
            let w = roll_width(vcx);
            assert!(
                w >= three - 0.01 && w <= final_w + 0.01,
                "{w} outside {three}..{final_w}"
            );
            assert!(w >= last - 0.01, "width went back: {last} -> {w}");
            last = w;
            advance(MS(80));
        }
        testing::settle(vcx);
        assert!((roll_width(vcx) - rest).abs() < 0.01);
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_view_changes_at_once_and_never_asks_for_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Host::new("10"));
        view.update(vcx, |v, _| {
            v.rolling.set("20");
            v.count.to(500.0);
        });
        testing::assert_idle(vcx);
        assert_eq!(
            view.read_with(vcx, |v, _| v.rolling.text().to_string()),
            "20"
        );
        assert_eq!(view.read_with(vcx, |v, _| v.counted.clone()), "500");
    }

    #[gpui::test]
    fn counting_asks_for_frames_only_while_it_counts(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Host::new("0"));
        testing::assert_idle(vcx);
        view.update(vcx, |v, _| v.count.to(100.0));
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert!(probe.requested() > 0);
        testing::settle(vcx);
        assert_eq!(view.read_with(vcx, |v, _| v.counted.clone()), "100");
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn rolling_text_works_as_a_view(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        struct Parent(gpui::Entity<RollingText>);
        impl Render for Parent {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().child(self.0.clone())
            }
        }
        let (parent, vcx) =
            crate::testing::open_window(cx, |_, cx| Parent(cx.new(|_| RollingText::new("7"))));
        testing::assert_idle(vcx);
        let entity = parent.read_with(vcx, |p, _| p.0.clone());
        entity.update(vcx, |t, cx| {
            t.set("8");
            cx.notify();
        });
        testing::render_frame(vcx);
        assert!(entity.read_with(vcx, |t, _| t.is_rolling()));
        testing::settle(vcx);
        testing::assert_idle(vcx);
    }
}
