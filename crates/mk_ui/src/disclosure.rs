//! `Disclosure` and `Accordion`: expandable sections with animated height, content fade, and
//! rotating chevron.
//!
//! Parity with web `create-details.ts` (`@yewdiel21/motion-kit`):
//! - Content height and opacity transition in `320 ms` ([`DISCLOSURE_BODY_DURATION`]) with
//!   `ease::SIGNATURE`.
//! - Chevron rotation transitions in `250 ms` ([`DISCLOSURE_CHEVRON_DURATION`]) with
//!   `ease::SIGNATURE`. Web rotates a down-facing chevron `180°`; on desktop GPUI
//!   `Icon::ChevronRight` rotates from `0°` (closed) to `90°` (`FRAC_PI_2` rad, open), matching
//!   desktop disclosure and tree-view conventions.
//! - Zero frames at rest: `request_frame` is called only while a transition is running (`< 320 ms`
//!   and `!reduced_motion()`). Under [`reduced_motion`](crate::reduced_motion), the target state is
//!   reached immediately.
//!
//! ```ignore
//! Disclosure::new("billing-details", &theme, "Billing details", self.open)
//!     .description("Monthly invoice breakdown")
//!     .toggled_at(self.toggled_at)
//!     .on_toggle(cx.listener(|this, next, _, cx| {
//!         this.open = next;
//!         this.toggled_at = Some(mk_ui::motion::now());
//!         cx.notify();
//!     }))
//!     .child("Invoices are generated on the first day of each cycle.")
//! ```

use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ElementId, FontWeight, IntoElement, ParentElement, Pixels, RenderOnce, Rgba,
    SharedString, Transformation, Window, canvas, div, prelude::*, px, radians,
};
use mk_icons::{Icon, icon};
use mk_theme::Theme;

use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::motion::{
    self, DISABLED_OPACITY, HOVER_LAYER, Interaction, PRESS_LAYER, Tween, state_layer,
};

/// Duration of the body height and opacity transition (`320 ms`, matching web `create-details.ts`).
pub const DISCLOSURE_BODY_DURATION: Duration = Duration::from_millis(320);

/// Duration of the chevron rotation (`250 ms`, matching web `TIMING.chevron` / `duration::FAST`).
pub const DISCLOSURE_CHEVRON_DURATION: Duration = Duration::from_millis(250);

const DISCLOSURE_RADIUS: f32 = 10.0;

type ToggleFn = Rc<dyn Fn(bool, &mut Window, &mut App) + 'static>;
type AccordionToggleFn = Rc<dyn Fn(usize, bool, &mut Window, &mut App) + 'static>;

fn eased_progress(open: bool, toggled_at: Option<Instant>, dur: Duration, at: Instant) -> f32 {
    if motion::reduced_motion() {
        return if open { 1.0 } else { 0.0 };
    }
    let Some(start) = toggled_at else {
        return if open { 1.0 } else { 0.0 };
    };
    let linear = motion::progress(start, dur, at);
    let eased = motion::ease::SIGNATURE.solve(linear).clamp(0.0, 1.0);
    if open { eased } else { 1.0 - eased }
}

/// Body openness progress in `0.0..=1.0` (`1.0` open, `0.0` closed) at `at` on `ease::SIGNATURE`.
///
/// With `toggled_at == None` or under [`reduced_motion`](crate::reduced_motion), returns `1.0` if
/// `open` and `0.0` otherwise at once.
///
/// ```
/// use std::time::{Duration, Instant};
/// use mk_ui::disclosure::{DISCLOSURE_BODY_DURATION, disclosure_progress_at};
///
/// let t0 = Instant::now();
/// assert_eq!(disclosure_progress_at(true, None, t0), 1.0);
/// assert_eq!(disclosure_progress_at(false, None, t0), 0.0);
/// assert_eq!(
///     disclosure_progress_at(true, Some(t0), t0 + DISCLOSURE_BODY_DURATION),
///     1.0
/// );
/// ```
pub fn disclosure_progress_at(open: bool, toggled_at: Option<Instant>, at: Instant) -> f32 {
    eased_progress(open, toggled_at, DISCLOSURE_BODY_DURATION, at)
}

/// Chevron clockwise rotation in radians (`0.0` closed ..= `FRAC_PI_2` open) at `at` over
/// [`DISCLOSURE_CHEVRON_DURATION`] (`250 ms`) on `ease::SIGNATURE`.
///
/// ```
/// use std::f32::consts::FRAC_PI_2;
/// use std::time::Instant;
/// use mk_ui::disclosure::{DISCLOSURE_CHEVRON_DURATION, disclosure_chevron_radians_at};
///
/// let t0 = Instant::now();
/// assert_eq!(disclosure_chevron_radians_at(false, None, t0), 0.0);
/// assert!((disclosure_chevron_radians_at(true, None, t0) - FRAC_PI_2).abs() < 1e-6);
/// ```
pub fn disclosure_chevron_radians_at(open: bool, toggled_at: Option<Instant>, at: Instant) -> f32 {
    FRAC_PI_2 * eased_progress(open, toggled_at, DISCLOSURE_CHEVRON_DURATION, at)
}

#[derive(Clone, Copy)]
struct DisclosureState {
    natural_height: Option<Pixels>,
    initialized: bool,
    last_open: bool,
    last_toggled_at: Option<Instant>,
    body_tween: Tween<f32>,
    chevron_tween: Tween<f32>,
}

impl DisclosureState {
    fn new(open: bool) -> Self {
        Self {
            natural_height: None,
            initialized: false,
            last_open: open,
            last_toggled_at: None,
            body_tween: Tween::new(if open { 1.0 } else { 0.0 }),
            chevron_tween: Tween::new(if open { FRAC_PI_2 } else { 0.0 }),
        }
    }
}

/// Single expandable section with automatic body height measurement, `320 ms` height/opacity
/// transition, `250 ms` chevron rotation, and full keyboard support (`Tab`, `Enter`, `Space`).
#[derive(IntoElement)]
pub struct Disclosure {
    id: ElementId,
    theme: Theme,
    summary: SharedString,
    description: Option<SharedString>,
    open: bool,
    toggled_at: Option<Instant>,
    toggled_at_set: bool,
    surface: bool,
    bordered: bool,
    disabled: bool,
    focusable: bool,
    children: Vec<AnyElement>,
    on_toggle: Option<ToggleFn>,
}

impl Disclosure {
    /// Creates a disclosure header + body pair.
    pub fn new(
        id: impl Into<ElementId>,
        theme: &Theme,
        summary: impl Into<SharedString>,
        open: bool,
    ) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            summary: summary.into(),
            description: None,
            open,
            toggled_at: None,
            toggled_at_set: false,
            surface: true,
            bordered: false,
            disabled: false,
            focusable: true,
            children: Vec::new(),
            on_toggle: None,
        }
    }

    /// Timestamp (`motion::now()`) of the latest open/close transition.
    ///
    /// Pass `Some(motion::now())` when changing `open` to drive the `320 ms` / `250 ms` transition,
    /// or `None` to snap to the resting state.
    pub fn toggled_at(mut self, toggled_at: Option<Instant>) -> Self {
        self.toggled_at = toggled_at;
        self.toggled_at_set = true;
        self
    }

    /// Optional muted subtitle shown under the summary in the header.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Adds the body element (can be combined with [`child`](Self::child)).
    pub fn body(mut self, body: impl IntoElement) -> Self {
        self.children.push(body.into_any_element());
        self
    }

    /// Appends an element to the disclosure body.
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }

    /// Appends multiple elements to the disclosure body.
    pub fn children(mut self, children: impl IntoIterator<Item = AnyElement>) -> Self {
        self.children.extend(children);
        self
    }

    /// Tonal card styling (`surface_1` with `10 px` radius) when `true` (default), or flat when
    /// `false`.
    pub fn surface(mut self, surface: bool) -> Self {
        self.surface = surface;
        self
    }

    /// Adds a subtle `1 px` `outline_soft` border (off by default).
    pub fn bordered(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }

    /// Dimmed (`DISABLED_OPACITY` = 0.38), non-clickable, and non-focusable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus (tab stop + ring); on by default.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Called with `!open` on click or `Enter` / `Space` while the header has focus.
    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }
}

impl ParentElement for Disclosure {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Disclosure {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let open = self.open;
        let id = self.id;
        let at = motion::now();

        let state_id =
            ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("disc-state"));
        let state_entity = window.use_keyed_state(state_id, cx, |_, _| DisclosureState::new(open));

        let has_body = !self.children.is_empty();
        let (measured_h, p, angle, body_running, chevron_running) =
            state_entity.update(cx, |st, _| {
                let target_p = if open { 1.0 } else { 0.0 };
                let target_angle = if open { FRAC_PI_2 } else { 0.0 };
                let explicit = self.toggled_at_set;
                let toggled_changed = explicit && st.last_toggled_at != self.toggled_at;
                let open_changed = st.last_open != open;

                if !st.initialized {
                    st.initialized = true;
                    st.last_open = open;
                    st.last_toggled_at = self.toggled_at;
                    if explicit
                        && let Some(start) = self.toggled_at
                        && !motion::reduced_motion()
                    {
                        st.body_tween.set(1.0 - target_p);
                        st.body_tween.to_at(
                            target_p,
                            DISCLOSURE_BODY_DURATION,
                            motion::ease::SIGNATURE,
                            start,
                        );
                        st.chevron_tween.set(FRAC_PI_2 - target_angle);
                        st.chevron_tween.to_at(
                            target_angle,
                            DISCLOSURE_CHEVRON_DURATION,
                            motion::ease::SIGNATURE,
                            start,
                        );
                    } else {
                        st.body_tween.set(target_p);
                        st.chevron_tween.set(target_angle);
                    }
                } else if open_changed || toggled_changed {
                    st.last_open = open;
                    st.last_toggled_at = self.toggled_at;
                    let start_at = if explicit { self.toggled_at } else { Some(at) };
                    if let Some(start) = start_at
                        && !motion::reduced_motion()
                    {
                        st.body_tween.to_at(
                            target_p,
                            DISCLOSURE_BODY_DURATION,
                            motion::ease::SIGNATURE,
                            start,
                        );
                        st.chevron_tween.to_at(
                            target_angle,
                            DISCLOSURE_CHEVRON_DURATION,
                            motion::ease::SIGNATURE,
                            start,
                        );
                    } else {
                        st.body_tween.set(target_p);
                        st.chevron_tween.set(target_angle);
                    }
                } else if motion::reduced_motion() {
                    st.body_tween.set(target_p);
                    st.chevron_tween.set(target_angle);
                }

                let p = st.body_tween.value_at(at).clamp(0.0, 1.0);
                let angle = st.chevron_tween.value_at(at).clamp(0.0, FRAC_PI_2);
                let body_running =
                    has_body && !motion::reduced_motion() && st.body_tween.is_running_at(at);
                let chevron_running =
                    !motion::reduced_motion() && st.chevron_tween.is_running_at(at);
                (st.natural_height, p, angle, body_running, chevron_running)
            });

        if body_running || chevron_running {
            motion::request_frame(window);
        }

        let chevron_color = if open { c.text } else { c.muted };
        let mut chevron = icon(Icon::ChevronRight, 16.0, chevron_color);
        if angle.abs() > f32::EPSILON {
            chevron = chevron.with_transformation(Transformation::rotate(radians(angle)));
        }

        let interactive = !self.disabled && self.on_toggle.is_some();
        let focus = (interactive && self.focusable).then(|| focus::handle(window, cx, &id));

        let base_bg = if self.surface { c.surface_1 } else { c.bg };
        let hover_bg = if self.surface {
            state_layer(c.text, base_bg, Interaction::Hover)
        } else {
            Rgba {
                a: HOVER_LAYER * c.text.a,
                ..c.text
            }
        };
        let press_bg = if self.surface {
            state_layer(c.text, base_bg, Interaction::Press)
        } else {
            Rgba {
                a: PRESS_LAYER * c.text.a,
                ..c.text
            }
        };

        let mut header = div()
            .id(id.clone())
            .occlude()
            .w_full()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(10.0))
            .px(px(14.0))
            .py(px(10.0))
            .rounded(px(DISCLOSURE_RADIUS))
            .when(interactive, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .active(move |s| s.bg(press_bg))
            })
            .child(div().flex_none().pt(px(2.0)).child(chevron))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c.text)
                            .child(self.summary),
                    )
                    .when_some(self.description, |d, desc| {
                        d.child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(17.0))
                                .text_color(c.muted)
                                .child(desc),
                        )
                    }),
            );

        if let (true, Some(on_toggle)) = (interactive, self.on_toggle) {
            let next = !open;
            header = header.on_click(move |_, window, cx| {
                on_toggle(next, window, cx);
            });
        }

        let header = focus::wire(
            header,
            focus,
            &id,
            DISCLOSURE_RADIUS,
            self.theme.focus_ring(),
        );
        let header = layout_probe::mark(header, BoxKind::Widget, id.to_string(), false);

        let body_el = if !has_body || (!open && p <= 0.0 && !body_running) {
            None
        } else {
            let ps = state_entity;
            let measure = canvas(
                move |bounds, _, cx| {
                    ps.update(cx, |s, _| {
                        s.natural_height = Some(bounds.size.height);
                    });
                },
                |_, (), _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full();

            let inner = div()
                .flex_none()
                .relative()
                .w_full()
                .px(px(14.0))
                .pb(px(12.0))
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(c.text)
                .flex()
                .flex_col()
                .gap(px(6.0))
                .children(self.children)
                .child(measure);

            if open && p >= 1.0 && !body_running {
                Some(div().w_full().flex().flex_col().child(inner))
            } else {
                let h_nat = measured_h.map(f32::from).unwrap_or(0.0);
                let h_cur = (h_nat * p).max(0.0);
                Some(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .h(px(h_cur))
                        .opacity(p)
                        .child(inner),
                )
            }
        };

        div()
            .w_full()
            .flex()
            .flex_col()
            .font_family(ty.ui_family)
            .rounded(px(DISCLOSURE_RADIUS))
            .when(self.surface, |d| d.bg(c.surface_1))
            .when(self.bordered, |d| d.border_1().border_color(c.outline_soft))
            .when(self.disabled, |d| d.opacity(DISABLED_OPACITY))
            .child(header)
            .children(body_el)
    }
}

/// Whether an [`Accordion`] allows one open item at a time or multiple.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccordionMode {
    /// Only one item is expected to stay open at once (see [`toggle_single`]).
    #[default]
    Single,
    /// Any combination of items may be open independently (see [`toggle_multi`]).
    Multiple,
}

/// Updates single-selection accordion state: clicking the open item closes it (`None`), clicking
/// any other item opens it (`Some(ix)`).
///
/// ```
/// use mk_ui::disclosure::toggle_single;
///
/// assert_eq!(toggle_single(None, 1), Some(1));
/// assert_eq!(toggle_single(Some(1), 1), None);
/// assert_eq!(toggle_single(Some(1), 2), Some(2));
/// ```
pub fn toggle_single(current: Option<usize>, ix: usize) -> Option<usize> {
    if current == Some(ix) { None } else { Some(ix) }
}

/// Flips item `ix` in a multi-selection accordion state slice (no-op if out of bounds).
///
/// ```
/// use mk_ui::disclosure::toggle_multi;
///
/// let mut open = [true, false, false];
/// toggle_multi(&mut open, 1);
/// assert_eq!(open, [true, true, false]);
/// toggle_multi(&mut open, 0);
/// assert_eq!(open, [false, true, false]);
/// ```
pub fn toggle_multi(states: &mut [bool], ix: usize) {
    if let Some(slot) = states.get_mut(ix) {
        *slot = !*slot;
    }
}

/// One item inside an [`Accordion`].
pub struct AccordionItem {
    id: Option<ElementId>,
    summary: SharedString,
    description: Option<SharedString>,
    open: bool,
    toggled_at: Option<Instant>,
    toggled_at_set: bool,
    disabled: bool,
    focusable: bool,
    children: Vec<AnyElement>,
    on_toggle: Option<ToggleFn>,
}

impl AccordionItem {
    /// Creates an enabled accordion item with `summary` and current `open` state.
    pub fn new(summary: impl Into<SharedString>, open: bool) -> Self {
        Self {
            id: None,
            summary: summary.into(),
            description: None,
            open,
            toggled_at: None,
            toggled_at_set: false,
            disabled: false,
            focusable: true,
            children: Vec::new(),
            on_toggle: None,
        }
    }

    /// Explicit element id for this item's header (defaults to `<accordion_id>-<ix>`).
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Optional muted subtitle shown under the summary.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Per-item transition start timestamp (overrides the parent [`Accordion::toggled_at`]).
    pub fn toggled_at(mut self, toggled_at: Option<Instant>) -> Self {
        self.toggled_at = toggled_at;
        self.toggled_at_set = true;
        self
    }

    /// Adds a body element to this item.
    pub fn body(mut self, body: impl IntoElement) -> Self {
        self.children.push(body.into_any_element());
        self
    }

    /// Appends a child element to this item's body.
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }

    /// Dimmed (`DISABLED_OPACITY` = 0.38), non-clickable, and non-focusable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus (tab stop + ring); on by default.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Per-item toggle callback receiving `!open`.
    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }
}

impl ParentElement for AccordionItem {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

#[derive(Clone, Copy, Default)]
struct AccordionItemAnim {
    last_open: bool,
    toggled_at: Option<Instant>,
}

#[derive(Clone, Default)]
struct AccordionAnimState {
    items: Vec<AccordionItemAnim>,
}

/// Vertical stack of [`Disclosure`] items separated by tonal spacing (`6 px` gap, no divider
/// lines unless `.bordered(true)` is set).
///
/// Tracks per-item open state changes so a container-level [`toggled_at`](Self::toggled_at) only
/// animates the item(s) whose `open` state actually changed.
///
/// ```ignore
/// Accordion::new("faq", &theme)
///     .mode(AccordionMode::Single)
///     .toggled_at(self.toggled_at)
///     .on_toggle(cx.listener(|this, ix, _, cx| {
///         this.selected = Accordion::toggle_single(this.selected, ix);
///         this.toggled_at = Some(mk_ui::motion::now());
///         cx.notify();
///     }))
///     .item(AccordionItem::new("Question 1", selected == Some(0)).child("Answer 1"))
///     .item(AccordionItem::new("Question 2", selected == Some(1)).child("Answer 2"))
/// ```
#[derive(IntoElement)]
pub struct Accordion {
    id: ElementId,
    theme: Theme,
    mode: AccordionMode,
    toggled_at: Option<Instant>,
    toggled_at_set: bool,
    surface: bool,
    bordered: bool,
    focusable: bool,
    items: Vec<AccordionItem>,
    on_toggle: Option<AccordionToggleFn>,
}

impl Accordion {
    /// Creates an empty accordion with [`AccordionMode::Single`] and tonal card surfaces.
    pub fn new(id: impl Into<ElementId>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            mode: AccordionMode::default(),
            toggled_at: None,
            toggled_at_set: false,
            surface: true,
            bordered: false,
            focusable: true,
            items: Vec::new(),
            on_toggle: None,
        }
    }

    /// Sets [`AccordionMode::Single`] or [`AccordionMode::Multiple`].
    pub fn mode(mut self, mode: AccordionMode) -> Self {
        self.mode = mode;
        self
    }

    /// Timestamp (`motion::now()`) applied to items whose `open` state changed since the previous
    /// render.
    pub fn toggled_at(mut self, toggled_at: Option<Instant>) -> Self {
        self.toggled_at = toggled_at;
        self.toggled_at_set = true;
        self
    }

    /// Tonal card styling (`surface_1`, `10 px` radius) on items when `true` (default), or flat
    /// when `false`.
    pub fn surface(mut self, surface: bool) -> Self {
        self.surface = surface;
        self
    }

    /// Adds a subtle `1 px` `outline_soft` border on each item (off by default).
    pub fn bordered(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }

    /// Keyboard focus (tab stop + ring) for all items; on by default.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Appends one [`AccordionItem`].
    pub fn item(mut self, item: AccordionItem) -> Self {
        self.items.push(item);
        self
    }

    /// Appends multiple [`AccordionItem`]s.
    pub fn items(mut self, items: impl IntoIterator<Item = AccordionItem>) -> Self {
        self.items.extend(items);
        self
    }

    /// Called with `(item_index, !item_open)` when any enabled item is toggled.
    pub fn on_toggle(mut self, f: impl Fn(usize, bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    /// Helper for [`AccordionMode::Single`] state updates (see [`toggle_single`]).
    pub fn toggle_single(current: Option<usize>, ix: usize) -> Option<usize> {
        toggle_single(current, ix)
    }

    /// Helper for [`AccordionMode::Multiple`] state updates (see [`toggle_multi`]).
    pub fn toggle_multi(states: &mut [bool], ix: usize) {
        toggle_multi(states, ix);
    }
}

impl RenderOnce for Accordion {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let at = motion::now();
        let acc_id = self.id.clone();
        let acc_id_str = acc_id.to_string();
        let state_id = ElementId::NamedChild(
            Box::new(acc_id.clone()),
            SharedString::new_static("acc-state"),
        );
        let state_entity =
            window.use_keyed_state(state_id, cx, |_, _| AccordionAnimState::default());

        let item_toggled_ats: Vec<Option<Instant>> = state_entity.update(cx, |st, _| {
            let len = self.items.len();
            if st.items.len() != len {
                st.items = self
                    .items
                    .iter()
                    .map(|item| AccordionItemAnim {
                        last_open: item.open,
                        toggled_at: if item.toggled_at_set {
                            item.toggled_at
                        } else {
                            None
                        },
                    })
                    .collect();
            } else {
                for (slot, item) in st.items.iter_mut().zip(self.items.iter()) {
                    if item.toggled_at_set {
                        slot.last_open = item.open;
                        slot.toggled_at = item.toggled_at;
                    } else if slot.last_open != item.open {
                        slot.last_open = item.open;
                        slot.toggled_at = if self.toggled_at_set {
                            self.toggled_at
                        } else {
                            Some(at)
                        };
                    } else if let Some(started) = slot.toggled_at
                        && motion::progress(started, DISCLOSURE_BODY_DURATION, at) >= 1.0
                    {
                        slot.toggled_at = None;
                    }
                }
            }
            st.items.iter().map(|s| s.toggled_at).collect()
        });

        let _ = self.mode;
        let on_acc_toggle = self.on_toggle;
        let theme = self.theme;
        let surface = self.surface;
        let bordered = self.bordered;
        let default_focusable = self.focusable;

        let children = self.items.into_iter().enumerate().map(|(ix, item)| {
            let item_id = item.id.unwrap_or_else(|| {
                ElementId::Name(SharedString::from(format!("{acc_id_str}-{ix}")))
            });
            let toggled_at = item_toggled_ats.get(ix).copied().flatten();
            let mut d = Disclosure::new(item_id, &theme, item.summary, item.open)
                .toggled_at(toggled_at)
                .surface(surface)
                .bordered(bordered)
                .disabled(item.disabled)
                .focusable(item.focusable && default_focusable)
                .children(item.children);
            if let Some(desc) = item.description {
                d = d.description(desc);
            }
            let item_cb = item.on_toggle;
            let acc_cb = on_acc_toggle.clone();
            if item_cb.is_some() || acc_cb.is_some() {
                d = d.on_toggle(move |next, window, cx| {
                    if let Some(cb) = &item_cb {
                        cb(next, window, cx);
                    }
                    if let Some(cb) = &acc_cb {
                        cb(ix, next, window, cx);
                    }
                });
            }
            d
        });

        div()
            .id(acc_id)
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .children(children)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext, Window, div, px};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{self, press};

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn disclosure_progress_at_follows_signature_and_bounds() {
        let _r = reduced_motion_override(false);
        let t0 = motion::now();

        assert_eq!(disclosure_progress_at(false, None, t0), 0.0);
        assert_eq!(disclosure_progress_at(true, None, t0), 1.0);

        // Opening: 0.0 -> 1.0 over 320 ms.
        assert_eq!(disclosure_progress_at(true, Some(t0), t0), 0.0);
        let mid_open = disclosure_progress_at(true, Some(t0), t0 + ms(160));
        assert!(mid_open > 0.5 && mid_open < 1.0, "mid_open={mid_open}");
        assert_eq!(
            disclosure_progress_at(true, Some(t0), t0 + DISCLOSURE_BODY_DURATION),
            1.0
        );
        assert_eq!(disclosure_progress_at(true, Some(t0), t0 + ms(500)), 1.0);

        // Closing: 1.0 -> 0.0 over 320 ms.
        assert_eq!(disclosure_progress_at(false, Some(t0), t0), 1.0);
        let mid_close = disclosure_progress_at(false, Some(t0), t0 + ms(160));
        assert!(mid_close > 0.0 && mid_close < 0.5, "mid_close={mid_close}");
        assert_eq!(
            disclosure_progress_at(false, Some(t0), t0 + DISCLOSURE_BODY_DURATION),
            0.0
        );
    }

    #[test]
    fn disclosure_chevron_radians_at_turns_0_to_90_in_250_ms() {
        let _r = reduced_motion_override(false);
        let t0 = motion::now();

        assert_eq!(disclosure_chevron_radians_at(false, None, t0), 0.0);
        assert!((disclosure_chevron_radians_at(true, None, t0) - FRAC_PI_2).abs() < 1e-6);

        assert_eq!(disclosure_chevron_radians_at(true, Some(t0), t0), 0.0);
        let mid = disclosure_chevron_radians_at(true, Some(t0), t0 + ms(125));
        assert!(mid > 0.0 && mid < FRAC_PI_2, "mid={mid}");
        assert!(
            (disclosure_chevron_radians_at(true, Some(t0), t0 + DISCLOSURE_CHEVRON_DURATION)
                - FRAC_PI_2)
                .abs()
                < 1e-6
        );

        assert!((disclosure_chevron_radians_at(false, Some(t0), t0) - FRAC_PI_2).abs() < 1e-6);
        assert_eq!(
            disclosure_chevron_radians_at(false, Some(t0), t0 + DISCLOSURE_CHEVRON_DURATION),
            0.0
        );
    }

    #[test]
    fn reduced_motion_snaps_progress_and_chevron_at_once() {
        let _r = reduced_motion_override(true);
        let t0 = motion::now();

        assert_eq!(disclosure_progress_at(true, Some(t0), t0), 1.0);
        assert_eq!(disclosure_progress_at(false, Some(t0), t0), 0.0);
        assert!((disclosure_chevron_radians_at(true, Some(t0), t0) - FRAC_PI_2).abs() < 1e-6);
        assert_eq!(disclosure_chevron_radians_at(false, Some(t0), t0), 0.0);
    }

    #[test]
    fn accordion_toggle_helpers_behave_for_single_and_multiple() {
        assert_eq!(toggle_single(None, 0), Some(0));
        assert_eq!(toggle_single(Some(0), 0), None);
        assert_eq!(toggle_single(Some(0), 2), Some(2));
        assert_eq!(Accordion::toggle_single(Some(2), 1), Some(1));

        let mut multi = [false, true, false];
        toggle_multi(&mut multi, 0);
        assert_eq!(multi, [true, true, false]);
        Accordion::toggle_multi(&mut multi, 1);
        assert_eq!(multi, [true, false, false]);
        toggle_multi(&mut multi, 99);
        assert_eq!(multi, [true, false, false]);
    }

    struct SingleDisclosureHost {
        open: bool,
        toggled_at: Option<Instant>,
        disabled: bool,
        toggles: Rc<Cell<u32>>,
    }

    impl Render for SingleDisclosureHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let this = cx.entity();
            let toggles = self.toggles.clone();
            let disc = Disclosure::new("disc-main", &t, "Detalles avanzados", self.open)
                .description("Configuración de red y tiempos de espera.")
                .toggled_at(self.toggled_at)
                .disabled(self.disabled)
                .on_toggle(move |next, _, cx| {
                    toggles.set(toggles.get() + 1);
                    this.update(cx, |s, cx| {
                        s.open = next;
                        s.toggled_at = Some(motion::now());
                        cx.notify();
                    });
                })
                .child("Tiempo de espera por defecto: 30 segundos en peticiones salientes.")
                .child("Los reintentos usan espera exponencial con jitter.");
            mark(
                div()
                    .w(px(460.0))
                    .p(px(16.0))
                    .debug_selector(|| "disc-root".to_string())
                    .child(disc),
                BoxKind::Region,
                "disc-root",
                false,
            )
        }
    }

    #[gpui::test]
    fn idle_closed_and_open_and_animates_only_for_320_ms(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let toggles = Rc::new(Cell::new(0));
        let (view, vcx) = testing::open_window(cx, |_, _| SingleDisclosureHost {
            open: false,
            toggled_at: None,
            disabled: false,
            toggles: toggles.clone(),
        });
        assert_idle(vcx);

        let closed_h = f32::from(testing::bounds_of(vcx, "disc-root").unwrap().size.height);
        let header_h = f32::from(testing::bounds_of(vcx, "disc-main").unwrap().size.height);
        assert!(header_h > 30.0);

        // Open by clicking: starts 320 ms animation and requests frames while running.
        let probe = FrameProbe::start();
        testing::click_id(vcx, "disc-main");
        assert!(view.read_with(vcx, |v, _| v.open));
        assert_eq!(toggles.get(), 1);
        assert!(probe.requested() > 0);

        // Frame 1 measured natural_height; mid-flight at 160 ms the height is strictly between
        // closed and full open, and still asking for frames.
        advance(ms(160));
        let mid_probe = FrameProbe::start();
        render_frame(vcx);
        assert!(mid_probe.requested() > 0);
        let mid_open_h = f32::from(testing::bounds_of(vcx, "disc-root").unwrap().size.height);

        // Past 320 ms: settles at full open height and returns to 0 frames at rest.
        settle(vcx);
        assert_idle(vcx);
        let open_h = f32::from(testing::bounds_of(vcx, "disc-root").unwrap().size.height);
        assert!(
            mid_open_h > closed_h + 1.0 && mid_open_h < open_h - 1.0,
            "closed={closed_h}, mid={mid_open_h}, open={open_h}"
        );

        // Close by clicking: animates smoothly back down to closed_h.
        testing::click_id(vcx, "disc-main");
        assert!(!view.read_with(vcx, |v, _| v.open));
        advance(ms(160));
        render_frame(vcx);
        let mid_close_h = f32::from(testing::bounds_of(vcx, "disc-root").unwrap().size.height);
        assert!(
            mid_close_h > closed_h + 1.0 && mid_close_h < open_h - 1.0,
            "closed={closed_h}, mid_close={mid_close_h}, open={open_h}"
        );
        settle(vcx);
        assert_idle(vcx);
        let final_closed_h = f32::from(testing::bounds_of(vcx, "disc-root").unwrap().size.height);
        assert!((final_closed_h - closed_h).abs() < 1.0);

        // Open at rest from initial mount: also 0 frames at rest.
        let (_v2, vcx2) = testing::open_window(cx, |_, _| SingleDisclosureHost {
            open: true,
            toggled_at: None,
            disabled: false,
            toggles: Rc::new(Cell::new(0)),
        });
        assert_idle(vcx2);
    }

    #[gpui::test]
    fn reduced_motion_disclosure_stays_idle_on_toggle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let toggles = Rc::new(Cell::new(0));
        let (view, vcx) = testing::open_window(cx, |_, _| SingleDisclosureHost {
            open: false,
            toggled_at: None,
            disabled: false,
            toggles: toggles.clone(),
        });
        assert_idle(vcx);

        let probe = FrameProbe::start();
        testing::click_id(vcx, "disc-main");
        assert!(view.read_with(vcx, |v, _| v.open));
        probe.assert_none("reduced motion toggle must not ask for animation frames");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn keyboard_enter_and_space_toggle_and_disabled_is_inert(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let toggles = Rc::new(Cell::new(0));
        let (view, vcx) = testing::open_window(cx, |_, _| SingleDisclosureHost {
            open: false,
            toggled_at: None,
            disabled: false,
            toggles: toggles.clone(),
        });

        press(vcx, "tab enter");
        assert!(view.read_with(vcx, |v, _| v.open));
        assert_eq!(toggles.get(), 1);

        press(vcx, "space");
        assert!(!view.read_with(vcx, |v, _| v.open));
        assert_eq!(toggles.get(), 2);

        view.update(vcx, |v, cx| {
            v.disabled = true;
            cx.notify();
        });
        render_frame(vcx);
        testing::click_id(vcx, "disc-main");
        assert!(!view.read_with(vcx, |v, _| v.open));
        assert_eq!(toggles.get(), 2);
    }

    struct AccordionHost {
        mode: AccordionMode,
        single: Option<usize>,
        multi: [bool; 3],
        toggled_at: Option<Instant>,
    }

    impl Render for AccordionHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let this = cx.entity();
            let mode = self.mode;
            let open_flags = match mode {
                AccordionMode::Single => [
                    self.single == Some(0),
                    self.single == Some(1),
                    self.single == Some(2),
                ],
                AccordionMode::Multiple => self.multi,
            };
            let acc = Accordion::new("acc-test", &t)
                .mode(mode)
                .toggled_at(self.toggled_at)
                .on_toggle(move |ix, _, _, cx| {
                    this.update(cx, |s, cx| {
                        match s.mode {
                            AccordionMode::Single => {
                                s.single = Accordion::toggle_single(s.single, ix);
                            }
                            AccordionMode::Multiple => {
                                Accordion::toggle_multi(&mut s.multi, ix);
                            }
                        }
                        s.toggled_at = Some(motion::now());
                        cx.notify();
                    });
                })
                .item(
                    AccordionItem::new("Primera sección", open_flags[0])
                        .description("Resumen breve")
                        .child("Contenido de la primera sección del acordeón."),
                )
                .item(
                    AccordionItem::new("Segunda sección", open_flags[1])
                        .child("Contenido de la segunda sección del acordeón."),
                )
                .item(
                    AccordionItem::new("Tercera sección", open_flags[2])
                        .child("Contenido de la tercera sección del acordeón."),
                );
            mark(
                div().w(px(460.0)).p(px(16.0)).child(acc),
                BoxKind::Region,
                "acc-root",
                false,
            )
        }
    }

    #[gpui::test]
    fn accordion_single_and_multiple_modes_and_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = testing::open_window(cx, |_, _| AccordionHost {
            mode: AccordionMode::Single,
            single: Some(0),
            multi: [true, false, false],
            toggled_at: None,
        });
        assert_idle(vcx);

        testing::click_id(vcx, "acc-test-1");
        assert_eq!(view.read_with(vcx, |v, _| v.single), Some(1));
        settle(vcx);
        assert_idle(vcx);

        testing::click_id(vcx, "acc-test-1");
        assert_eq!(view.read_with(vcx, |v, _| v.single), None);
        settle(vcx);
        assert_idle(vcx);

        view.update(vcx, |v, cx| {
            v.mode = AccordionMode::Multiple;
            cx.notify();
        });
        render_frame(vcx);
        testing::click_id(vcx, "acc-test-2");
        assert_eq!(view.read_with(vcx, |v, _| v.multi), [true, false, true]);
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn layout_audit_passes_at_regular_and_narrow_widths(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (_view, vcx) = testing::open_window(cx, |_, _| AccordionHost {
            mode: AccordionMode::Multiple,
            single: Some(0),
            multi: [true, false, true],
            toggled_at: None,
        });

        for w in [320.0_f32, 480.0_f32] {
            let frame = measure(vcx, w, 400.0);
            assert!(frame.settled, "layout did not settle at {w}");
            let mut bad = Vec::new();
            let at = |what: &str| format!("w={w}: {what}");
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "acc-root", &["acc-root"], &mut bad);
            assert!(bad.is_empty(), "{bad:?}");
        }
    }
}
