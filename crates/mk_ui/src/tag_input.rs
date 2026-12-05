//! `TagInput`: free tags as chips, with fuzzy suggestions.
//!
//! Ported from `components/tag-input/` (web). Enter or a comma / semicolon adds the typed text
//! (or the highlighted suggestion); pasting `"a, b; c"` adds each, one after another. A duplicate
//! shakes and rings the chip that already has it; a tag that `validate`, `restrict` or `max`
//! refuses shakes the field and writes the reason under it. Chips use `motion::chips` (pop in,
//! FLIP, fold away at 0.8 scale); the suggestions are the web listbox (as wide as the field,
//! flips above it, marks the matched letters, gliding `accent_soft` pill) and never take the focus
//! from the input.
//!
//! Keyboard: `Enter` adds the typed tag or the active suggestion, `,` / `;` commit, `Up` / `Down`
//! move through the suggestions, `Esc` hides them, `Backspace` on an empty input arms the last
//! chip and then removes it, `Tab` moves on.
//!
//! ```ignore
//! let tags = cx.new(|cx| {
//!     TagInput::new("tags", theme, cx)
//!         .suggestions(["rust", "gpui", "motion-kit"])
//!         .value(["rust"])
//!         .max(6)
//!         .width(320.0)
//! });
//! ```

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, ElementId, Entity, EventEmitter, IntoElement,
    MouseButton, ParentElement, Render, Rgba, SharedString, Size, Styled, Subscription, Window,
    canvas, div, prelude::*, px,
};
use mk_theme::{Theme, motion::ease};

use crate::chip::{Chip, ChipTagSize};
use crate::combo_panel::{ComboHover, ComboPanel, ComboPick, ComboRow, fold, reveal_active};
use crate::menu::{MenuDismissFn, MorphMenuElement};
use crate::motion::{
    self, ChipMotion, IndicatorMotion, Morph, SlideIndicator, Tween, ring_pulse, shake_with,
};
use crate::positioner::{Align, Side};
use crate::text_field::{Nav, TextField, TextFieldBoundary, TextFieldEvent};

/// Field size (`data-mk-size`): `sm` 36 px, `md` 44 px (default), `lg` 52 px.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TagInputSize {
    Sm,
    #[default]
    Md,
    Lg,
}

/// `filled` (default, a tonal fill) or `outlined` (no fill, a hairline).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TagInputVariant {
    #[default]
    Filled,
    Outlined,
}

/// Texts the field writes. `{tag}` and `{max}` are replaced; defaults are the web Spanish ones.
#[derive(Clone, Debug)]
pub struct TagInputLabels {
    pub remove: SharedString,
    pub placeholder: SharedString,
    pub name: SharedString,
    pub no_suggestions: SharedString,
    pub duplicate: SharedString,
    pub limit: SharedString,
    pub not_allowed: SharedString,
}

impl Default for TagInputLabels {
    fn default() -> Self {
        Self {
            remove: "Quitar {label}".into(),
            placeholder: "Añadir etiqueta…".into(),
            name: "Etiquetas".into(),
            no_suggestions: "Sin sugerencias".into(),
            duplicate: "Ya existe «{tag}»".into(),
            limit: "Máximo {max} etiquetas".into(),
            not_allowed: "«{tag}» no está en la lista".into(),
        }
    }
}

/// What a [`TagInput`] tells its owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TagInputEvent {
    Changed(Vec<SharedString>),
}

struct Metrics {
    min_height: f32,
    pad_y: f32,
    pad_x: f32,
    chip: ChipTagSize,
}

fn metrics(size: TagInputSize) -> Metrics {
    match size {
        TagInputSize::Sm => Metrics {
            min_height: 36.0,
            pad_y: 4.0,
            pad_x: 6.4,
            chip: ChipTagSize::Sm,
        },
        TagInputSize::Md => Metrics {
            min_height: 44.0,
            pad_y: 5.6,
            pad_x: 8.0,
            chip: ChipTagSize::Md,
        },
        TagInputSize::Lg => Metrics {
            min_height: 52.0,
            pad_y: 7.2,
            pad_x: 10.4,
            chip: ChipTagSize::Lg,
        },
    }
}

fn fill(template: &str, key: &str, value: &str) -> SharedString {
    SharedString::from(template.replace(&format!("{{{key}}}"), value))
}

fn default_transform(tag: &str) -> String {
    tag.split_whitespace().collect::<Vec<_>>().join(" ")
}

type TransformFn = Rc<dyn Fn(&str) -> String>;
type ValidateFn = Rc<dyn Fn(&str, &[SharedString]) -> Option<SharedString>>;
type ChangeFn = Rc<dyn Fn(&[SharedString])>;

fn has_separator(text: &str) -> bool {
    text.contains([',', ';', '\n'])
}

/// The tag input entity. See the [module docs](crate::tag_input).
pub struct TagInput {
    id: SharedString,
    theme: Theme,
    value: Vec<SharedString>,
    suggestions: Vec<SharedString>,
    input: Entity<TextField>,
    chips: ChipMotion,
    departing: Vec<(SharedString, SharedString)>,
    flash: Option<(SharedString, Instant)>,
    max: usize,
    restrict: bool,
    allow_duplicates: bool,
    placeholder: SharedString,
    labels: TagInputLabels,
    last_placeholder: SharedString,
    open: bool,
    highlighted: Option<usize>,
    disabled: bool,
    size: TagInputSize,
    variant: TagInputVariant,
    width: Option<f32>,
    armed: Option<SharedString>,
    shaken_at: Option<Instant>,
    error: Option<SharedString>,
    scroll: gpui::ScrollHandle,
    indicator: SlideIndicator,
    morph: Morph,
    ring: Tween<f32>,
    field_bounds: Rc<Cell<Option<Bounds<gpui::Pixels>>>>,
    panel_size: Rc<Cell<Option<Size<gpui::Pixels>>>>,
    panel_bounds: Rc<Cell<Bounds<gpui::Pixels>>>,
    resolved_side: Rc<Cell<Side>>,
    transform: TransformFn,
    validate: Option<ValidateFn>,
    on_change: Option<ChangeFn>,
    subs: Option<(Subscription, Subscription)>,
}

impl EventEmitter<TagInputEvent> for TagInput {}

impl TagInput {
    pub fn new(id: impl Into<SharedString>, theme: Theme, cx: &mut Context<Self>) -> Self {
        let labels = TagInputLabels::default();
        let input = cx.new(|cx| {
            TextField::new(theme, cx)
                .bare()
                .font_size(14.0)
                .placeholder(labels.placeholder.clone())
        });
        input.update(cx, |field, _cx| field.set_capture_nav(true));
        Self {
            id: id.into(),
            theme,
            value: Vec::new(),
            suggestions: Vec::new(),
            input,
            chips: ChipMotion::new(),
            departing: Vec::new(),
            flash: None,
            max: usize::MAX,
            restrict: false,
            allow_duplicates: false,
            placeholder: labels.placeholder.clone(),
            labels,
            last_placeholder: SharedString::from("Añadir etiqueta…"),
            open: false,
            highlighted: None,
            disabled: false,
            size: TagInputSize::Md,
            variant: TagInputVariant::Filled,
            width: None,
            armed: None,
            shaken_at: None,
            error: None,
            scroll: gpui::ScrollHandle::new(),
            indicator: SlideIndicator::with_motion(IndicatorMotion::Tween {
                duration: Duration::from_millis(300),
                ease: ease::SWATCH,
            }),
            morph: Morph::new()
                .with_durations(Duration::from_millis(220), Duration::from_millis(120)),
            ring: Tween::new(0.0),
            field_bounds: Rc::new(Cell::new(None)),
            panel_size: Rc::new(Cell::new(None)),
            panel_bounds: Rc::new(Cell::new(Bounds::default())),
            resolved_side: Rc::new(Cell::new(Side::Bottom)),
            transform: Rc::new(default_transform),
            validate: None,
            on_change: None,
            subs: None,
        }
    }

    // ----- builders ------------------------------------------------------------------------

    pub fn value(mut self, tags: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.value = tags.into_iter().map(Into::into).collect();
        self
    }

    pub fn suggestions(
        mut self,
        suggestions: impl IntoIterator<Item = impl Into<SharedString>>,
    ) -> Self {
        self.suggestions = suggestions.into_iter().map(Into::into).collect();
        self
    }

    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// At most this many tags (`0` is unlimited; the web `max`).
    pub fn max(mut self, max: usize) -> Self {
        self.max = if max == 0 { usize::MAX } else { max };
        self
    }

    /// Only tags from the suggestions.
    pub fn restrict(mut self, on: bool) -> Self {
        self.restrict = on;
        self
    }

    pub fn allow_duplicates(mut self, on: bool) -> Self {
        self.allow_duplicates = on;
        self
    }

    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }

    pub fn size(mut self, size: TagInputSize) -> Self {
        self.size = size;
        self
    }

    pub fn variant(mut self, variant: TagInputVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn labels(mut self, labels: TagInputLabels) -> Self {
        self.last_placeholder = labels.placeholder.clone();
        self.placeholder = labels.placeholder.clone();
        self.labels = labels;
        self
    }

    /// Cleans a tag before adding it (default: trim and collapse whitespace).
    pub fn transform(mut self, transform: impl Fn(&str) -> String + 'static) -> Self {
        self.transform = Rc::new(transform);
        self
    }

    /// Returns a message to refuse a tag (the web `validate`).
    pub fn validate(
        mut self,
        validate: impl Fn(&str, &[SharedString]) -> Option<SharedString> + 'static,
    ) -> Self {
        self.validate = Some(Rc::new(validate));
        self
    }

    /// Called after every accepted change (besides [`TagInputEvent`]).
    pub fn on_change(mut self, f: impl Fn(&[SharedString]) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    // ----- state ---------------------------------------------------------------------------

    pub fn value_ref(&self) -> &[SharedString] {
        &self.value
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn error(&self) -> Option<&SharedString> {
        self.error.as_ref()
    }

    pub fn set_value(
        &mut self,
        tags: impl IntoIterator<Item = impl Into<SharedString>>,
        cx: &mut Context<Self>,
    ) {
        let clean = self.transform.clone();
        let mut next: Vec<SharedString> = Vec::new();
        for tag in tags {
            let tag: SharedString = tag.into();
            let cleaned = clean(&tag);
            if cleaned.is_empty() {
                continue;
            }
            let canonical = self.canonical(&cleaned);
            if self.allow_duplicates
                || !next
                    .iter()
                    .any(|existing| fold(existing) == fold(&canonical))
            {
                next.push(canonical);
            }
        }
        next.truncate(self.max);
        self.error = None;
        self.sync_value(next, cx);
    }

    pub fn add(&mut self, tag: impl Into<SharedString>, cx: &mut Context<Self>) -> bool {
        let tag: SharedString = tag.into();
        self.add_text(&tag, true, cx)
    }

    pub fn remove(&mut self, tag: &str, cx: &mut Context<Self>) {
        let wanted = fold(tag);
        let Some(existing) = self
            .value
            .iter()
            .find(|entry| fold(entry) == wanted)
            .cloned()
        else {
            return;
        };
        self.remove_value(existing, cx);
    }

    pub fn set_suggestions(
        &mut self,
        suggestions: impl IntoIterator<Item = impl Into<SharedString>>,
        cx: &mut Context<Self>,
    ) {
        self.suggestions = suggestions.into_iter().map(Into::into).collect();
        if self.open {
            self.offer(cx);
        }
    }

    pub fn set_size(&mut self, size: TagInputSize, cx: &mut Context<Self>) {
        if self.size != size {
            self.size = size;
            cx.notify();
        }
    }

    pub fn set_variant(&mut self, variant: TagInputVariant, cx: &mut Context<Self>) {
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

    pub fn set_labels(&mut self, labels: TagInputLabels, cx: &mut Context<Self>) {
        self.last_placeholder = labels.placeholder.clone();
        self.placeholder = labels.placeholder.clone();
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

    // ----- internals -----------------------------------------------------------------------

    fn emit(&self, cx: &mut Context<Self>) {
        if let Some(callback) = &self.on_change {
            callback(&self.value);
        }
        cx.emit(TagInputEvent::Changed(self.value.clone()));
    }

    fn canonical(&self, tag: &str) -> SharedString {
        self.suggestions
            .iter()
            .find(|suggestion| fold(suggestion) == fold(tag))
            .cloned()
            .unwrap_or_else(|| SharedString::from(tag.to_string()))
    }

    fn sync_placeholder(&mut self, cx: &mut Context<Self>) {
        let wanted = if self.value.len() >= self.max {
            SharedString::default()
        } else {
            self.placeholder.clone()
        };
        if wanted != self.last_placeholder {
            let next = wanted.clone();
            self.input
                .update(cx, |field, cx| field.set_placeholder(next, cx));
            self.last_placeholder = wanted;
        }
    }

    fn begin_departure(&mut self, tag: &SharedString) {
        if self.departing.iter().any(|(departing, _)| departing == tag) {
            return;
        }
        self.departing.push((tag.clone(), tag.clone()));
        self.chips.begin_leave(tag.clone());
    }

    fn arrive(&mut self, tag: &SharedString) {
        self.chips.clear_leave(tag);
        self.departing.retain(|(departing, _)| departing != tag);
    }

    fn reject(&mut self, message: SharedString, cx: &mut Context<Self>) {
        self.error = Some(message);
        self.shaken_at = Some(motion::now());
        cx.notify();
    }

    fn add_text(&mut self, raw: &str, notify: bool, cx: &mut Context<Self>) -> bool {
        if self.disabled {
            return false;
        }
        let transform = self.transform.clone();
        let tag = transform(raw);
        if tag.is_empty() {
            return false;
        }
        let folded = fold(&tag);
        if let Some(twin) = self
            .value
            .iter()
            .find(|existing| fold(existing) == folded)
            .cloned()
            && !self.allow_duplicates
        {
            self.flash = Some((twin, motion::now()));
            cx.notify();
            return false;
        }
        if self.value.len() >= self.max {
            let message = if self.max == 1 {
                fill(&self.labels.limit, "max", "1")
            } else {
                fill(&self.labels.limit, "max", &self.max.to_string())
            };
            self.reject(message, cx);
            return false;
        }
        let known = self
            .suggestions
            .iter()
            .find(|suggestion| fold(suggestion) == folded)
            .cloned();
        if self.restrict && known.is_none() {
            let message = fill(&self.labels.not_allowed, "tag", &tag);
            self.reject(message, cx);
            return false;
        }
        let canonical = known.unwrap_or_else(|| SharedString::from(tag.clone()));
        if let Some(validate) = &self.validate {
            let validate = validate.clone();
            if let Some(message) = validate(&canonical, &self.value) {
                self.reject(message, cx);
                return false;
            }
        }
        self.arrive(&canonical);
        self.value.push(canonical);
        self.error = None;
        self.armed = None;
        self.sync_placeholder(cx);
        if notify {
            self.emit(cx);
        }
        cx.notify();
        true
    }

    fn remove_value(&mut self, tag: SharedString, cx: &mut Context<Self>) {
        if !self.value.contains(&tag) || self.disabled {
            return;
        }
        self.value.retain(|entry| entry != &tag);
        self.begin_departure(&tag);
        self.armed = None;
        self.sync_placeholder(cx);
        self.emit(cx);
        cx.notify();
    }

    fn sync_value(&mut self, next: Vec<SharedString>, cx: &mut Context<Self>) {
        let old = self.value.clone();
        for tag in &old {
            if !next.contains(tag) {
                self.begin_departure(tag);
            }
        }
        for tag in &next {
            if !old.contains(tag) {
                self.arrive(tag);
            }
        }
        self.value = next;
        self.armed = None;
        self.sync_placeholder(cx);
        cx.notify();
    }

    /// Suggestions not chosen yet that match `query`; `show_all` ignores an empty query (the web
    /// `ArrowDown` opening the whole list), while typing with no query hides it.
    fn available(&self, query: &str, show_all: bool) -> Vec<SharedString> {
        if query.trim().is_empty() && !show_all {
            return Vec::new();
        }
        let chosen: HashSet<String> = self.value.iter().map(|tag| fold(tag)).collect();
        let folded_query = fold(query);
        let mut hits: Vec<(i32, usize)> = self
            .suggestions
            .iter()
            .enumerate()
            .filter(|(_, tag)| !chosen.contains(&fold(tag)))
            .filter_map(|(ix, tag)| {
                crate::command_palette::fuzzy_match(&folded_query, &fold(tag))
                    .map(|hit| (hit.score, ix))
            })
            .collect();
        hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        hits.into_iter()
            .take(50)
            .map(|(_, ix)| self.suggestions[ix].clone())
            .collect()
    }

    fn rows(&self, query: &str, show_all: bool) -> Vec<ComboRow> {
        self.available(query, show_all)
            .into_iter()
            .map(|tag| ComboRow {
                label: tag.clone(),
                value: tag,
                hint: None,
                group: None,
                disabled: false,
                dimmed: false,
                checked: false,
                check_started: None,
            })
            .collect()
    }

    fn open_with(&mut self, cx: &mut Context<Self>, show_all: bool) {
        let query = self.input.read(cx).text().to_string();
        let rows = self.rows(&query, show_all);
        if rows.is_empty() {
            self.close(cx);
            return;
        }
        if !self.open {
            self.open = true;
            self.morph.open_at(motion::now());
        }
        self.highlighted = None;
        self.indicator.select(None);
        cx.notify();
    }

    fn offer(&mut self, cx: &mut Context<Self>) {
        self.open_with(cx, false);
        if self.open {
            self.highlighted = Some(0);
            self.indicator.select(self.highlighted);
            let query = self.input.read(cx).text().to_string();
            let rows = self.rows(&query, false);
            reveal_active(&self.scroll, &rows, self.highlighted);
            cx.notify();
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            self.morph.close_at(motion::now());
            self.highlighted = None;
            self.indicator.select(None);
            cx.notify();
        }
    }

    fn move_highlight(&mut self, delta: i32, cx: &mut Context<Self>) {
        let query = self.input.read(cx).text().to_string();
        let rows = self.rows(&query, true);
        if rows.is_empty() {
            return;
        }
        let len = rows.len() as isize;
        let next = match self.highlighted {
            Some(ix) => ((ix as isize + delta as isize).rem_euclid(len)) as usize,
            None if delta > 0 => 0,
            None => rows.len() - 1,
        };
        self.highlighted = Some(next);
        self.indicator.select(Some(next));
        reveal_active(&self.scroll, &rows, Some(next));
        cx.notify();
    }

    fn pick_row(&mut self, ix: usize, cx: &mut Context<Self>) {
        let query = self.input.read(cx).text().to_string();
        let tags = self.available(&query, true);
        let Some(tag) = tags.get(ix).cloned() else {
            return;
        };
        if self.add_text(&tag, true, cx) {
            self.input.update(cx, |field, cx| field.set_text("", cx));
            self.close(cx);
        }
    }

    fn commit(&mut self, cx: &mut Context<Self>) -> bool {
        let text = self.input.read(cx).text().trim().to_string();
        if text.is_empty() {
            return false;
        }
        if self.add_text(&text, true, cx) {
            self.input.update(cx, |field, cx| field.set_text("", cx));
            self.close(cx);
            true
        } else {
            false
        }
    }

    fn on_changed(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        self.armed = None;
        let text = self.input.read(cx).text().to_string();
        if has_separator(&text) {
            let mut parts: Vec<&str> = text.split([',', ';', '\n']).collect();
            let rest = parts.pop().unwrap_or("").to_string();
            let mut added = false;
            for part in parts {
                if !part.trim().is_empty() {
                    added |= self.add_text(part, false, cx);
                }
            }
            self.input.update(cx, |field, cx| field.set_text(&rest, cx));
            if added {
                self.emit(cx);
            }
        }
        self.offer(cx);
        cx.notify();
    }

    fn on_text_event(
        &mut self,
        event: &TextFieldEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TextFieldEvent::Changed => self.on_changed(cx),
            TextFieldEvent::Submit => {
                if self.open && self.highlighted.is_some() {
                    if let Some(ix) = self.highlighted {
                        self.pick_row(ix, cx);
                    }
                } else {
                    self.commit(cx);
                }
            }
            TextFieldEvent::Cancel => self.close(cx),
            TextFieldEvent::Blur => {
                self.armed = None;
                self.close(cx);
            }
            TextFieldEvent::Nav(Nav::Up) => {
                if !self.open {
                    self.open_with(cx, true);
                }
                self.move_highlight(-1, cx);
            }
            TextFieldEvent::Nav(Nav::Down) => {
                if !self.open {
                    self.open_with(cx, true);
                }
                self.move_highlight(1, cx);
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
}

impl Render for TagInput {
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

        self.value.truncate(self.max);
        self.sync_placeholder(cx);

        let c = self.theme.colors;
        let ty = self.theme.typography;
        let m = metrics(self.size);
        let id = ElementId::from(self.id.clone());
        let field_id = ElementId::NamedChild(Box::new(id), "field".into());
        let this = cx.entity();

        let finished: Vec<SharedString> = self
            .departing
            .iter()
            .filter(|(tag, _)| self.chips.leave_done(tag))
            .map(|(tag, _)| tag.clone())
            .collect();
        for tag in &finished {
            self.chips.clear_leave(tag);
        }
        self.departing.retain(|(tag, _)| !finished.contains(tag));

        self.chips.begin_frame();
        let mut chips: Vec<AnyElement> = Vec::new();
        let mut order: Vec<(SharedString, SharedString, bool)> = self
            .value
            .iter()
            .map(|tag| (tag.clone(), tag.clone(), false))
            .collect();
        for (tag, label) in &self.departing {
            if !order.iter().any(|(present, _, _)| present == tag) {
                order.push((tag.clone(), label.clone(), true));
            }
        }
        for (rank, (tag, label, leaving)) in order.into_iter().enumerate() {
            let chip_id = SharedString::from(format!("{}-chip-{tag}", self.id));
            let scale = if leaving {
                self.chips.exit_scale(&tag).unwrap_or(1.0)
            } else {
                1.0
            };
            let mut chip = Chip::input(chip_id, &self.theme, label)
                .tag_size(m.chip)
                .scale(scale)
                .focusable(false);
            if !leaving && !self.disabled {
                let this = this.clone();
                let removed = tag.clone();
                chip = chip.on_remove(move |_, _, cx| {
                    this.update(cx, |input, cx| input.remove_value(removed.clone(), cx));
                });
            }
            if !leaving && self.disabled {
                chip = chip.disabled(true);
            }
            let mut wrapper = div().relative().flex_none().child(chip);
            let flash = self
                .flash
                .as_ref()
                .filter(|(value, _)| !leaving && value == &tag)
                .map(|(_, at)| *at);
            if let Some(at) = flash {
                wrapper = wrapper.child(ring_pulse(Some(at), c.accent).rounded(px(8.0)));
            }
            if !leaving && self.armed.as_ref() == Some(&tag) {
                wrapper = wrapper.child(
                    div()
                        .absolute()
                        .top(px(-2.0))
                        .left(px(-2.0))
                        .right(px(-2.0))
                        .bottom(px(-2.0))
                        .rounded(px(10.0))
                        .border_2()
                        .border_color(c.accent),
                );
            }
            let item = match flash {
                Some(at) => shake_with(wrapper, Some(at), 3.0, Duration::from_millis(500))
                    .into_any_element(),
                None => wrapper.into_any_element(),
            };
            chips.push(self.chips.item(tag, rank, item));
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
        let outlined = self.variant == TagInputVariant::Outlined;
        let has_error = self.error.is_some();
        let ring_color = if has_error {
            Rgba { a: 1.0, ..c.error }
        } else {
            Rgba {
                a: 0.35 * ring_alpha,
                ..c.accent
            }
        };
        let ring_width = if has_error { 2.0 } else { 3.0 };
        let show_ring = has_error || ring_alpha > 0.001;

        let input_wrap = div()
            .flex_1()
            .min_w(px(128.0))
            .h(px(32.0))
            .flex()
            .items_center()
            .child(self.input.clone());

        let track = self.field_bounds.clone();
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
            .px(px(m.pad_x))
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
                    this.update(cx, |input, cx| {
                        if !input.disabled {
                            input.input.read(cx).focus(window);
                        }
                    });
                })
            })
            .when(any_chips, |el| {
                el.child(div().flex().flex_none().max_w_full().child(chips_row))
            })
            .child(input_wrap)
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
            .when(show_ring, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(-3.0))
                        .left(px(-3.0))
                        .right(px(-3.0))
                        .bottom(px(-3.0))
                        .rounded(px(15.0))
                        .border(px(ring_width))
                        .border_color(ring_color),
                )
            });

        let field: AnyElement = if self.shaken_at.is_some() {
            shake_with(
                field,
                self.shaken_at,
                crate::motion::SHAKE_FIELD_AMPLITUDE,
                crate::motion::SHAKE_FIELD_DURATION,
            )
            .into_any_element()
        } else {
            field.into_any_element()
        };

        let error = self.error.clone();
        let at = motion::now();
        let visible = self.open || self.morph.is_visible_at(at);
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
            let rows = self.rows(&query, true);
            self.indicator.select(self.highlighted);
            reveal_active(&self.scroll, &rows, self.highlighted);
            let on_pick: ComboPick = Rc::new({
                let this = this.clone();
                move |ix, _window, cx| {
                    this.update(cx, |input, cx| input.pick_row(ix, cx));
                }
            });
            let on_hover: ComboHover = Rc::new({
                let this = this.clone();
                move |ix, _window, cx| {
                    this.update(cx, |input, cx| {
                        if input.highlighted != Some(ix) {
                            input.highlighted = Some(ix);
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
                empty: &self.labels.no_suggestions,
                checkable: false,
                indicator: &self.indicator,
                scroll: self.scroll.clone(),
                on_pick: self.open.then_some(on_pick),
                on_hover: self.open.then_some(on_hover),
            });
            let on_dismiss: MenuDismissFn = Rc::new({
                let this = this.clone();
                move |_, cx| this.update(cx, |input, cx| input.close(cx))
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
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(field)
            .when_some(error, |el, message| {
                el.child(
                    div()
                        .px(px(4.0))
                        .font_family(ty.ui_family)
                        .text_size(px(13.0))
                        .text_color(c.error)
                        .child(message),
                )
            })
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
    use crate::testing::{bounds_of, click_id, open_window, press, type_text};

    struct Host {
        tags: Entity<TagInput>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().p(px(24.0)).w(px(360.0)).child(self.tags.clone())
        }
    }

    fn host(cx: &mut TestAppContext) -> (Entity<TagInput>, &mut VisualTestContext) {
        let (view, vcx) = open_window(cx, |_, cx| Host {
            tags: cx.new(|cx| {
                TagInput::new("tags", Theme::dark(), cx)
                    .suggestions(["rust", "gpui", "motion-kit", "Diseño"])
                    .value(["rust"])
                    .width(320.0)
            }),
        });
        let tags = view.read_with(vcx, |host, _| host.tags.clone());
        (tags, vcx)
    }

    #[gpui::test]
    fn enter_adds_and_escape_hides_suggestions(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (tags, vcx) = host(cx);
        click_id(vcx, "tags-field");
        type_text(vcx, "gpui");
        render_frame(vcx);
        assert!(tags.read_with(vcx, |input, _| input.is_open()));
        assert!(bounds_of(vcx, "tags-opt-gpui").is_some());
        press(vcx, "escape");
        assert!(!tags.read_with(vcx, |input, _| input.is_open()));
        press(vcx, "enter");
        assert_eq!(
            tags.read_with(vcx, |input, _| input.value_ref().to_vec()),
            vec![SharedString::from("rust"), SharedString::from("gpui")]
        );
        assert_idle(vcx);
    }

    #[gpui::test]
    fn separators_add_each_tag_and_keep_the_rest(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (tags, vcx) = host(cx);
        click_id(vcx, "tags-field");
        type_text(vcx, "a,b;c");
        assert_eq!(
            tags.read_with(vcx, |input, _| input.value_ref().to_vec()),
            vec![
                SharedString::from("rust"),
                SharedString::from("a"),
                SharedString::from("b")
            ]
        );
        assert_eq!(
            tags.read_with(vcx, |input, cx| input.input.read(cx).text().to_string()),
            "c"
        );
        press(vcx, "enter");
        assert!(tags.read_with(vcx, |input, _| {
            input.value_ref().contains(&SharedString::from("c"))
        }));
    }

    #[gpui::test]
    fn duplicate_flashes_the_existing_chip_without_adding(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (tags, vcx) = host(cx);
        click_id(vcx, "tags-field");
        type_text(vcx, "Rust");
        press(vcx, "enter");
        assert_eq!(
            tags.read_with(vcx, |input, _| input.value_ref().to_vec()),
            vec![SharedString::from("rust")]
        );
        assert!(tags.read_with(vcx, |input, _| input.flash.is_some()));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn max_restrict_and_validate_reject_with_an_error_and_shake(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, cx| Host {
            tags: cx.new(|cx| {
                TagInput::new("tags-bad", Theme::dark(), cx)
                    .suggestions(["rust"])
                    .restrict(true)
                    .max(1)
                    .validate(|tag, _| (tag == "bad").then(|| SharedString::from("no vale")))
                    .width(320.0)
            }),
        });
        let tags = view.read_with(vcx, |host, _| host.tags.clone());
        click_id(vcx, "tags-bad-field");
        type_text(vcx, "java");
        let probe = FrameProbe::start();
        press(vcx, "enter");
        render_frame(vcx);
        assert!(probe.requested() > 0, "the field shakes on rejection");
        assert!(tags.read_with(vcx, |input, _| {
            input
                .error()
                .is_some_and(|message| message.contains("no está en la lista"))
        }));
        assert!(tags.read_with(vcx, |input, _| input.value_ref().is_empty()));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn backspace_arms_then_removes_the_last_chip(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (tags, vcx) = host(cx);
        click_id(vcx, "tags-field");
        press(vcx, "backspace");
        assert_eq!(
            tags.read_with(vcx, |input, _| input.armed.clone()),
            Some(SharedString::from("rust"))
        );
        press(vcx, "backspace");
        assert!(tags.read_with(vcx, |input, _| input.value_ref().is_empty()));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn arrow_down_opens_all_suggestions_and_arrow_up_wraps(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (tags, vcx) = host(cx);
        click_id(vcx, "tags-field");
        press(vcx, "down");
        assert!(tags.read_with(vcx, |input, _| input.is_open()));
        render_frame(vcx);
        assert!(bounds_of(vcx, "tags-opt-gpui").is_some());
        press(vcx, "up");
        assert_eq!(tags.read_with(vcx, |input, _| input.highlighted), Some(2));
    }

    #[gpui::test]
    fn reduced_motion_asks_for_no_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (tags, vcx) = host(cx);
        assert_idle(vcx);
        click_id(vcx, "tags-field");
        type_text(vcx, "gpui");
        render_frame(vcx);
        assert_eq!(FrameProbe::start().requested(), 0);
        assert_idle(vcx);
        press(vcx, "enter");
        assert!(tags.read_with(vcx, |input, _| {
            input.value_ref().contains(&SharedString::from("gpui"))
        }));
        assert_idle(vcx);
    }
}
