//! `Select`: a dropdown with keyboard navigation.
//!
//! The trigger is a tab stop (focus ring on keyboard focus). With the trigger focused:
//!
//! | Key | Closed | Open |
//! |---|---|---|
//! | `Down` / `Up` / `Enter` / `Space` | opens on the current value | next / previous option (`Enter` / `Space` pick it) |
//! | `Home` / `End` | | first / last option |
//! | `Esc` | (falls through) | closes, focus stays on the trigger |
//! | letters | picks the next option starting with them | moves the highlight |
//! | `Tab` | moves on | closes, then moves on |
//! | focus leaves the trigger | | closes, even when the host handles `Tab` itself |
//! | focus leaves the trigger | | closes (also when the host overrides `Tab` and focus moves by itself) |
//!
//! The trigger has a max width and ellipsizes a long label. The list is a plain scrolling column
//! up to [`VIRTUALIZE_ABOVE`] options and a [`VirtualList`] beyond (so a thousand-entry list of
//! fonts or branches costs the same as twenty). Option ids are the option **values**, never
//! indices, so hover and highlight stay with the option when the list changes.
//!
//! ```ignore
//! let theme_select = cx.new(|cx| {
//!     Select::new("theme", theme, cx)
//!         .options([SelectOption::new("system", "Sistema"), SelectOption::new("dark", "Oscuro")])
//!         .with_value("dark")
//!         .max_w(240.0)
//! });
//! cx.subscribe(&theme_select, |this, select, ev: &SelectEvent, cx| {
//!     let SelectEvent::Changed(_) = ev;
//!     this.set_theme(select.read(cx).value().cloned(), cx);
//! })
//! .detach();
//! ```

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Context, ElementId, EventEmitter, FocusHandle, Focusable, IntoElement,
    KeyDownEvent, MouseButton, Pixels, Render, ScrollHandle, ScrollStrategy, SharedString, Size,
    Subscription, Transformation, Window, actions, canvas, deferred, div, prelude::*, px, radians,
};
use mk_theme::{Radius, Theme};

use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::list::{UniformListScrollHandle, VirtualList};
use crate::menu::{
    HighlightFn, MenuDensity, MenuDismissFn, MenuItem, MenuList, MorphMenuElement, RowEnv,
    SelectIndexFn, menu_item_row,
};
use crate::motion::{self, Morph, Pose, Tween, ease, reduced_motion};
use crate::overlay::entrance;
use crate::positioner::{Align, Side};
use mk_icons::{Icon, icon};

/// More options than this and the list is virtualized.
pub const VIRTUALIZE_ABOVE: usize = 50;
const ROW_H: f32 = 32.0;
const LIST_MAX_H: f32 = 320.0;
/// Gap between the trigger and the list.
const LIST_OFFSET: f32 = 4.0;
/// Viewport clearance of the list.
const VIEWPORT_MARGIN: f32 = 8.0;
/// Type-ahead resets after this much silence.
const TYPEAHEAD_RESET: Duration = Duration::from_millis(800);
/// Chevron rotation duration (`300 ms`, `ease::SWATCH` matching web `select.css`).
const CHEVRON_DURATION: Duration = Duration::from_millis(300);
/// Chosen-value entrance duration (`280 ms`, `ease::POP` matching web `select/engine.ts`).
const VALUE_SWAP_DURATION: Duration = Duration::from_millis(280);

actions!(
    mk_select,
    [
        /// Next option (opens the list when closed).
        SelectNext,
        /// Previous option (opens the list when closed).
        SelectPrev,
        /// First option.
        SelectFirst,
        /// Last option.
        SelectLast,
        /// Pick the highlighted option (opens the list when closed).
        SelectConfirm,
        /// `Space`: part of a type-ahead query when one is running, else like `SelectConfirm`.
        SelectSpace,
        /// Close the list.
        SelectCancel,
    ]
);

/// Key context of the trigger.
pub(crate) const CONTEXT: &str = "MkSelect";

/// The trigger radius (`--mk-select-radius, 12px`, `select.css:31`).
const TRIGGER_RADIUS: f32 = 12.0;
/// `color-mix(in srgb, bg 80%, text 8%)` normalised: `text` at 8 / 88 of the mix.
const TRIGGER_HOVER_MIX: f32 = 0.08 / 0.88;

pub(crate) fn bind_keys(cx: &mut App) {
    use gpui::KeyBinding;
    let c = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("down", SelectNext, c),
        KeyBinding::new("up", SelectPrev, c),
        KeyBinding::new("home", SelectFirst, c),
        KeyBinding::new("end", SelectLast, c),
        KeyBinding::new("enter", SelectConfirm, c),
        KeyBinding::new("space", SelectSpace, c),
        KeyBinding::new("escape", SelectCancel, c),
    ]);
}

/// One entry of a [`Select`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectOption {
    /// Stable identity (also the element id of its row).
    pub value: SharedString,
    pub label: SharedString,
    /// Right-aligned muted text (a shortcut, a path, a count).
    pub detail: Option<SharedString>,
    pub disabled: bool,
}

impl SelectOption {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            detail: None,
            disabled: false,
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// What a [`Select`] tells its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectEvent {
    /// The user picked the option at this index ([`Select::value`] has it).
    Changed(usize),
}

/// The dropdown entity. See the [module docs](crate::select).
pub struct Select {
    id: SharedString,
    theme: Theme,
    options: Vec<SelectOption>,
    selected: Option<usize>,
    placeholder: SharedString,
    open: bool,
    highlighted: Option<usize>,
    disabled: bool,
    width: Option<f32>,
    max_w: f32,
    focus: FocusHandle,
    scroll: ScrollHandle,
    vscroll: UniformListScrollHandle,
    trigger_w: Rc<Cell<f32>>,
    trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    panel_size: Rc<Cell<Option<Size<Pixels>>>>,
    panel_bounds: Rc<Cell<Bounds<Pixels>>>,
    resolved_side: Rc<Cell<Side>>,
    morph: Morph,
    opened_at: Option<Instant>,
    chevron: Tween<f32>,
    value_anim: Option<(Instant, i8)>,
    query: String,
    last_key: Option<Instant>,
    _blur: Option<Subscription>,
}

impl EventEmitter<SelectEvent> for Select {}

impl Focusable for Select {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// The next enabled index from `from` in direction `dir` (+1 / -1), clamped at the ends (no wrap).
pub(crate) fn step(disabled: &[bool], from: Option<usize>, dir: i32) -> Option<usize> {
    let n = disabled.len();
    if n == 0 {
        return None;
    }
    let mut i = match from {
        Some(f) => f as i64 + i64::from(dir),
        None if dir > 0 => 0,
        None => n as i64 - 1,
    };
    while (0..n as i64).contains(&i) {
        if !disabled[i as usize] {
            return Some(i as usize);
        }
        i += i64::from(dir);
    }
    from.filter(|f| !disabled.get(*f).copied().unwrap_or(true))
}

/// The option a type-ahead `query` points at: one repeated letter cycles through the options that
/// start with it (from the one after `current`); a longer query matches by prefix from `current`.
pub(crate) fn typeahead_match(
    labels: &[&str],
    disabled: &[bool],
    current: Option<usize>,
    query: &str,
) -> Option<usize> {
    let q = query.to_lowercase();
    let chars: Vec<char> = q.chars().collect();
    let first = *chars.first()?;
    let n = labels.len();
    if n == 0 {
        return None;
    }
    let repeated = chars.iter().all(|c| *c == first);
    let (needle, from) = if chars.len() == 1 || repeated {
        (first.to_string(), current.map_or(0, |c| c + 1))
    } else {
        (q, current.unwrap_or(0))
    };
    (0..n)
        .map(|k| (from + k) % n)
        .find(|&i| !disabled[i] && labels[i].to_lowercase().starts_with(&needle))
}

impl Select {
    pub fn new(id: impl Into<SharedString>, theme: Theme, cx: &mut Context<Self>) -> Self {
        Self {
            id: id.into(),
            theme,
            options: Vec::new(),
            selected: None,
            placeholder: SharedString::default(),
            open: false,
            highlighted: None,
            disabled: false,
            width: None,
            max_w: 320.0,
            focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            vscroll: UniformListScrollHandle::new(),
            trigger_w: Rc::new(Cell::new(0.0)),
            trigger_bounds: Rc::new(Cell::new(None)),
            panel_size: Rc::new(Cell::new(None)),
            panel_bounds: Rc::new(Cell::new(Bounds::default())),
            resolved_side: Rc::new(Cell::new(Side::Bottom)),
            morph: Morph::new()
                .with_durations(motion::MENU_OPEN_DURATION, motion::MENU_CLOSE_DURATION),
            opened_at: None,
            chevron: Tween::new(0.0),
            value_anim: None,
            query: String::new(),
            last_key: None,
            _blur: None,
        }
    }

    // ----- builders ------------------------------------------------------------------------

    pub fn options(mut self, options: impl IntoIterator<Item = SelectOption>) -> Self {
        self.options = options.into_iter().collect();
        self
    }

    /// Initial selection by value (no event).
    pub fn with_value(mut self, value: &str) -> Self {
        self.selected = self.options.iter().position(|o| o.value == value);
        self
    }

    /// Text shown while nothing is selected.
    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// Fixed trigger width in px (default: fit the label between 120 px and [`Select::max_w`]).
    pub fn width(mut self, px: f32) -> Self {
        self.width = Some(px);
        self
    }

    /// Widest the trigger may grow (default 320); a longer label is cut with an ellipsis.
    pub fn max_w(mut self, px: f32) -> Self {
        self.max_w = px;
        self
    }

    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }

    // ----- state ---------------------------------------------------------------------------

    pub fn selected_index(&self) -> Option<usize> {
        self.selected
    }

    /// The value of the selected option (`None` while nothing is selected).
    pub fn value(&self) -> Option<&SharedString> {
        self.selected
            .and_then(|i| self.options.get(i))
            .map(|o| &o.value)
    }

    pub fn options_len(&self) -> usize {
        self.options.len()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn highlighted_index(&self) -> Option<usize> {
        self.highlighted
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        if self.theme != theme {
            self.theme = theme;
            cx.notify();
        }
    }

    /// Replaces the options, keeping the selection when its value is still there. No event.
    pub fn set_options(
        &mut self,
        options: impl IntoIterator<Item = SelectOption>,
        cx: &mut Context<Self>,
    ) {
        let keep = self.value().cloned();
        self.options = options.into_iter().collect();
        self.selected = keep.and_then(|v| self.options.iter().position(|o| o.value == v));
        self.highlighted = self.highlighted.filter(|i| *i < self.options.len());
        cx.notify();
    }

    /// Selects by value from outside (hot reload). No event.
    pub fn select_value(&mut self, value: &str, cx: &mut Context<Self>) {
        let ix = self.options.iter().position(|o| o.value == value);
        if ix != self.selected {
            let before = self.selected;
            self.selected = ix;
            if let Some(after) = ix
                && !reduced_motion()
            {
                let dir = match before {
                    Some(b) if after < b => -1,
                    _ => 1,
                };
                self.value_anim = Some((motion::now(), dir));
            }
            cx.notify();
        }
    }

    pub fn set_disabled(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.disabled != on {
            self.disabled = on;
            if on && self.open {
                self.open = false;
                self.morph.close_at(motion::now());
                self.chevron.to(0.0, CHEVRON_DURATION, ease::SWATCH);
            }
            cx.notify();
        }
    }

    pub fn focus(&self, window: &mut Window) {
        window.focus(&self.focus);
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        if self.open || self.disabled || self.options.is_empty() {
            return;
        }
        let at = motion::now();
        self.open = true;
        self.opened_at = Some(at);
        self.morph.open_at(at);
        self.chevron.to(180.0, CHEVRON_DURATION, ease::SWATCH);
        let disabled = self.disabled_flags();
        self.highlighted = self
            .selected
            .filter(|i| !disabled[*i])
            .or_else(|| step(&disabled, None, 1));
        self.reveal();
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            self.morph.close_at(motion::now());
            self.chevron.to(0.0, CHEVRON_DURATION, ease::SWATCH);
            self.query.clear();
            cx.notify();
        }
    }

    fn disabled_flags(&self) -> Vec<bool> {
        self.options.iter().map(|o| o.disabled).collect()
    }

    fn reveal(&self) {
        if let Some(i) = self.highlighted {
            if self.options.len() > VIRTUALIZE_ABOVE {
                self.vscroll.scroll_to_item(i, ScrollStrategy::Center);
            } else {
                self.scroll.scroll_to_item(i);
            }
        }
    }

    fn pick(&mut self, ix: usize, cx: &mut Context<Self>) {
        if self.options.get(ix).is_none_or(|o| o.disabled) {
            return;
        }
        let before = self.selected;
        let changed = self.selected != Some(ix);
        self.selected = Some(ix);
        self.highlighted = Some(ix);
        self.open = false;
        self.morph.close_at(motion::now());
        self.chevron.to(0.0, CHEVRON_DURATION, ease::SWATCH);
        self.query.clear();
        if changed {
            if !reduced_motion() {
                let dir = match before {
                    Some(b) if ix < b => -1,
                    _ => 1,
                };
                self.value_anim = Some((motion::now(), dir));
            }
            cx.emit(SelectEvent::Changed(ix));
        }
        cx.notify();
    }

    fn highlight(&mut self, ix: Option<usize>, cx: &mut Context<Self>) {
        if self.highlighted != ix {
            self.highlighted = ix;
            cx.notify();
        }
    }

    fn mv(&mut self, dir: i32, cx: &mut Context<Self>) {
        if !self.open {
            self.open(cx);
            return;
        }
        let next = step(&self.disabled_flags(), self.highlighted, dir);
        self.highlight(next, cx);
        self.reveal();
    }

    fn edge(&mut self, last: bool, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        let flags = self.disabled_flags();
        let next = if last {
            step(&flags, None, -1)
        } else {
            step(&flags, None, 1)
        };
        self.highlight(next, cx);
        self.reveal();
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        if !self.open {
            self.open(cx);
        } else if let Some(i) = self.highlighted {
            self.pick(i, cx);
        }
    }

    fn type_ahead(&mut self, ch: &str, cx: &mut Context<Self>) {
        let now = motion::now();
        if self
            .last_key
            .is_none_or(|t| now.saturating_duration_since(t) > TYPEAHEAD_RESET)
        {
            self.query.clear();
        }
        self.last_key = Some(now);
        self.query.push_str(ch);
        let labels: Vec<&str> = self.options.iter().map(|o| o.label.as_ref()).collect();
        let current = if self.open {
            self.highlighted
        } else {
            self.selected
        };
        let Some(hit) = typeahead_match(&labels, &self.disabled_flags(), current, &self.query)
        else {
            return;
        };
        if self.open {
            self.highlight(Some(hit), cx);
            self.reveal();
        } else {
            self.pick(hit, cx);
        }
    }

    fn typeahead_active(&self) -> bool {
        !self.query.is_empty()
            && self
                .last_key
                .is_some_and(|t| motion::now().saturating_duration_since(t) <= TYPEAHEAD_RESET)
    }
}

/// The options as menu entries: the value is the row id, the detail a right-aligned hint and the
/// selected option carries the check (and the `accent_soft` fill of the active selection).
fn menu_items(options: &[SelectOption], selected: Option<usize>) -> Vec<MenuItem> {
    options
        .iter()
        .enumerate()
        .map(|(ix, o)| {
            let mut item = MenuItem::action(o.value.clone(), o.label.clone())
                .disabled(o.disabled)
                .checked(selected == Some(ix));
            if let Some(detail) = &o.detail {
                item = item.shortcut(detail.clone());
            }
            item
        })
        .collect()
}

impl Render for Select {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::ensure_init(cx);
        if self._blur.is_none() {
            // Needs the window: subscribe on the first frame. Focus leaving the trigger (a host
            // that overrides `Tab`, a click elsewhere, a window switch) closes the list.
            self._blur = Some(cx.on_focus_out(&self.focus, window, |s, _, _, cx| s.close(cx)));
        }
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let theme = self.theme;
        let this = cx.entity();
        // Domain id: the caller's, not the entity's.
        let base = ElementId::from(self.id.clone());

        let (label, is_placeholder) = match self.selected.and_then(|i| self.options.get(i)) {
            Some(o) => (o.label.clone(), false),
            None => (self.placeholder.clone(), true),
        };
        let at = motion::now();
        let chevron_deg = self.chevron.tick(window);
        let (val_dy, val_opacity) = match self.value_anim {
            Some((start, dir)) => {
                let p = motion::progress(start, VALUE_SWAP_DURATION, at);
                if p >= 1.0 {
                    self.value_anim = None;
                    (0.0, 1.0)
                } else {
                    motion::request_frame(window);
                    let e = ease::POP.solve(p);
                    (
                        (6.0 * f32::from(dir)) * (1.0 - e),
                        e.clamp(0.0, 1.0).powi(2),
                    )
                }
            }
            None => (0.0, 1.0),
        };
        let trigger_hover = motion::lerp(c.surface_2, c.text, TRIGGER_HOVER_MIX);
        let track = self.trigger_w.clone();
        let track_bounds = self.trigger_bounds.clone();
        let handle = self.focus.clone();
        let trigger_id = ElementId::NamedChild(Box::new(base.clone()), "trigger".into());
        let trigger = div()
            .id(trigger_id.clone())
            .key_context(CONTEXT)
            .relative()
            .track_focus(&self.focus)
            .on_action(cx.listener(|s, _: &SelectNext, _, cx| s.mv(1, cx)))
            .on_action(cx.listener(|s, _: &SelectPrev, _, cx| s.mv(-1, cx)))
            .on_action(cx.listener(|s, _: &SelectFirst, _, cx| s.edge(false, cx)))
            .on_action(cx.listener(|s, _: &SelectLast, _, cx| s.edge(true, cx)))
            .on_action(cx.listener(|s, _: &SelectConfirm, _, cx| s.confirm(cx)))
            .on_action(cx.listener(|s, _: &SelectSpace, _, cx| {
                if s.typeahead_active() {
                    s.type_ahead(" ", cx);
                } else {
                    s.confirm(cx);
                }
            }))
            .on_action(cx.listener(|s, _: &SelectCancel, _, cx| {
                if s.open {
                    s.close(cx);
                } else {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|s, _: &focus::FocusNext, window, cx| {
                s.close(cx);
                window.focus_next();
            }))
            .on_action(cx.listener(|s, _: &focus::FocusPrev, window, cx| {
                s.close(cx);
                window.focus_prev();
            }))
            .on_key_down(cx.listener(|s, ev: &KeyDownEvent, _, cx| {
                let m = ev.keystroke.modifiers;
                if m.control || m.alt || m.platform || m.function {
                    return;
                }
                if let Some(ch) = ev
                    .keystroke
                    .key_char
                    .as_deref()
                    .filter(|c| c.chars().all(|ch| !ch.is_control()))
                {
                    s.type_ahead(ch, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, window, cx| {
                    window.focus(&s.focus);
                    if s.open {
                        s.close(cx);
                    } else {
                        s.open(cx);
                    }
                }),
            )
            .when(self.disabled, |d| d.opacity(crate::DISABLED_OPACITY))
            .when(!self.disabled, |d| d.cursor_pointer())
            .h(px(32.0))
            .when_some(self.width, |d, w| d.w(px(w)))
            .when(self.width.is_none(), |d| {
                d.min_w(px(120.0)).max_w(px(self.max_w))
            })
            .px(px(12.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            // `select.css:31,44-46`: radius 12; hover / open mix `text` 8 % into the fill.
            .rounded(px(TRIGGER_RADIUS))
            .bg(if self.open {
                trigger_hover
            } else {
                c.surface_2
            })
            .when(!self.disabled, |d| d.hover(move |s| s.bg(trigger_hover)))
            .font_family(ty.ui_family)
            .text_size(px(ty.ui_size_md))
            .text_color(if is_placeholder { c.outline } else { c.text })
            .child(
                div().flex_1().min_w_0().overflow_hidden().child(
                    div()
                        .relative()
                        .top(px(val_dy))
                        .opacity(val_opacity)
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(label),
                ),
            )
            .child(
                icon(Icon::ChevronDown, 16.0, c.muted)
                    .with_transformation(Transformation::rotate(radians(chevron_deg.to_radians()))),
            )
            .child(
                canvas(
                    move |b, _, _| {
                        track.set(f32::from(b.size.width));
                        track_bounds.set(Some(b));
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full(),
            )
            .child(focus::ring_element(
                handle,
                trigger_id.to_string(),
                TRIGGER_RADIUS,
                theme.focus_ring(),
            ));
        let trigger = crate::layout_probe::mark(
            trigger,
            crate::layout_probe::BoxKind::Select,
            String::new(),
            false,
        );
        let trigger = trigger.debug_selector({
            let id = format!(
                "{}",
                ElementId::NamedChild(Box::new(base.clone()), "trigger".into())
            );
            move || id
        });

        if !self.open && !self.morph.is_visible_at(at) {
            self.opened_at = None;
        }
        let visible = (self.open || self.morph.is_visible_at(at)) && !self.options.is_empty();
        #[cfg(test)]
        crate::render_log::note(&format!("{}-panel", self.id), visible);
        let panel = visible.then(|| {
            if self.open && self.trigger_bounds.get().is_none() {
                window.refresh();
            }
            let n = self.options.len();
            let list_h = (n as f32 * ROW_H).min(LIST_MAX_H);
            let width = self
                .trigger_w
                .get()
                .clamp(160.0, 480.0)
                .max(self.width.unwrap_or(0.0).min(480.0));
            let items = menu_items(&self.options, self.selected);
            let hi = self.highlighted;
            let panel_id = ElementId::NamedChild(Box::new(base.clone()), "panel".into());
            let content_opacity = if self.open {
                1.0
            } else {
                self.morph.content_opacity_at(at)
            };

            let on_highlight: HighlightFn = Rc::new({
                let this = this.clone();
                move |ix, _, _, cx| this.update(cx, |s, cx| s.highlight(ix, cx))
            });
            let on_select: SelectIndexFn = Rc::new({
                let this = this.clone();
                move |ix, _, cx| this.update(cx, |s, cx| s.pick(ix, cx))
            });
            let on_dismiss: MenuDismissFn = Rc::new({
                let this = this.clone();
                move |_, cx| this.update(cx, |s, cx| s.close(cx))
            });

            let surface: AnyElement = if n > VIRTUALIZE_ABOVE {
                // Virtualized: only the visible rows are built, each by the shared menu row.
                let items: Rc<[MenuItem]> = items.into();
                let prefix = base.clone();
                let on_hl = self.open.then_some(on_highlight);
                let on_sel = self.open.then_some(on_select);
                let elapsed = self.opened_at.map(|s| at.saturating_duration_since(s));
                // Web `flowInMenu` over the rows that fit in the list (the virtual list builds
                // only those), last row first.
                let visible = ((list_h / ROW_H).ceil() as usize).clamp(1, n.max(1));
                let anim_running = self.open
                    && !reduced_motion()
                    && elapsed.is_some_and(|el| entrance::items_running(visible, el));
                let vpanel = div()
                    .id(panel_id)
                    .w(px(width))
                    .p(px(4.0))
                    .font_family(ty.ui_family)
                    .text_color(c.text)
                    .text_size(px(ty.ui_size_md))
                    .flex()
                    .flex_col()
                    .when(content_opacity < 1.0, |d| d.opacity(content_opacity))
                    .child(
                        VirtualList::new(
                            ElementId::NamedChild(Box::new(base.clone()), "vlist".into()),
                            n,
                            ROW_H,
                            move |range, _, _| {
                                let mut env = RowEnv::for_items(
                                    &theme,
                                    MenuDensity::Default,
                                    &items,
                                    &prefix,
                                );
                                env.highlighted = hi;
                                env.on_highlight = on_hl.as_ref();
                                env.on_select = on_sel.as_ref();
                                range
                                    .clone()
                                    .map(|ix| {
                                        let pose = match elapsed {
                                            Some(el) => entrance::item_pose(
                                                ix.saturating_sub(range.start),
                                                visible,
                                                el,
                                            ),
                                            None => Pose::REST,
                                        };
                                        menu_item_row(&env, ix, &items[ix], pose)
                                    })
                                    .collect()
                            },
                        )
                        .track_scroll(self.vscroll.clone())
                        .h(px(list_h)),
                    )
                    .when(anim_running, |d| {
                        d.child(
                            canvas(
                                |_, _, _| (),
                                |_, (), window, _| motion::request_frame(window),
                            )
                            .absolute()
                            .w(px(0.0))
                            .h(px(0.0)),
                        )
                    })
                    .debug_selector(|| "menu-panel".to_string());
                layout_probe::mark(vpanel, BoxKind::Region, "menu-panel", false).into_any_element()
            } else {
                let mut ml = MenuList::new(panel_id, &theme, items)
                    .item_id_prefix(base.clone())
                    .min_width(width)
                    .max_width(width)
                    .max_height(LIST_MAX_H)
                    .highlighted(hi, false)
                    .opened_at(self.opened_at)
                    .entrance_side(self.resolved_side.get())
                    .content_opacity(content_opacity)
                    .animate_items(self.open)
                    .occlude(false)
                    .scroll(self.scroll.clone());
                if self.open {
                    ml = ml.on_highlight(on_highlight).on_select(on_select);
                }
                ml.into_any_element()
            };

            deferred(MorphMenuElement {
                inner: surface,
                morph: self.morph,
                open: self.open,
                preferred_side: Side::Bottom,
                align: Align::Start,
                offset: px(LIST_OFFSET),
                margin: px(VIEWPORT_MARGIN),
                anchor: None,
                trigger_bounds: self.trigger_bounds.clone(),
                panel_size: self.panel_size.clone(),
                panel_bounds: self.panel_bounds.clone(),
                resolved_side: self.resolved_side.clone(),
                final_radius: Radius::MD,
                origin_radius: Some(Radius::CONTROL),
                origin_color: Some(c.surface_2),
                theme,
                on_dismiss: self.open.then_some(on_dismiss),
            })
            .with_priority(1)
        });

        // Same footprint as the trigger inside a row: the root sizes to it.
        div().flex_none().child(trigger).children(panel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_skips_disabled_and_clamps() {
        let d = [false, true, false, false, true];
        assert_eq!(step(&d, None, 1), Some(0));
        assert_eq!(
            step(&d, None, -1),
            Some(3),
            "from the end, skipping the disabled last one"
        );
        assert_eq!(step(&d, Some(0), 1), Some(2), "skips index 1");
        assert_eq!(
            step(&d, Some(3), 1),
            Some(3),
            "no wrap, stays on the last enabled"
        );
        assert_eq!(step(&d, Some(2), -1), Some(0));
        assert_eq!(step(&d, Some(0), -1), Some(0));
        assert_eq!(step(&[], None, 1), None);
        assert_eq!(step(&[true, true], None, 1), None, "nothing enabled");
    }

    #[test]
    fn typeahead_cycles_a_letter_and_extends_a_prefix() {
        let labels = ["Alpha", "Beta", "Bravo", "Brown", "Charlie"];
        let off = [false; 5];
        // One letter: the next match after the current one, wrapping.
        assert_eq!(typeahead_match(&labels, &off, None, "b"), Some(1));
        assert_eq!(typeahead_match(&labels, &off, Some(1), "b"), Some(2));
        assert_eq!(
            typeahead_match(&labels, &off, Some(3), "b"),
            Some(1),
            "wraps"
        );
        // A repeated letter keeps cycling.
        assert_eq!(typeahead_match(&labels, &off, Some(1), "bb"), Some(2));
        // A longer prefix narrows from the current option.
        assert_eq!(typeahead_match(&labels, &off, Some(1), "br"), Some(2));
        assert_eq!(typeahead_match(&labels, &off, Some(2), "bro"), Some(3));
        assert_eq!(typeahead_match(&labels, &off, None, "zz"), None);
        assert_eq!(typeahead_match(&labels, &off, None, ""), None);
        // Case-insensitive, and disabled options are never hit.
        assert_eq!(
            typeahead_match(&labels, &[false, true, false, false, false], None, "BE"),
            None
        );
        assert_eq!(typeahead_match(&labels, &off, None, "CH"), Some(4));
    }

    use gpui::{Entity, TestAppContext, VisualTestContext};

    use crate::motion::testing::{
        assert_idle, freeze_clock, reduced_motion_override, render_frame,
    };
    use crate::testing::{self, press};

    struct EdgeHost {
        select: Entity<Select>,
    }

    impl Render for EdgeHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            // The select hugs the bottom edge of the window.
            div().size_full().relative().child(
                div()
                    .absolute()
                    .left(px(20.0))
                    .bottom(px(12.0))
                    .child(self.select.clone()),
            )
        }
    }

    fn edge_host(cx: &mut TestAppContext) -> (Entity<Select>, &mut VisualTestContext) {
        let (view, vcx) = testing::open_window(cx, |_, cx| {
            let select = cx.new(|cx| {
                Select::new("edge", Theme::dark(), cx)
                    .options(
                        (0..6).map(|i| SelectOption::new(format!("v{i}"), format!("Fila {i}"))),
                    )
                    .with_value("v1")
            });
            EdgeHost { select }
        });
        let select = view.read_with(vcx, |h, _| h.select.clone());
        (select, vcx)
    }

    #[gpui::test]
    fn the_list_opens_upward_near_the_bottom_edge(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (select, vcx) = edge_host(cx);
        let trigger = testing::bounds_of(vcx, "edge-trigger").expect("trigger");
        testing::click_id(vcx, "edge-trigger");
        assert!(select.read_with(vcx, |s, _| s.is_open()));
        render_frame(vcx);
        let first = testing::bounds_of(vcx, "edge-v0").expect("first row");
        let last = testing::bounds_of(vcx, "edge-v5").expect("last row");
        let vp = vcx.update(|w, _| w.viewport_size());
        assert!(
            last.bottom() <= trigger.top(),
            "the list flips above the trigger instead of covering it: {last:?} vs {trigger:?}"
        );
        assert!(first.top() >= px(0.0) && last.bottom() <= vp.height);
    }

    #[gpui::test]
    fn picking_by_keyboard_keeps_focus_on_the_trigger_and_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (select, vcx) = edge_host(cx);
        select.update(vcx, |s, _| s.focus.clone());
        let handle = select.read_with(vcx, |s, _| s.focus.clone());
        vcx.update(|w, _| w.focus(&handle));
        press(vcx, "down");
        assert!(select.read_with(vcx, |s, _| s.is_open()));
        crate::motion::testing::settle(vcx);
        assert_idle(vcx);
        press(vcx, "down enter");
        assert!(!select.read_with(vcx, |s, _| s.is_open()));
        assert_eq!(select.read_with(vcx, |s, _| s.selected_index()), Some(2));
        assert!(
            testing::is_focused(vcx, &handle),
            "focus never left the trigger"
        );
        crate::motion::testing::settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn chevron_rotates_and_chosen_value_animates_then_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (select, vcx) = edge_host(cx);
        let handle = select.read_with(vcx, |s, _| s.focus.clone());
        vcx.update(|w, _| w.focus(&handle));

        assert_eq!(select.read_with(vcx, |s, _| s.chevron.value()), 0.0);
        press(vcx, "down");
        assert!(select.read_with(vcx, |s, _| s.is_open()));
        assert_eq!(select.read_with(vcx, |s, _| s.chevron.target()), 180.0);

        crate::motion::testing::advance(Duration::from_millis(150));
        render_frame(vcx);
        let mid_deg = select.read_with(vcx, |s, _| s.chevron.value());
        assert!(mid_deg > 0.0 && mid_deg <= 270.0);

        crate::motion::testing::settle(vcx);
        assert_eq!(select.read_with(vcx, |s, _| s.chevron.value()), 180.0);
        assert_idle(vcx);

        press(vcx, "down enter");
        assert!(!select.read_with(vcx, |s, _| s.is_open()));
        assert_eq!(select.read_with(vcx, |s, _| s.chevron.target()), 0.0);
        assert!(select.read_with(vcx, |s, _| s.value_anim.is_some()));

        crate::motion::testing::settle(vcx);
        assert_eq!(select.read_with(vcx, |s, _| s.chevron.value()), 0.0);
        assert!(select.read_with(vcx, |s, _| s.value_anim.is_none()));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn select_morph_opens_from_trigger_folds_back_and_passes_layout_audit(cx: &mut TestAppContext) {
        struct MorphSelectHost {
            select: Entity<Select>,
        }

        impl Render for MorphSelectHost {
            fn render(
                &mut self,
                _window: &mut Window,
                _cx: &mut Context<Self>,
            ) -> impl IntoElement {
                div().size_full().p(px(24.0)).child(self.select.clone())
            }
        }

        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = testing::open_window(cx, |_, cx| MorphSelectHost {
            select: cx.new(|cx| {
                Select::new("morph-sel", Theme::dark(), cx)
                    .options(
                        (0..5).map(|i| SelectOption::new(format!("o{i}"), format!("Opción {i}"))),
                    )
                    .with_value("o0")
            }),
        });
        assert_idle(vcx);

        let trigger = testing::bounds_of(vcx, "morph-sel-trigger").expect("trigger");
        testing::click_id(vcx, "morph-sel-trigger");

        // Starts morphed onto the trigger.
        let start = testing::bounds_of(vcx, "menu-panel").expect("panel start");
        assert!(
            (start.origin.x - trigger.origin.x).abs() < px(2.0)
                && (start.origin.y - trigger.origin.y).abs() < px(2.0),
            "select morph starts at trigger: {start:?} vs {trigger:?}"
        );

        crate::motion::testing::advance(Duration::from_millis(200));
        render_frame(vcx);
        let mid = testing::bounds_of(vcx, "menu-panel").expect("panel mid");
        assert_ne!(mid.origin.y, start.origin.y);

        crate::motion::testing::settle(vcx);
        assert_idle(vcx);
        let opened = testing::bounds_of(vcx, "menu-panel").expect("panel open");
        assert!(opened.top() >= trigger.bottom());

        // Esc closes the model at once, folds the morph surface back over 320 ms, then settles idle.
        press(vcx, "escape");
        vcx.run_until_parked();
        assert!(!view.read_with(vcx, |h, cx| h.select.read(cx).is_open()));
        crate::motion::testing::advance(Duration::from_millis(120));
        render_frame(vcx);
        assert!(
            crate::render_log::visible("morph-sel-panel"),
            "select panel remains visible while folding back"
        );

        crate::motion::testing::settle(vcx);
        assert_idle(vcx);
        assert!(!crate::render_log::visible("morph-sel-panel"));
    }
}
