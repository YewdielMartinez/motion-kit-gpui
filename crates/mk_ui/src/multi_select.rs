//! `MultiSelect`: a combobox field holding the chosen options as chips plus a filtered option
//! list.
//!
//! Ported from `components/multi-select/` (web). The field is the web one: 12 px radius on
//! `surface_3` (or a hairline for `outlined`), 28 px `accent_soft` chips, a clear button and a
//! chevron that turns while the list is open, and a 0.2 s `accent` 35 % focus ring. Typing filters
//! the options with the kit's fuzzy matcher (accents ignored) and marks the matched letters; the
//! list is as wide as the field, flips above it near the bottom edge, and the active option sits
//! on a gliding `accent_soft` pill. Chosen options draw their check in 350 ms; chips pop in, FLIP
//! as they move and fold away at 0.8 scale (`motion::chips`). Reaching `max` shakes the field.
//!
//! Keyboard: `Up` / `Down` open and move, `Enter` toggles the active option, `Esc` closes (or
//! clears the query), `Backspace` on an empty query arms the last chip and then removes it, `Tab`
//! closes and moves on, `Shift+Tab` closes and moves back.
//!
//! ```ignore
//! let multi = cx.new(|cx| {
//!     MultiSelect::new("labels", theme, cx)
//!         .options([
//!             MultiSelectOption::new("rust", "Rust").group("Lenguajes"),
//!             MultiSelectOption::new("gpui", "GPUI").group("Lenguajes"),
//!         ])
//!         .value(["rust"])
//!         .max(3)
//!         .width(320.0)
//! });
//! ```

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, ElementId, Entity, EventEmitter, IntoElement,
    MouseButton, ParentElement, Render, Rgba, SharedString, Size, Styled, Subscription, Window,
    canvas, div, prelude::*, px,
};
use mk_icons::{Icon, icon};
use mk_theme::{Theme, motion::ease};

use crate::chip::{Chip, ChipTagSize};
use crate::combo_panel::{ComboHover, ComboPanel, ComboPick, ComboRow, reveal_active};
use crate::menu::{MenuDismissFn, MorphMenuElement};
use crate::motion::{self, ChipMotion, IndicatorMotion, Morph, SlideIndicator, Tween};
use crate::positioner::{Align, Side};
use crate::text_field::{Nav, TextField, TextFieldBoundary, TextFieldEvent};

/// Field size (`data-mk-size`): `sm` 36 px, `md` 44 px (default), `lg` 52 px.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MultiSelectSize {
    Sm,
    #[default]
    Md,
    Lg,
}

/// `filled` (default, a tonal fill) or `outlined` (no fill, a hairline).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MultiSelectVariant {
    #[default]
    Filled,
    Outlined,
}

/// One option.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiSelectOption {
    pub value: SharedString,
    pub label: SharedString,
    pub group: Option<SharedString>,
    pub hint: Option<SharedString>,
    pub disabled: bool,
}

impl MultiSelectOption {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            group: None,
            hint: None,
            disabled: false,
        }
    }

    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Texts the field writes. `{label}` and `{max}` are replaced; defaults are the web Spanish ones.
#[derive(Clone, Debug)]
pub struct MultiSelectLabels {
    pub clear_all: SharedString,
    pub remove: SharedString,
    pub no_results: SharedString,
    pub search: SharedString,
    pub name: SharedString,
}

impl Default for MultiSelectLabels {
    fn default() -> Self {
        Self {
            clear_all: "Quitar todo".into(),
            remove: "Quitar {label}".into(),
            no_results: "Sin coincidencias".into(),
            search: "Buscar…".into(),
            name: "Selección".into(),
        }
    }
}

/// What a [`MultiSelect`] tells its owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MultiSelectEvent {
    Changed(Vec<SharedString>),
}

struct Metrics {
    min_height: f32,
    pad_y: f32,
    pad_l: f32,
    pad_r: f32,
    chip: ChipTagSize,
}

fn metrics(size: MultiSelectSize) -> Metrics {
    match size {
        MultiSelectSize::Sm => Metrics {
            min_height: 36.0,
            pad_y: 4.0,
            pad_l: 6.4,
            pad_r: 4.8,
            chip: ChipTagSize::Sm,
        },
        MultiSelectSize::Md => Metrics {
            min_height: 44.0,
            pad_y: 5.6,
            pad_l: 8.0,
            pad_r: 6.4,
            chip: ChipTagSize::Md,
        },
        MultiSelectSize::Lg => Metrics {
            min_height: 52.0,
            pad_y: 7.2,
            pad_l: 10.4,
            pad_r: 8.0,
            chip: ChipTagSize::Lg,
        },
    }
}

/// The dropdown entity. See the [module docs](crate::multi_select).
pub struct MultiSelect {
    id: SharedString,
    theme: Theme,
    options: Vec<MultiSelectOption>,
    value: Vec<SharedString>,
    input: Entity<TextField>,
    chips: ChipMotion,
    departing: Vec<(SharedString, SharedString)>,
    check_starts: HashMap<SharedString, Instant>,
    max: usize,
    placeholder: SharedString,
    labels: MultiSelectLabels,
    last_placeholder: SharedString,
    open: bool,
    highlighted: Option<usize>,
    close_on_select: bool,
    disabled: bool,
    size: MultiSelectSize,
    variant: MultiSelectVariant,
    width: Option<f32>,
    armed: Option<SharedString>,
    shaken_at: Option<Instant>,
    scroll: gpui::ScrollHandle,
    indicator: SlideIndicator,
    morph: Morph,
    chevron: Tween<f32>,
    ring: Tween<f32>,
    field_bounds: Rc<Cell<Option<Bounds<gpui::Pixels>>>>,
    panel_size: Rc<Cell<Option<Size<gpui::Pixels>>>>,
    panel_bounds: Rc<Cell<Bounds<gpui::Pixels>>>,
    resolved_side: Rc<Cell<Side>>,
    subs: Option<(Subscription, Subscription)>,
}

impl EventEmitter<MultiSelectEvent> for MultiSelect {}

impl MultiSelect {
    pub fn new(id: impl Into<SharedString>, theme: Theme, cx: &mut Context<Self>) -> Self {
        let labels = MultiSelectLabels::default();
        let input = cx.new(|cx| {
            TextField::new(theme, cx)
                .bare()
                .font_size(14.0)
                .placeholder(labels.search.clone())
        });
        input.update(cx, |field, _cx| field.set_capture_nav(true));
        Self {
            id: id.into(),
            theme,
            options: Vec::new(),
            value: Vec::new(),
            input,
            chips: ChipMotion::new(),
            departing: Vec::new(),
            check_starts: HashMap::new(),
            max: usize::MAX,
            placeholder: labels.search.clone(),
            labels,
            last_placeholder: SharedString::from("Buscar…"),
            open: false,
            highlighted: None,
            close_on_select: false,
            disabled: false,
            size: MultiSelectSize::Md,
            variant: MultiSelectVariant::Filled,
            width: None,
            armed: None,
            shaken_at: None,
            scroll: gpui::ScrollHandle::new(),
            indicator: SlideIndicator::with_motion(IndicatorMotion::Tween {
                duration: Duration::from_millis(300),
                ease: ease::SWATCH,
            }),
            morph: Morph::new()
                .with_durations(Duration::from_millis(220), Duration::from_millis(120)),
            chevron: Tween::new(0.0),
            ring: Tween::new(0.0),
            field_bounds: Rc::new(Cell::new(None)),
            panel_size: Rc::new(Cell::new(None)),
            panel_bounds: Rc::new(Cell::new(Bounds::default())),
            resolved_side: Rc::new(Cell::new(Side::Bottom)),
            subs: None,
        }
    }

    // ----- builders ------------------------------------------------------------------------

    pub fn options(mut self, options: impl IntoIterator<Item = MultiSelectOption>) -> Self {
        self.options = options.into_iter().collect();
        self
    }

    pub fn value(mut self, values: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.value = values.into_iter().map(Into::into).collect();
        self
    }

    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// At most this many choices (`0` is unlimited; the web `max`).
    pub fn max(mut self, max: usize) -> Self {
        self.max = if max == 0 { usize::MAX } else { max };
        self
    }

    /// Close the list after each choice (default `false`, the web).
    pub fn close_on_select(mut self, on: bool) -> Self {
        self.close_on_select = on;
        self
    }

    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }

    pub fn size(mut self, size: MultiSelectSize) -> Self {
        self.size = size;
        self
    }

    pub fn variant(mut self, variant: MultiSelectVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Fixed width in px (default: fill the parent).
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn labels(mut self, labels: MultiSelectLabels) -> Self {
        self.last_placeholder = labels.search.clone();
        self.placeholder = labels.search.clone();
        self.labels = labels;
        self
    }

    // ----- state ---------------------------------------------------------------------------

    pub fn value_ref(&self) -> &[SharedString] {
        &self.value
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn highlighted_index(&self) -> Option<usize> {
        self.highlighted
    }

    pub fn set_value(
        &mut self,
        values: impl IntoIterator<Item = impl Into<SharedString>>,
        cx: &mut Context<Self>,
    ) {
        let next: Vec<SharedString> = values
            .into_iter()
            .map(Into::into)
            .filter(|value| self.options.iter().any(|option| &option.value == value))
            .take(self.max)
            .collect();
        self.sync_value(next, cx);
    }

    pub fn set_options(
        &mut self,
        options: impl IntoIterator<Item = MultiSelectOption>,
        cx: &mut Context<Self>,
    ) {
        self.options = options.into_iter().collect();
        self.value
            .retain(|value| self.options.iter().any(|option| &option.value == value));
        self.value.truncate(self.max);
        self.highlighted = None;
        cx.notify();
    }

    pub fn set_size(&mut self, size: MultiSelectSize, cx: &mut Context<Self>) {
        if self.size != size {
            self.size = size;
            cx.notify();
        }
    }

    pub fn set_variant(&mut self, variant: MultiSelectVariant, cx: &mut Context<Self>) {
        if self.variant != variant {
            self.variant = variant;
            cx.notify();
        }
    }

    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled != disabled {
            self.disabled = disabled;
            self.input
                .update(cx, |field, cx| field.set_disabled(disabled, cx));
            if disabled {
                self.close(cx);
            }
            cx.notify();
        }
    }

    pub fn set_labels(&mut self, labels: MultiSelectLabels, cx: &mut Context<Self>) {
        self.last_placeholder = labels.search.clone();
        self.placeholder = labels.search.clone();
        self.labels = labels;
        self.sync_placeholder(cx);
        cx.notify();
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        if self.theme != theme {
            self.theme = theme;
            self.input
                .update(cx, |field, cx| field.set_theme(theme, cx));
            cx.notify();
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &App) {
        self.input.read(cx).focus(window);
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        if self.open || self.disabled {
            return;
        }
        let at = motion::now();
        self.open = true;
        self.morph.open_at(at);
        self.chevron
            .to(180.0, Duration::from_millis(300), ease::SWATCH);
        self.armed = None;
        let query = self.input.read(cx).text().to_string();
        let rows = self.rows(&query);
        self.highlighted = if query.trim().is_empty() {
            None
        } else {
            first_enabled(&rows)
        };
        self.indicator.select(self.highlighted);
        reveal_active(&self.scroll, &rows, self.highlighted);
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            self.morph.close_at(motion::now());
            self.chevron
                .to(0.0, Duration::from_millis(300), ease::SWATCH);
            self.armed = None;
            self.indicator.select(None);
            cx.notify();
        }
    }

    // ----- internals -----------------------------------------------------------------------

    fn label_of(&self, value: &str) -> SharedString {
        self.options
            .iter()
            .find(|option| option.value == value)
            .map(|option| option.label.clone())
            .unwrap_or_else(|| SharedString::from(value.to_string()))
    }

    fn sync_placeholder(&mut self, cx: &mut Context<Self>) {
        let wanted = if self.value.is_empty() {
            self.placeholder.clone()
        } else {
            SharedString::default()
        };
        if wanted != self.last_placeholder {
            let next = wanted.clone();
            self.input
                .update(cx, |field, cx| field.set_placeholder(next, cx));
            self.last_placeholder = wanted;
        }
    }

    fn filtered(&self, query: &str) -> Vec<usize> {
        if query.trim().is_empty() {
            return (0..self.options.len()).collect();
        }
        let folded_query = crate::combo_panel::fold(query);
        let mut hits: Vec<(i32, usize)> = self
            .options
            .iter()
            .enumerate()
            .filter_map(|(ix, option)| {
                crate::command_palette::fuzzy_match(
                    &folded_query,
                    &crate::combo_panel::fold(&option.label),
                )
                .or_else(|| {
                    option.hint.as_ref().and_then(|hint| {
                        crate::command_palette::fuzzy_match(
                            &folded_query,
                            &crate::combo_panel::fold(hint),
                        )
                    })
                })
                .map(|hit| (hit.score, ix))
            })
            .collect();
        hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        hits.into_iter().map(|(_, ix)| ix).collect()
    }

    fn rows(&self, query: &str) -> Vec<ComboRow> {
        let full = self.value.len() >= self.max;
        self.filtered(query)
            .into_iter()
            .map(|ix| {
                let option = &self.options[ix];
                let checked = self.value.contains(&option.value);
                ComboRow {
                    value: option.value.clone(),
                    label: option.label.clone(),
                    hint: option.hint.clone(),
                    group: option.group.clone(),
                    disabled: option.disabled,
                    dimmed: full && !checked,
                    checked,
                    check_started: self.check_starts.get(&option.value).copied(),
                }
            })
            .collect()
    }

    fn emit(&self, cx: &mut Context<Self>) {
        cx.emit(MultiSelectEvent::Changed(self.value.clone()));
    }

    fn begin_departure(&mut self, value: &SharedString) {
        if self
            .departing
            .iter()
            .any(|(departing, _)| departing == value)
        {
            return;
        }
        let label = self.label_of(value);
        self.departing.push((value.clone(), label));
        self.chips.begin_leave(value.clone());
    }

    fn arrive(&mut self, value: &SharedString) {
        self.chips.clear_leave(value);
        self.departing.retain(|(departing, _)| departing != value);
    }

    fn toggle_value(
        &mut self,
        value: SharedString,
        on: bool,
        from_list: bool,
        cx: &mut Context<Self>,
    ) {
        if self.disabled || on == self.value.contains(&value) {
            return;
        }
        if on && self.value.len() >= self.max {
            self.shaken_at = Some(motion::now());
            cx.notify();
            return;
        }
        if on {
            self.arrive(&value);
            self.value.push(value.clone());
            self.check_starts.insert(value, motion::now());
        } else {
            self.value.retain(|entry| entry != &value);
            self.check_starts.remove(&value);
            self.begin_departure(&value);
        }
        self.armed = None;
        if from_list {
            let has_query = !self.input.read(cx).text().is_empty();
            if has_query {
                self.input.update(cx, |field, cx| field.set_text("", cx));
            }
            self.highlighted = None;
            self.indicator.select(None);
            self.scroll.set_offset(gpui::point(px(0.0), px(0.0)));
            if self.close_on_select {
                self.close(cx);
            }
        }
        self.sync_placeholder(cx);
        self.emit(cx);
        cx.notify();
    }

    fn remove_value(&mut self, value: SharedString, cx: &mut Context<Self>) {
        self.toggle_value(value, false, false, cx);
    }

    fn clear_all(&mut self, cx: &mut Context<Self>) {
        if self.value.is_empty() {
            return;
        }
        let values: Vec<SharedString> = std::mem::take(&mut self.value);
        for value in values {
            self.check_starts.remove(&value);
            self.begin_departure(&value);
        }
        self.armed = None;
        self.sync_placeholder(cx);
        self.emit(cx);
        cx.notify();
    }

    fn sync_value(&mut self, next: Vec<SharedString>, cx: &mut Context<Self>) {
        let old = self.value.clone();
        for value in &old {
            if !next.contains(value) {
                self.check_starts.remove(value);
                self.begin_departure(value);
            }
        }
        for value in &next {
            if !old.contains(value) {
                self.arrive(value);
                self.check_starts.insert(value.clone(), motion::now());
            }
        }
        self.value = next;
        self.armed = None;
        self.sync_placeholder(cx);
        cx.notify();
    }

    fn move_highlight(&mut self, delta: i32, cx: &mut Context<Self>) {
        let query = self.input.read(cx).text().to_string();
        let rows = self.rows(&query);
        let enabled: Vec<usize> = (0..rows.len()).filter(|&ix| !rows[ix].disabled).collect();
        if enabled.is_empty() {
            return;
        }
        let current = self.highlighted.filter(|ix| enabled.contains(ix));
        let pos = match current {
            Some(ix) => enabled.iter().position(|&entry| entry == ix),
            None => None,
        };
        let next = match pos {
            Some(pos) => {
                let len = enabled.len() as isize;
                enabled[((pos as isize + delta as isize).rem_euclid(len)) as usize]
            }
            None if delta > 0 => enabled[0],
            None => *enabled.last().unwrap_or(&enabled[0]),
        };
        self.highlighted = Some(next);
        self.indicator.select(Some(next));
        reveal_active(&self.scroll, &rows, Some(next));
        cx.notify();
    }

    fn pick_row(&mut self, ix: usize, cx: &mut Context<Self>) {
        let query = self.input.read(cx).text().to_string();
        let rows = self.rows(&query);
        let Some(row) = rows.get(ix) else { return };
        if row.disabled {
            return;
        }
        let value = row.value.clone();
        let on = !self.value.contains(&value);
        self.toggle_value(value, on, true, cx);
    }

    fn on_text_event(
        &mut self,
        event: &TextFieldEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TextFieldEvent::Changed => {
                self.armed = None;
                if self.open {
                    let query = self.input.read(cx).text().to_string();
                    let rows = self.rows(&query);
                    self.highlighted = if query.trim().is_empty() {
                        None
                    } else {
                        first_enabled(&rows)
                    };
                    self.indicator.select(self.highlighted);
                    reveal_active(&self.scroll, &rows, self.highlighted);
                }
                cx.notify();
            }
            TextFieldEvent::Submit => {
                if self.open
                    && let Some(ix) = self.highlighted
                {
                    self.pick_row(ix, cx);
                }
            }
            TextFieldEvent::Cancel => {
                if self.open {
                    self.close(cx);
                } else if !self.input.read(cx).is_empty() {
                    self.input.update(cx, |field, cx| field.set_text("", cx));
                }
            }
            TextFieldEvent::Blur => {
                self.armed = None;
                self.close(cx);
            }
            TextFieldEvent::Nav(Nav::Up) => {
                if !self.open {
                    self.open(cx);
                } else {
                    self.move_highlight(-1, cx);
                }
            }
            TextFieldEvent::Nav(Nav::Down) => {
                if !self.open {
                    self.open(cx);
                } else {
                    self.move_highlight(1, cx);
                }
            }
            TextFieldEvent::Nav(Nav::Tab) => {
                self.close(cx);
                window.focus_next();
            }
            TextFieldEvent::SubmitReverse => {}
        }
    }

    fn on_boundary(&mut self, event: TextFieldBoundary, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        match event {
            TextFieldBoundary::BackspaceEmpty => {
                if self.value.is_empty() {
                    return;
                }
                if let Some(armed) = self.armed.clone() {
                    self.remove_value(armed, cx);
                } else {
                    self.armed = self.value.last().cloned();
                    cx.notify();
                }
            }
        }
    }

    fn armed_ring(theme: &Theme) -> AnyElement {
        div()
            .absolute()
            .top(px(-2.0))
            .left(px(-2.0))
            .right(px(-2.0))
            .bottom(px(-2.0))
            .rounded(px(10.0))
            .border_2()
            .border_color(theme.colors.accent)
            .into_any_element()
    }
}

fn first_enabled(rows: &[ComboRow]) -> Option<usize> {
    rows.iter().position(|row| !row.disabled)
}

impl Render for MultiSelect {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::ensure_init(cx);
        if self.subs.is_none() {
            let changed = cx.subscribe_in(
                &self.input,
                window,
                |this: &mut Self,
                 _input: &Entity<TextField>,
                 event: &TextFieldEvent,
                 window,
                 cx| this.on_text_event(event, window, cx),
            );
            let boundary = cx.subscribe_in(
                &self.input,
                window,
                |this: &mut Self,
                 _input: &Entity<TextField>,
                 event: &TextFieldBoundary,
                 _window,
                 cx| this.on_boundary(*event, cx),
            );
            self.subs = Some((changed, boundary));
        }

        // A value passed to the builder before/with options is filtered here, once.
        let known: HashSet<SharedString> = self
            .options
            .iter()
            .map(|option| option.value.clone())
            .collect();
        self.value.retain(|value| known.contains(value));
        self.value.truncate(self.max);
        self.sync_placeholder(cx);

        let c = self.theme.colors;
        let ty = self.theme.typography;
        let m = metrics(self.size);
        let id = ElementId::from(self.id.clone());
        let field_id = ElementId::NamedChild(Box::new(id), "field".into());
        let this = cx.entity();

        // Chips leaving on the previous frame are gone now.
        let finished: Vec<SharedString> = self
            .departing
            .iter()
            .filter(|(value, _)| self.chips.leave_done(value))
            .map(|(value, _)| value.clone())
            .collect();
        for value in &finished {
            self.chips.clear_leave(value);
        }
        self.departing
            .retain(|(value, _)| !finished.contains(value));

        self.chips.begin_frame();
        let mut chips: Vec<AnyElement> = Vec::new();
        let mut order: Vec<(SharedString, SharedString, bool)> = self
            .value
            .iter()
            .map(|value| (value.clone(), self.label_of(value), false))
            .collect();
        for (value, label) in &self.departing {
            if !order.iter().any(|(present, _, _)| present == value) {
                order.push((value.clone(), label.clone(), true));
            }
        }
        for (rank, (value, label, leaving)) in order.into_iter().enumerate() {
            let chip_id = SharedString::from(format!("{}-chip-{value}", self.id));
            let scale = if leaving {
                self.chips.exit_scale(&value).unwrap_or(1.0)
            } else {
                1.0
            };
            let mut chip = Chip::input(chip_id, &self.theme, label)
                .tag_size(m.chip)
                .scale(scale)
                .focusable(false);
            if !leaving && !self.disabled {
                let this = this.clone();
                let removed = value.clone();
                chip = chip.on_remove(move |_, _, cx| {
                    this.update(cx, |select, cx| select.remove_value(removed.clone(), cx));
                });
            }
            if !leaving && self.disabled {
                chip = chip.disabled(true);
            }
            let mut wrapper = div().relative().flex_none().child(chip);
            if !leaving && self.armed.as_ref() == Some(&value) {
                wrapper = wrapper.child(Self::armed_ring(&self.theme));
            }
            chips.push(self.chips.item(value, rank, wrapper));
        }
        let any_chips = !chips.is_empty();
        let chips_row = self.chips.container(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(5.6))
                .children(chips),
        );

        let focused = self.input.read(cx).is_focused(window) && !self.disabled;
        self.ring.to(
            if focused { 1.0 } else { 0.0 },
            Duration::from_millis(200),
            ease::FLOW,
        );
        let ring_alpha = self.ring.tick(window);
        let chevron = self.chevron.tick(window);
        let has_value = !self.value.is_empty();
        let outlined = self.variant == MultiSelectVariant::Outlined;

        let input_wrap = div()
            .flex_1()
            .min_w(px(96.0))
            .h(px(32.0))
            .flex()
            .items_center()
            .child(self.input.clone());

        let clear = (has_value && !self.disabled).then(|| {
            let clear_id = SharedString::from(format!("{}-clear", self.id));
            let this = this.clone();
            div()
                .id(ElementId::from(clear_id.clone()))
                .debug_selector({
                    let id = clear_id.to_string();
                    move || id
                })
                .block_mouse_except_scroll()
                .flex_none()
                .size(px(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.0))
                .cursor_pointer()
                .hover(|style| style.bg(Rgba { a: 0.08, ..c.text }))
                .active(|style| style.bg(Rgba { a: 0.14, ..c.text }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| {
                    this.update(cx, |select, cx| {
                        select.clear_all(cx);
                        select.input.read(cx).focus(window);
                    });
                })
                .child(icon(Icon::Close, 16.0, c.muted))
        });

        let chevron_id = SharedString::from(format!("{}-chevron", self.id));
        let chevron_button = {
            let this = this.clone();
            div()
                .id(ElementId::from(chevron_id.clone()))
                .debug_selector({
                    let id = chevron_id.to_string();
                    move || id
                })
                .block_mouse_except_scroll()
                .flex_none()
                .size(px(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.0))
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    cx.stop_propagation();
                    this.update(cx, |select, cx| {
                        if select.open {
                            select.close(cx);
                        } else {
                            select.open(cx);
                        }
                    });
                })
                .child(icon(Icon::ChevronDown, 16.0, c.muted).with_transformation(
                    gpui::Transformation::rotate(gpui::radians(chevron.to_radians())),
                ))
        };

        let track = self.field_bounds.clone();
        let ring_color = Rgba {
            a: 0.35 * ring_alpha,
            ..c.accent
        };
        let ring = (ring_alpha > 0.001).then(|| {
            div()
                .absolute()
                .top(px(-3.0))
                .left(px(-3.0))
                .right(px(-3.0))
                .bottom(px(-3.0))
                .rounded(px(15.0))
                .border(px(3.0))
                .border_color(ring_color)
        });

        let field = div()
            .id(field_id.clone())
            .debug_selector({
                let id = field_id.to_string();
                move || id
            })
            .relative()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(5.6))
            .min_h(px(m.min_height))
            .py(px(m.pad_y))
            .pl(px(m.pad_l))
            .pr(px(m.pad_r))
            .rounded(px(12.0))
            .when(outlined, |el| {
                el.bg(gpui::transparent_black())
                    .border_1()
                    .border_color(c.outline)
            })
            .when(!outlined, |el| el.bg(c.surface_3))
            .font_family(ty.ui_family)
            .text_size(px(14.0))
            .text_color(c.text)
            .when(self.disabled, |el| el.opacity(crate::DISABLED_OPACITY))
            .when(!self.disabled, |el| el.cursor(CursorStyle::IBeam))
            .when(!self.disabled, |el| {
                let this = this.clone();
                el.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    this.update(cx, |select, cx| {
                        if !select.disabled {
                            select.input.read(cx).focus(window);
                            if !select.open {
                                select.open(cx);
                            }
                        }
                    });
                })
            })
            .when(any_chips, |el| {
                el.child(div().flex().flex_none().max_w_full().child(chips_row))
            })
            .child(input_wrap)
            .when_some(clear, |el, clear| el.child(clear))
            .child(chevron_button)
            .child(
                canvas(
                    move |bounds, _, _| track.set(Some(bounds)),
                    |_, (), _, _| {},
                )
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full(),
            )
            .when_some(ring, |el, ring| el.child(ring));

        let field: AnyElement = if self.shaken_at.is_some() {
            crate::motion::shake(field, self.shaken_at, 4.0).into_any_element()
        } else {
            field.into_any_element()
        };

        let at = motion::now();
        if !self.open && !self.morph.is_visible_at(at) {
            self.highlighted = None;
        }
        let visible = (self.open || self.morph.is_visible_at(at)) && !self.disabled;
        #[cfg(test)]
        {
            crate::render_log::note(&format!("{}-panel", self.id), visible);
            for option in &self.options {
                crate::render_log::note(&format!("{}-opt-{}", self.id, option.value), false);
            }
        }
        let panel = visible.then(|| {
            if self.open && self.field_bounds.get().is_none() {
                window.refresh();
            }
            let width = self
                .field_bounds
                .get()
                .map(|bounds| f32::from(bounds.size.width))
                .filter(|width| *width > 0.0)
                .unwrap_or(240.0);
            let query = self.input.read(cx).text().to_string();
            let rows = self.rows(&query);
            #[cfg(test)]
            for row in &rows {
                crate::render_log::note(&format!("{}-opt-{}", self.id, row.value), true);
            }
            self.indicator.select(self.highlighted);
            reveal_active(&self.scroll, &rows, self.highlighted);
            let on_pick: ComboPick = Rc::new({
                let this = this.clone();
                move |ix, _window, cx| {
                    this.update(cx, |select, cx| select.pick_row(ix, cx));
                }
            });
            let on_hover: ComboHover = Rc::new({
                let this = this.clone();
                move |ix, _window, cx| {
                    this.update(cx, |select, cx| {
                        if select.highlighted != Some(ix) {
                            select.highlighted = Some(ix);
                            cx.notify();
                        }
                    });
                }
            });
            let content = crate::combo_panel::combo_panel(ComboPanel {
                id: &self.id,
                theme: &self.theme,
                width,
                rows: &rows,
                query: &query,
                empty: &self.labels.no_results,
                checkable: true,
                indicator: &self.indicator,
                scroll: self.scroll.clone(),
                on_pick: self.open.then_some(on_pick),
                on_hover: self.open.then_some(on_hover),
            });
            let on_dismiss: MenuDismissFn = Rc::new({
                let this = this.clone();
                move |_, cx| this.update(cx, |select, cx| select.close(cx))
            });
            gpui::deferred(MorphMenuElement {
                inner: content,
                morph: self.morph,
                open: self.open,
                preferred_side: Side::Bottom,
                align: Align::Start,
                offset: px(6.0),
                margin: px(8.0),
                anchor: None,
                trigger_bounds: self.field_bounds.clone(),
                panel_size: self.panel_size.clone(),
                panel_bounds: self.panel_bounds.clone(),
                resolved_side: self.resolved_side.clone(),
                final_radius: 16.0,
                origin_radius: Some(12.0),
                origin_color: Some(c.surface_3),
                theme: self.theme,
                on_dismiss: self.open.then_some(on_dismiss),
            })
            .with_priority(1)
        });

        div()
            .when_some(self.width, |el, width| el.w(px(width)))
            .when(self.width.is_none(), |el| el.w_full())
            .flex_none()
            .relative()
            .child(field)
            .children(panel)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext, VisualTestContext};

    use super::*;
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{click_id, open_window, press, type_text};

    struct Host {
        multi: Entity<MultiSelect>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().p(px(24.0)).w(px(360.0)).child(self.multi.clone())
        }
    }

    fn options() -> Vec<MultiSelectOption> {
        vec![
            MultiSelectOption::new("rust", "Rust").group("Lenguajes"),
            MultiSelectOption::new("gpui", "GPUI").group("Lenguajes"),
            MultiSelectOption::new("design", "Diseño").group("Disciplinas"),
            MultiSelectOption::new("motion", "Movimiento").group("Disciplinas"),
            MultiSelectOption::new("legacy", "Legacy").disabled(true),
        ]
    }

    fn host(cx: &mut TestAppContext) -> (Entity<MultiSelect>, &mut VisualTestContext) {
        let (view, vcx) = open_window(cx, |_, cx| Host {
            multi: cx.new(|cx| {
                MultiSelect::new("ms", Theme::dark(), cx)
                    .options(options())
                    .value(["rust"])
                    .width(320.0)
            }),
        });
        let multi = view.read_with(vcx, |host, _| host.multi.clone());
        (multi, vcx)
    }

    #[gpui::test]
    fn opens_and_picks_with_the_pointer(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (multi, vcx) = host(cx);
        click_id(vcx, "ms-field");
        assert!(multi.read_with(vcx, |select, _| select.is_open()));
        render_frame(vcx);
        click_id(vcx, "ms-opt-gpui");
        assert_eq!(
            multi.read_with(vcx, |select, _| select.value_ref().to_vec()),
            vec![SharedString::from("rust"), SharedString::from("gpui")]
        );
        assert_idle(vcx);
    }

    #[gpui::test]
    fn keyboard_moves_and_toggles_and_backspace_arms_then_removes(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (multi, vcx) = host(cx);
        click_id(vcx, "ms-field");
        press(vcx, "down down enter");
        assert_eq!(
            multi.read_with(vcx, |select, _| select.value_ref().to_vec()),
            vec![SharedString::from("rust"), SharedString::from("gpui")]
        );

        // Empty query: the first Backspace arms the last chip, the second removes it.
        press(vcx, "backspace");
        assert_eq!(
            multi.read_with(vcx, |select, _| select.armed.clone()),
            Some(SharedString::from("gpui"))
        );
        press(vcx, "backspace");
        assert_eq!(
            multi.read_with(vcx, |select, _| select.value_ref().to_vec()),
            vec![SharedString::from("rust")]
        );
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn typing_filters_the_options(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (multi, vcx) = host(cx);
        click_id(vcx, "ms-field");
        type_text(vcx, "gpui");
        assert_eq!(
            multi.read_with(vcx, |select, cx| select.input.read(cx).text().to_string()),
            "gpui"
        );
        render_frame(vcx);
        assert!(crate::render_log::visible("ms-opt-gpui"));
        assert!(!crate::render_log::visible("ms-opt-rust"));
        multi.update(vcx, |select, cx| select.close(cx));
    }

    #[gpui::test]
    fn max_shakes_the_field_without_changing_the_value(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, cx| Host {
            multi: cx.new(|cx| {
                MultiSelect::new("ms-max", Theme::dark(), cx)
                    .options(options())
                    .value(["rust"])
                    .max(1)
                    .width(320.0)
            }),
        });
        let multi = view.read_with(vcx, |host, _| host.multi.clone());
        click_id(vcx, "ms-max-field");
        render_frame(vcx);
        let probe = FrameProbe::start();
        click_id(vcx, "ms-max-opt-gpui");
        render_frame(vcx);
        assert!(probe.requested() > 0, "the field shakes at the limit");
        assert_eq!(
            multi.read_with(vcx, |select, _| select.value_ref().to_vec()),
            vec![SharedString::from("rust")]
        );
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn clear_button_empties_and_animates_to_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (multi, vcx) = host(cx);
        assert_idle(vcx);
        click_id(vcx, "ms-clear");
        assert!(multi.read_with(vcx, |select, _| select.value_ref().is_empty()));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_asks_for_no_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (multi, vcx) = host(cx);
        assert_idle(vcx);
        click_id(vcx, "ms-field");
        render_frame(vcx);
        assert_eq!(FrameProbe::start().requested(), 0);
        assert_idle(vcx);
        click_id(vcx, "ms-opt-design");
        assert!(multi.read_with(vcx, |select, _| {
            select.value_ref().contains(&SharedString::from("design"))
        }));
        assert_idle(vcx);
    }
}
