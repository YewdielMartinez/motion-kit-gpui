//! `StepIndicator` and `Steps`: multi-step progress indicators and interactive step wizards.
//!
//! Parity with web `stepper` and `steps` (`@yewdiel21/motion-kit`):
//! - Four layouts via [`StepLayout`]: [`StepLayout::Horizontal`], [`StepLayout::Vertical`],
//!   [`StepLayout::Compact`], and [`StepLayout::Dots`].
//! - Step states via [`StepState`] (`Pending`, `Current`, `Completed`, `Error`) with automatic
//!   resolution from `current` when `StepItem::state` is `None`.
//! - Completed steps draw in [`AnimatedCheck`] (`300 ms`), connectors fill over `300 ms`
//!   (`ease::SIGNATURE`), active `Dots` capsules resize smoothly (`20 px` vs `8 px`, `250 ms`), and
//!   [`Steps`] drops the new step's content in like the web `flowIn` (`y -20 -> 0` out of a blur,
//!   [`STEP_CHANGE_DURATION`] `500 ms` `ease::FLOW`, items `50 ms` apart; `motion/flow.ts`,
//!   `steps/engine.ts:106-117`) via [`step_flow_pose_at`]. gpui cannot blur: the opacity enters on
//!   `e²`, as [`motion::enter_pose`] does. The web first flows the old items out (`flowOut`, down
//!   20 px); here only the new content is known, so the change is the entrance alone.
//! - Zero frames at rest (`assert_idle`), instant completion under [`motion::reduced_motion()`], and
//!   full keyboard support (`Tab` / `Shift+Tab` + `Enter` / `Space`) with `theme.focus_ring()`.
//!
//! ```ignore
//! use mk_ui::steps::{StepDirection, StepItem, StepLayout, Steps};
//!
//! Steps::new(
//!     "onboarding",
//!     &theme,
//!     vec![
//!         StepItem::new("Cuenta").description("Credenciales"),
//!         StepItem::new("Espacio").description("Configuración"),
//!         StepItem::new("Confirmar").description("Resumen"),
//!     ],
//!     step,
//! )
//! .layout(StepLayout::Horizontal)
//! .direction(direction)
//! .changed_at(changed_at)
//! .content(step_body)
//! .on_prev(|_, cx| { /* ... */ })
//! .on_next(|_, cx| { /* ... */ })
//! ```

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Div, ElementId, FontWeight, IntoElement, ParentElement, RenderOnce, Rgba,
    SharedString, Window, div, prelude::*, px, relative, size,
};
use mk_icons::{Icon, icon};
use mk_theme::{Radius, Theme, motion::ease, rgb};

use crate::animated_check::{ANIMATED_CHECK_DURATION, AnimatedCheck};
use crate::button::{Button, ButtonVariant};
use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::loading_button::{LoadingButton, LoadingState};
use crate::motion::{
    self, Enter, HOVER_LAYER, PRESS_LAYER, RollAlign, RollDirection, RollingText, Tween,
};

/// Duration of the dot capsule transition (`250 ms`).
pub const STEP_TRANSITION_DURATION: Duration = Duration::from_millis(250);

/// Duration of one content item's entrance on a step change: `TIMING.onboarding.step`, `500 ms`
/// (`core/timing.ts:83`, `steps/engine.ts:68`).
pub const STEP_CHANGE_DURATION: Duration = Duration::from_millis(500);

/// Delay between consecutive content items: `TIMING.flowStagger`, `50 ms` (`core/timing.ts:8`).
const STEP_CHANGE_STAGGER: Duration = Duration::from_millis(50);

/// Distance the content drops from: `flowIn`'s `y = 20` (`motion/flow.ts:61`).
const FLOW_DROP_PX: f32 = 20.0;

/// Duration of the connector bar and compact progress bar fill transition (`300 ms`).
const STEP_CONNECTOR_DURATION: Duration = Duration::from_millis(300);

const CIRCLE_SIZE_PX: f32 = 24.0;
const DOT_CURRENT_WIDTH_PX: f32 = 20.0;
const DOT_IDLE_WIDTH_PX: f32 = 8.0;
const DOT_HEIGHT_PX: f32 = 8.0;

type StepSelectFn = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;
type StepActionFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// Visual layout preset for [`StepIndicator`] and [`Steps`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StepLayout {
    /// Steps laid out in a horizontal row with connectors between indicators.
    #[default]
    Horizontal,
    /// Steps stacked vertically with vertical connectors aligned under each indicator.
    Vertical,
    /// Compact summary bar (`"Paso X / Y"`, current title, and subtle progress bar).
    Compact,
    /// Minimal row of capsules (`20 px` for current, `8 px` for the rest).
    Dots,
}

/// Visual state of an individual step in [`StepIndicator`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    /// Upcoming step not yet reached.
    Pending,
    /// Currently active step.
    Current,
    /// Completed step (`AnimatedCheck`).
    Completed,
    /// Step requiring attention (`Icon::Alert` in `error`).
    Error,
}

/// Navigation direction of the latest step change. The web step change drops the content in the
/// same way both ways, so it no longer changes the motion; it stays for callers that track it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StepDirection {
    /// Moving to a later step.
    #[default]
    Forward,
    /// Returning to an earlier step.
    Backward,
}

/// Definition of a single step in [`StepIndicator`] or [`Steps`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepItem {
    /// Primary step title.
    pub title: SharedString,
    /// Optional muted subtitle shown in [`StepLayout::Horizontal`] and [`StepLayout::Vertical`].
    pub description: Option<SharedString>,
    /// Explicit state override; when `None`, derived from `current` (`< current` -> `Completed`,
    /// `== current` -> `Current`, `> current` -> `Pending`).
    pub state: Option<StepState>,
}

impl StepItem {
    /// Creates a step item with `title`, no description, and automatic state resolution.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            description: None,
            state: None,
        }
    }

    /// Sets an optional muted description shown beneath the step title.
    #[must_use]
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Overrides the derived [`StepState`] (`None` derives state from the active `current` index).
    #[must_use]
    pub fn state(mut self, state: Option<StepState>) -> Self {
        self.state = state;
        self
    }
}

impl From<&str> for StepItem {
    fn from(title: &str) -> Self {
        Self::new(title.to_string())
    }
}

impl From<String> for StepItem {
    fn from(title: String) -> Self {
        Self::new(title)
    }
}

impl From<SharedString> for StepItem {
    fn from(title: SharedString) -> Self {
        Self::new(title)
    }
}

/// `(offset_y_px, opacity)` of content item `index` after a step change at `changed_at`, at `at`:
/// the web `flowIn` (`y -20 -> 0`, `500 ms` `ease::FLOW`, `50 ms` apart; opacity on `e²` in place
/// of the blur). `(0.0, 1.0)` without a change, once done, and under reduced motion.
///
/// ```
/// use std::time::Instant;
/// use mk_ui::steps::{STEP_CHANGE_DURATION, step_flow_pose_at};
///
/// let t0 = Instant::now();
/// assert_eq!(step_flow_pose_at(0, None, t0), (0.0, 1.0));
/// assert_eq!(step_flow_pose_at(0, Some(t0), t0 + STEP_CHANGE_DURATION), (0.0, 1.0));
/// ```
pub fn step_flow_pose_at(index: usize, changed_at: Option<Instant>, at: Instant) -> (f32, f32) {
    let Some(start) = changed_at else {
        return (0.0, 1.0);
    };
    if motion::reduced_motion() {
        return (0.0, 1.0);
    }
    let elapsed = at.saturating_duration_since(start);
    let delay = STEP_CHANGE_STAGGER * index as u32;
    if elapsed <= delay {
        return (-FLOW_DROP_PX, 0.0);
    }
    let p = ((elapsed - delay).as_secs_f32() / STEP_CHANGE_DURATION.as_secs_f32()).min(1.0);
    if p >= 1.0 {
        return (0.0, 1.0);
    }
    let e = ease::FLOW.solve(p).clamp(0.0, 1.0);
    (-FLOW_DROP_PX * (1.0 - e), e * e)
}

/// How long the step change of `items` content items lasts.
fn step_change_total(items: usize) -> Duration {
    STEP_CHANGE_STAGGER * items.saturating_sub(1) as u32 + STEP_CHANGE_DURATION
}

/// Computes eased connector fill progress in `0.0..=1.0` at `at` over `300 ms` with
/// `ease::SIGNATURE`.
///
/// Returns `1.0` when `completed` is `true` and `0.0` when `false` immediately if `changed_at` is
/// `None` or [`motion::reduced_motion()`] is active.
///
/// ```
/// use std::time::{Duration, Instant};
/// use mk_ui::steps::step_connector_progress_at;
///
/// let t0 = Instant::now();
/// assert_eq!(step_connector_progress_at(false, None, t0), 0.0);
/// assert_eq!(step_connector_progress_at(true, None, t0), 1.0);
/// assert_eq!(
///     step_connector_progress_at(true, Some(t0), t0 + Duration::from_millis(300)),
///     1.0
/// );
/// ```
pub fn step_connector_progress_at(
    completed: bool,
    changed_at: Option<Instant>,
    at: Instant,
) -> f32 {
    if motion::reduced_motion() {
        return if completed { 1.0 } else { 0.0 };
    }
    let Some(start) = changed_at else {
        return if completed { 1.0 } else { 0.0 };
    };
    let linear = motion::progress(start, STEP_CONNECTOR_DURATION, at);
    let eased = ease::SIGNATURE.solve(linear).clamp(0.0, 1.0);
    if completed { eased } else { 1.0 - eased }
}

fn resolve_step_state(item: &StepItem, index: usize, current: usize) -> StepState {
    if let Some(state) = item.state {
        return state;
    }
    if index < current {
        StepState::Completed
    } else if index == current {
        StepState::Current
    } else {
        StepState::Pending
    }
}

#[derive(Clone, Copy, Debug)]
struct StepAnimEntry {
    last_state: StepState,
    state_changed_at: Option<Instant>,
    last_connector_completed: bool,
    connector_changed_at: Option<Instant>,
}

#[derive(Clone, Default)]
struct StepIndicatorAnimState {
    entries: Vec<StepAnimEntry>,
    dot_widths: Vec<Tween<f32>>,
    compact_progress: Option<Tween<f32>>,
    compact_roll: Option<(usize, RollingText)>,
}

struct ResolvedIndicatorAnim {
    state_changed_at: Vec<Option<Instant>>,
    connector_changed_at: Vec<Option<Instant>>,
    dot_widths: Vec<f32>,
    compact_ratio: f32,
    compact_roll: Option<gpui::AnyElement>,
}

fn step_counter_div(
    slot: &mut Option<(usize, RollingText)>,
    len: usize,
    safe_current: usize,
    separator: &str,
    snap: bool,
    style: (mk_theme::Typography, gpui::Rgba),
    window: &mut Window,
) -> gpui::AnyElement {
    let (ty, color) = style;
    let base = div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .whitespace_nowrap()
        .font_family(ty.ui_family)
        .text_size(px(ty.ui_size_sm))
        .line_height(px(18.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color);

    if len == 0 {
        return base.child(format!("Paso 0{separator}0")).into_any_element();
    }

    let step_num = safe_current + 1;
    let text = step_num.to_string();
    let (prev, existing) = match slot.take() {
        Some((p, r)) => (Some(p), r),
        None => (None, RollingText::new(&text)),
    };
    let mut roll = existing
        .font_family(ty.ui_family)
        .text_size(px(ty.ui_size_sm))
        .line_height(px(18.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .align(RollAlign::Right);
    match prev {
        None => roll.jump_to(&text),
        Some(p) if p != step_num => {
            if snap || motion::reduced_motion() {
                roll.jump_to(&text);
            } else {
                let dir = if step_num >= p {
                    RollDirection::Up
                } else {
                    RollDirection::Down
                };
                roll.set_with(&text, dir);
            }
        }
        Some(_) => {}
    }
    let roll_el = roll.element(window);
    *slot = Some((step_num, roll));

    base.child("Paso ")
        .child(roll_el)
        .child(format!("{separator}{len}"))
        .into_any_element()
}

/// Multi-step progress indicator supporting [`StepLayout::Horizontal`],
/// [`StepLayout::Vertical`], [`StepLayout::Compact`], and [`StepLayout::Dots`].
///
/// ```ignore
/// StepIndicator::new("checkout-steps", &theme, items, current)
///     .layout(StepLayout::Horizontal)
///     .changed_at(changed_at)
///     .clickable(true)
///     .on_select(|ix, _, cx| { /* ... */ })
/// ```
#[derive(IntoElement)]
pub struct StepIndicator {
    id: ElementId,
    theme: Theme,
    items: Vec<StepItem>,
    current: usize,
    layout: StepLayout,
    changed_at: Option<Instant>,
    changed_at_set: bool,
    clickable: bool,
    focusable: bool,
    on_select: Option<StepSelectFn>,
}

impl StepIndicator {
    /// Creates a [`StepIndicator`] for `items` highlighting `current` (clamped when non-empty).
    pub fn new(
        id: impl Into<ElementId>,
        theme: &Theme,
        items: Vec<StepItem>,
        current: usize,
    ) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            items,
            current,
            layout: StepLayout::default(),
            changed_at: None,
            changed_at_set: false,
            clickable: false,
            focusable: true,
            on_select: None,
        }
    }

    /// Sets the visual [`StepLayout`] (default [`StepLayout::Horizontal`]).
    #[must_use]
    pub fn layout(mut self, layout: StepLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Timestamp (`motion::now()`) of the latest step/state transition (`None` settles at once).
    #[must_use]
    pub fn changed_at(mut self, changed_at: Option<Instant>) -> Self {
        self.changed_at = changed_at;
        self.changed_at_set = true;
        self
    }

    /// Makes individual step targets clickable and keyboard-focusable (`Enter` / `Space`).
    #[must_use]
    pub fn clickable(mut self, clickable: bool) -> Self {
        self.clickable = clickable;
        self
    }

    /// Enables keyboard focus stops and rings when [`clickable`](Self::clickable) is `true`.
    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Callback invoked with the clicked/activated step index when [`clickable`](Self::clickable)
    /// is `true`.
    #[must_use]
    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    fn render_circle(
        &self,
        index: usize,
        state: StepState,
        check_started: Option<Instant>,
    ) -> AnyElement {
        let c = self.theme.colors;
        let roles = self.theme.mk_roles();
        let base = div()
            .flex_none()
            .size(px(CIRCLE_SIZE_PX))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center();

        match state {
            StepState::Completed => base
                .bg(c.accent)
                .child(
                    AnimatedCheck::new(c.on_accent.into())
                        .size(px(14.0))
                        .stroke_width(px(2.0))
                        .animate_from(check_started),
                )
                .into_any_element(),
            StepState::Current => {
                let badge = div()
                    .size_full()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(self.theme.selected_fill())
                    .border_2()
                    .border_color(self.theme.focus_ring())
                    .child(
                        div()
                            .whitespace_nowrap()
                            .font_family(self.theme.typography.ui_family)
                            .text_size(px(self.theme.typography.ui_size_sm))
                            .line_height(px(16.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(self.theme.on_selected())
                            .child((index + 1).to_string()),
                    );
                div()
                    .flex_none()
                    .size(px(CIRCLE_SIZE_PX))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(motion::enter_sized(
                        badge,
                        Enter::Pop,
                        size(px(CIRCLE_SIZE_PX), px(CIRCLE_SIZE_PX)),
                        0,
                        check_started,
                    ))
                    .into_any_element()
            }
            StepState::Pending => base
                .bg(c.surface_3)
                .child(
                    div()
                        .whitespace_nowrap()
                        .font_family(self.theme.typography.ui_family)
                        .text_size(px(self.theme.typography.ui_size_sm))
                        .line_height(px(16.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.muted)
                        .child((index + 1).to_string()),
                )
                .into_any_element(),
            StepState::Error => base
                .bg(c.error)
                .child(icon(Icon::Alert, 14.0, rgb(roles.on_error)))
                .into_any_element(),
        }
    }

    fn wrap_step_target(
        &self,
        el: Div,
        step_id: ElementId,
        index: usize,
        radius: f32,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let id_str = step_id.to_string();
        if !self.clickable {
            return el.id(step_id).into_any_element();
        }
        let c = self.theme.colors;
        let hover_bg = Rgba {
            a: HOVER_LAYER,
            ..c.text
        };
        let press_bg = Rgba {
            a: PRESS_LAYER,
            ..c.text
        };
        let focus = self.focusable.then(|| focus::handle(window, cx, &step_id));
        let mut target = el
            .id(step_id.clone())
            .occlude()
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .active(move |s| s.bg(press_bg));

        if let Some(on_select) = self.on_select.clone() {
            target = target.on_click(move |_, window, cx| {
                on_select(index, window, cx);
            });
        }
        let target = mark(target, BoxKind::Widget, id_str, false);
        focus::wire(target, focus, &step_id, radius, self.theme.focus_ring()).into_any_element()
    }
}

impl RenderOnce for StepIndicator {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let at = motion::now();
        let len = self.items.len();
        let safe_current = if len == 0 {
            0
        } else {
            self.current.min(len - 1)
        };
        let id_str = self.id.to_string();

        let states: Vec<StepState> = self
            .items
            .iter()
            .enumerate()
            .map(|(ix, item)| resolve_step_state(item, ix, safe_current))
            .collect();
        let connector_completed: Vec<bool> =
            states.iter().map(|s| *s == StepState::Completed).collect();
        let target_compact_ratio = if len == 0 {
            0.0
        } else {
            (safe_current + 1) as f32 / len as f32
        };

        let anim_id = ElementId::NamedChild(
            Box::new(self.id.clone()),
            SharedString::new_static("steps-anim"),
        );
        let anim_entity =
            window.use_keyed_state(anim_id, cx, |_, _| StepIndicatorAnimState::default());

        let resolved = anim_entity.update(cx, |st, _| {
            let explicit_snap = self.changed_at_set && self.changed_at.is_none();

            if st.entries.len() != len {
                st.entries = (0..len)
                    .map(|ix| {
                        let initial_state_ts =
                            if self.changed_at_set && states[ix] == StepState::Completed {
                                self.changed_at
                            } else {
                                None
                            };
                        let initial_conn_ts = if self.changed_at_set && connector_completed[ix] {
                            self.changed_at
                        } else {
                            None
                        };
                        StepAnimEntry {
                            last_state: states[ix],
                            state_changed_at: initial_state_ts,
                            last_connector_completed: connector_completed[ix],
                            connector_changed_at: initial_conn_ts,
                        }
                    })
                    .collect();
            } else {
                for (ix, entry) in st.entries.iter_mut().enumerate() {
                    if entry.last_state != states[ix] {
                        entry.last_state = states[ix];
                        entry.state_changed_at = if self.changed_at_set {
                            self.changed_at
                        } else {
                            Some(at)
                        };
                    } else if let Some(started) = entry.state_changed_at
                        && (motion::reduced_motion()
                            || at.saturating_duration_since(started) >= ANIMATED_CHECK_DURATION)
                    {
                        entry.state_changed_at = None;
                    }

                    if entry.last_connector_completed != connector_completed[ix] {
                        entry.last_connector_completed = connector_completed[ix];
                        entry.connector_changed_at = if self.changed_at_set {
                            self.changed_at
                        } else {
                            Some(at)
                        };
                    } else if let Some(started) = entry.connector_changed_at
                        && (motion::reduced_motion()
                            || at.saturating_duration_since(started) >= STEP_CONNECTOR_DURATION)
                    {
                        entry.connector_changed_at = None;
                    }
                }
            }

            if st.dot_widths.len() != len {
                st.dot_widths = (0..len)
                    .map(|ix| {
                        let w = if ix == safe_current {
                            DOT_CURRENT_WIDTH_PX
                        } else {
                            DOT_IDLE_WIDTH_PX
                        };
                        Tween::new(w)
                    })
                    .collect();
            } else {
                for (ix, tween) in st.dot_widths.iter_mut().enumerate() {
                    let target_w = if ix == safe_current {
                        DOT_CURRENT_WIDTH_PX
                    } else {
                        DOT_IDLE_WIDTH_PX
                    };
                    if explicit_snap {
                        tween.set(target_w);
                    } else {
                        let start_at = if self.changed_at_set {
                            self.changed_at.unwrap_or(at)
                        } else {
                            at
                        };
                        tween.to_at(
                            target_w,
                            STEP_TRANSITION_DURATION,
                            ease::SIGNATURE,
                            start_at,
                        );
                    }
                }
            }

            let compact_tween = st
                .compact_progress
                .get_or_insert_with(|| Tween::new(target_compact_ratio));
            if explicit_snap {
                compact_tween.set(target_compact_ratio);
            } else {
                let start_at = if self.changed_at_set {
                    self.changed_at.unwrap_or(at)
                } else {
                    at
                };
                compact_tween.to_at(
                    target_compact_ratio,
                    STEP_CONNECTOR_DURATION,
                    ease::SIGNATURE,
                    start_at,
                );
            }

            let dot_widths = if self.layout == StepLayout::Dots {
                st.dot_widths
                    .iter()
                    .map(|tw| {
                        tw.tick(window)
                            .clamp(DOT_IDLE_WIDTH_PX, DOT_CURRENT_WIDTH_PX)
                    })
                    .collect()
            } else {
                Vec::new()
            };

            let compact_ratio = if self.layout == StepLayout::Compact {
                compact_tween.tick(window).clamp(0.0, 1.0)
            } else {
                target_compact_ratio
            };

            let compact_roll = if self.layout == StepLayout::Compact {
                Some(step_counter_div(
                    &mut st.compact_roll,
                    len,
                    safe_current,
                    " / ",
                    explicit_snap,
                    (self.theme.typography, self.theme.colors.muted),
                    window,
                ))
            } else {
                None
            };

            ResolvedIndicatorAnim {
                state_changed_at: st.entries.iter().map(|e| e.state_changed_at).collect(),
                connector_changed_at: st.entries.iter().map(|e| e.connector_changed_at).collect(),
                dot_widths,
                compact_ratio,
                compact_roll,
            }
        });

        match self.layout {
            StepLayout::Horizontal => {
                if len == 0 {
                    return div().into_any_element();
                }
                let mut needs_connector_frame = false;
                let mut row = div().w_full().flex().flex_row().items_start().gap(px(6.0));
                for (ix, item) in self.items.iter().enumerate() {
                    let state = states[ix];
                    let is_last = ix + 1 >= len;
                    let step_id =
                        ElementId::from(SharedString::from(format!("{id_str}-step-{ix}")));
                    let circle = self.render_circle(ix, state, resolved.state_changed_at[ix]);

                    let title_color = match state {
                        StepState::Error => c.error,
                        StepState::Current | StepState::Completed => c.text,
                        StepState::Pending => c.muted,
                    };
                    let title_weight = if state == StepState::Current {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    };

                    let copy = div()
                        .w_full()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .w_full()
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .font_family(ty.ui_family)
                                .text_size(px(ty.ui_size_md))
                                .line_height(px(18.0))
                                .font_weight(title_weight)
                                .text_color(title_color)
                                .child(item.title.clone()),
                        )
                        .when_some(item.description.clone(), |d, desc| {
                            d.child(
                                div()
                                    .w_full()
                                    .min_w(px(0.0))
                                    .font_family(ty.ui_family)
                                    .text_size(px(ty.ui_size_xs))
                                    .line_height(px(16.0))
                                    .text_color(c.muted)
                                    .child(desc),
                            )
                        });

                    let step_box = div()
                        .flex_shrink()
                        .min_w(px(0.0))
                        .p(px(4.0))
                        .rounded(px(Radius::CONTROL))
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(6.0))
                        .child(circle)
                        .child(copy);

                    let step_target =
                        self.wrap_step_target(step_box, step_id, ix, Radius::CONTROL, window, cx);
                    row = row.child(step_target);

                    if !is_last {
                        let conn_ts = resolved.connector_changed_at[ix];
                        let p = step_connector_progress_at(connector_completed[ix], conn_ts, at);
                        if !motion::reduced_motion()
                            && let Some(start) = conn_ts
                            && at.saturating_duration_since(start) < STEP_CONNECTOR_DURATION
                        {
                            needs_connector_frame = true;
                        }
                        let connector = div().flex_1().min_w(px(12.0)).pt(px(15.0)).child(
                            div()
                                .w_full()
                                .h(px(2.0))
                                .rounded_full()
                                .bg(c.surface_3)
                                .overflow_hidden()
                                .child(div().h_full().w(relative(p)).rounded_full().bg(c.accent)),
                        );
                        row = row.child(connector);
                    }
                }
                if needs_connector_frame {
                    motion::request_frame(window);
                }
                row.into_any_element()
            }
            StepLayout::Vertical => {
                if len == 0 {
                    return div().into_any_element();
                }
                let mut needs_connector_frame = false;
                let mut col = div().w_full().flex().flex_col();
                for (ix, item) in self.items.iter().enumerate() {
                    let state = states[ix];
                    let is_last = ix + 1 >= len;
                    let step_id =
                        ElementId::from(SharedString::from(format!("{id_str}-step-{ix}")));
                    let circle = self.render_circle(ix, state, resolved.state_changed_at[ix]);

                    let title_color = match state {
                        StepState::Error => c.error,
                        StepState::Current | StepState::Completed => c.text,
                        StepState::Pending => c.muted,
                    };
                    let title_weight = if state == StepState::Current {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    };

                    let copy = div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .w_full()
                                .min_w(px(0.0))
                                .font_family(ty.ui_family)
                                .text_size(px(ty.ui_size_md))
                                .line_height(px(18.0))
                                .font_weight(title_weight)
                                .text_color(title_color)
                                .child(item.title.clone()),
                        )
                        .when_some(item.description.clone(), |d, desc| {
                            d.child(
                                div()
                                    .w_full()
                                    .min_w(px(0.0))
                                    .font_family(ty.ui_family)
                                    .text_size(px(ty.ui_size_xs))
                                    .line_height(px(16.0))
                                    .text_color(c.muted)
                                    .child(desc),
                            )
                        });

                    let row_box = div()
                        .w_full()
                        .px(px(6.0))
                        .py(px(4.0))
                        .rounded(px(Radius::CONTROL))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .child(circle)
                        .child(copy);

                    let row_target =
                        self.wrap_step_target(row_box, step_id, ix, Radius::CONTROL, window, cx);
                    col = col.child(row_target);

                    if !is_last {
                        let conn_ts = resolved.connector_changed_at[ix];
                        let p = step_connector_progress_at(connector_completed[ix], conn_ts, at);
                        if !motion::reduced_motion()
                            && let Some(start) = conn_ts
                            && at.saturating_duration_since(start) < STEP_CONNECTOR_DURATION
                        {
                            needs_connector_frame = true;
                        }
                        // 6 px row padding + 12 px half-circle - 1 px half-bar = 17 px.
                        let connector = div().w_full().pl(px(17.0)).py(px(2.0)).child(
                            div()
                                .w(px(2.0))
                                .h(px(18.0))
                                .rounded_full()
                                .bg(c.surface_3)
                                .overflow_hidden()
                                .child(div().w_full().h(relative(p)).rounded_full().bg(c.accent)),
                        );
                        col = col.child(connector);
                    }
                }
                if needs_connector_frame {
                    motion::request_frame(window);
                }
                col.into_any_element()
            }
            StepLayout::Compact => {
                let counter_el = resolved
                    .compact_roll
                    .unwrap_or_else(|| div().into_any_element());
                let current_title: SharedString = if len == 0 {
                    SharedString::new_static("")
                } else {
                    self.items[safe_current].title.clone()
                };
                let current_state = states.get(safe_current).copied();
                let bar_color = if current_state == Some(StepState::Error) {
                    c.error
                } else {
                    c.accent
                };

                let header = div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(counter_el)
                    .when(!current_title.is_empty(), |d| {
                        d.child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .font_family(ty.ui_family)
                                .text_size(px(ty.ui_size_md))
                                .line_height(px(18.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if current_state == Some(StepState::Error) {
                                    c.error
                                } else {
                                    c.text
                                })
                                .child(current_title),
                        )
                    });

                let bar: AnyElement = if self.clickable && len > 0 {
                    let mut segs = div().w_full().flex().flex_row().items_center().gap(px(4.0));
                    for (ix, &state) in states.iter().enumerate() {
                        let step_id =
                            ElementId::from(SharedString::from(format!("{id_str}-step-{ix}")));
                        let seg_color = match state {
                            StepState::Error => c.error,
                            StepState::Current | StepState::Completed => c.accent,
                            StepState::Pending => c.surface_3,
                        };
                        let pill = div()
                            .flex_1()
                            .min_w(px(12.0))
                            .py(px(6.0))
                            .rounded_full()
                            .child(div().w_full().h(px(4.0)).rounded_full().bg(seg_color));
                        let target =
                            self.wrap_step_target(pill, step_id, ix, Radius::FULL, window, cx);
                        segs = segs.child(target);
                    }
                    segs.into_any_element()
                } else {
                    div()
                        .w_full()
                        .h(px(4.0))
                        .rounded_full()
                        .bg(c.surface_3)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(relative(resolved.compact_ratio))
                                .rounded_full()
                                .bg(bar_color),
                        )
                        .into_any_element()
                };

                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(header)
                    .child(bar)
                    .into_any_element()
            }
            StepLayout::Dots => {
                if len == 0 {
                    return div().into_any_element();
                }
                let mut row = div().flex().flex_row().items_center().gap(px(4.0));
                for (ix, (&state, dot_w)) in states
                    .iter()
                    .zip(resolved.dot_widths.iter().copied())
                    .enumerate()
                {
                    let dot_color = match state {
                        StepState::Error => c.error,
                        StepState::Current => c.accent,
                        StepState::Completed => self.theme.selected_fill(),
                        StepState::Pending => c.surface_3,
                    };
                    let dot_pill = div()
                        .w(px(dot_w))
                        .h(px(DOT_HEIGHT_PX))
                        .rounded_full()
                        .bg(dot_color);

                    if self.clickable {
                        let step_id =
                            ElementId::from(SharedString::from(format!("{id_str}-step-{ix}")));
                        let hit = div()
                            .flex_none()
                            .px(px(4.0))
                            .py(px(6.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(dot_pill);
                        let target =
                            self.wrap_step_target(hit, step_id, ix, Radius::FULL, window, cx);
                        row = row.child(target);
                    } else {
                        row = row.child(dot_pill);
                    }
                }
                row.into_any_element()
            }
        }
    }
}

#[derive(Clone, Default)]
struct StepsSlideState {
    last_current: Option<usize>,
    auto_changed_at: Option<Instant>,
    counter_roll: Option<(usize, RollingText)>,
}

/// Complete step-by-step wizard combining [`StepIndicator`], a content slot that flows in on each
/// step change,
/// and a bottom navigation bar (`"Paso X de Y"`, `"Anterior"`, `"Siguiente"` / `"Finalizar"`).
///
/// ```ignore
/// Steps::new("setup-wizard", &theme, items, step)
///     .direction(direction)
///     .changed_at(changed_at)
///     .busy(saving)
///     .content(panel)
///     .on_prev(|_, cx| { /* ... */ })
///     .on_next(|_, cx| { /* ... */ })
/// ```
#[derive(IntoElement)]
pub struct Steps {
    id: ElementId,
    theme: Theme,
    items: Vec<StepItem>,
    current: usize,
    layout: StepLayout,
    changed_at: Option<Instant>,
    changed_at_set: bool,
    content: Vec<AnyElement>,
    busy: bool,
    clickable_steps: bool,
    prev_label: SharedString,
    next_label: SharedString,
    finish_label: SharedString,
    prev_id: Option<SharedString>,
    next_id: Option<SharedString>,
    focusable: bool,
    on_select: Option<StepSelectFn>,
    on_prev: Option<StepActionFn>,
    on_next: Option<StepActionFn>,
}

impl Steps {
    /// Creates a [`Steps`] wizard for `items` at `current` (defaults: [`StepLayout::Horizontal`],
    /// [`StepDirection::Forward`], labels `"Anterior"` / `"Siguiente"` / `"Finalizar"`).
    pub fn new(
        id: impl Into<ElementId>,
        theme: &Theme,
        items: Vec<StepItem>,
        current: usize,
    ) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            items,
            current,
            layout: StepLayout::default(),
            changed_at: None,
            changed_at_set: false,
            content: Vec::new(),
            busy: false,
            clickable_steps: false,
            prev_label: SharedString::new_static("Anterior"),
            next_label: SharedString::new_static("Siguiente"),
            finish_label: SharedString::new_static("Finalizar"),
            prev_id: None,
            next_id: None,
            focusable: true,
            on_select: None,
            on_prev: None,
            on_next: None,
        }
    }

    /// Sets the indicator [`StepLayout`] (default [`StepLayout::Horizontal`]).
    #[must_use]
    pub fn layout(mut self, layout: StepLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Records the [`StepDirection`] of the latest change (it does not change the motion: the web
    /// step change drops the content in the same way both ways).
    #[must_use]
    pub fn direction(self, _direction: StepDirection) -> Self {
        self
    }

    /// Timestamp (`motion::now()`) of the latest step transition (`None` settles at once).
    #[must_use]
    pub fn changed_at(mut self, changed_at: Option<Instant>) -> Self {
        self.changed_at = changed_at;
        self.changed_at_set = true;
        self
    }

    /// Active step content as one block; it flows in on a step change ([`step_flow_pose_at`]).
    #[must_use]
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = vec![content.into_any_element()];
        self
    }

    /// Active step content as separate items (the web `[data-mk-flow-item]`s): each flows in
    /// `50 ms` after the previous one on a step change.
    #[must_use]
    pub fn content_items(mut self, items: impl IntoIterator<Item = impl IntoElement>) -> Self {
        self.content = items
            .into_iter()
            .map(IntoElement::into_any_element)
            .collect();
        self
    }

    /// When `true`, displays a [`Spinner`](crate::list::Spinner) inside the next/finish button and
    /// blocks step selection, retreat, and advance.
    #[must_use]
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// Allows clicking or keyboard-activating steps inside the header [`StepIndicator`].
    #[must_use]
    pub fn clickable_steps(mut self, clickable: bool) -> Self {
        self.clickable_steps = clickable;
        self
    }

    /// Label for the back button (default `"Anterior"`).
    #[must_use]
    pub fn prev_label(mut self, label: impl Into<SharedString>) -> Self {
        self.prev_label = label.into();
        self
    }

    /// Label for the advance button on non-final steps (default `"Siguiente"`).
    #[must_use]
    pub fn next_label(mut self, label: impl Into<SharedString>) -> Self {
        self.next_label = label.into();
        self
    }

    /// Label for the advance button on the final step (default `"Finalizar"`).
    #[must_use]
    pub fn finish_label(mut self, label: impl Into<SharedString>) -> Self {
        self.finish_label = label.into();
        self
    }

    /// Explicit element id for the previous button (defaults to `<id>-prev`).
    #[must_use]
    pub fn prev_id(mut self, id: impl Into<SharedString>) -> Self {
        self.prev_id = Some(id.into());
        self
    }

    /// Explicit element id for the next/finish button (defaults to `<id>-next`).
    #[must_use]
    pub fn next_id(mut self, id: impl Into<SharedString>) -> Self {
        self.next_id = Some(id.into());
        self
    }

    /// Enables keyboard focus stops and rings on buttons and clickable steps (default `true`).
    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Callback invoked when a clickable step in the header indicator is activated.
    #[must_use]
    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// Callback invoked when the previous button is clicked or activated with `Enter` / `Space`.
    #[must_use]
    pub fn on_prev(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_prev = Some(Rc::new(f));
        self
    }

    /// Callback invoked when the next/finish button is clicked or activated with `Enter` / `Space`.
    #[must_use]
    pub fn on_next(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_next = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Steps {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let at = motion::now();
        let len = self.items.len();
        let safe_current = if len == 0 {
            0
        } else {
            self.current.min(len - 1)
        };
        let is_last = len == 0 || safe_current + 1 >= len;
        let id_str = self.id.to_string();
        let content_len = self.content.len();

        let slide_state_id = ElementId::NamedChild(
            Box::new(self.id.clone()),
            SharedString::new_static("steps-slide"),
        );
        let slide_entity =
            window.use_keyed_state(slide_state_id, cx, |_, _| StepsSlideState::default());

        let (effective_changed_at, counter_roll_el) = slide_entity.update(cx, |st, _| {
            let explicit_snap = self.changed_at_set && self.changed_at.is_none();
            let changed_at = if self.changed_at_set {
                st.last_current = Some(safe_current);
                st.auto_changed_at = None;
                self.changed_at
            } else {
                match st.last_current {
                    None => {
                        st.last_current = Some(safe_current);
                        st.auto_changed_at = None;
                    }
                    Some(prev) if prev != safe_current => {
                        st.last_current = Some(safe_current);
                        st.auto_changed_at = Some(at);
                    }
                    Some(_) => {
                        if let Some(started) = st.auto_changed_at
                            && (motion::reduced_motion()
                                || at.saturating_duration_since(started)
                                    >= step_change_total(content_len).max(STEP_TRANSITION_DURATION))
                        {
                            st.auto_changed_at = None;
                        }
                    }
                }
                st.auto_changed_at
            };
            let roll_el = step_counter_div(
                &mut st.counter_roll,
                len,
                safe_current,
                " de ",
                explicit_snap,
                (ty, c.muted),
                window,
            );
            (changed_at, roll_el)
        });

        let mut indicator = StepIndicator::new(
            ElementId::NamedChild(
                Box::new(self.id.clone()),
                SharedString::new_static("indicator"),
            ),
            &self.theme,
            self.items,
            safe_current,
        )
        .layout(self.layout)
        .changed_at(effective_changed_at)
        .clickable(self.clickable_steps && !self.busy)
        .focusable(self.focusable);

        if !self.busy
            && let Some(on_select) = self.on_select
        {
            indicator = indicator.on_select(move |ix, w, cx| on_select(ix, w, cx));
        }

        let content_el = (!self.content.is_empty()).then(|| {
            let flowing = !motion::reduced_motion()
                && effective_changed_at.is_some_and(|s| {
                    at.saturating_duration_since(s) < step_change_total(content_len)
                });
            if flowing {
                motion::request_frame(window);
            }
            div()
                .w_full()
                .flex()
                .flex_col()
                .children(self.content.into_iter().enumerate().map(|(ix, item)| {
                    let (offset_y, opacity) = step_flow_pose_at(ix, effective_changed_at, at);
                    div()
                        .relative()
                        .top(px(offset_y))
                        .opacity(opacity)
                        .w_full()
                        .child(item)
                }))
        });

        let counter_el = counter_roll_el;

        let prev_id = self
            .prev_id
            .unwrap_or_else(|| SharedString::from(format!("{id_str}-prev")));
        let next_id = self
            .next_id
            .unwrap_or_else(|| SharedString::from(format!("{id_str}-next")));

        let prev_disabled = self.busy || safe_current == 0 || len == 0;
        let mut prev_btn = Button::outlined(prev_id, &self.theme, self.prev_label)
            .disabled(prev_disabled)
            .focusable(self.focusable);
        if !prev_disabled && let Some(on_prev) = self.on_prev {
            prev_btn = prev_btn.on_click(move |_, w, cx| on_prev(w, cx));
        }

        let next_text = if is_last {
            self.finish_label
        } else {
            self.next_label
        };
        let mut next_btn = LoadingButton::new(next_id, &self.theme, next_text.clone())
            .variant(ButtonVariant::Primary)
            .loading_label(next_text)
            .state(if self.busy {
                LoadingState::Loading
            } else {
                LoadingState::Idle
            })
            .state_changed_at(effective_changed_at)
            .disabled(len == 0)
            .focusable(self.focusable);
        if !self.busy
            && len > 0
            && let Some(on_next) = self.on_next
        {
            next_btn = next_btn.on_click(move |_, w, cx| on_next(w, cx));
        }

        let footer = div()
            .w_full()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(counter_el)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(prev_btn)
                    .child(next_btn),
            );

        div()
            .id(self.id)
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(indicator)
            .children(content_el)
            .child(footer)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gpui::{Context, Render, TestAppContext, div, px};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{self, press};

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    fn sample_items() -> Vec<StepItem> {
        vec![
            StepItem::new("Cuenta").description("Datos de acceso"),
            StepItem::new("Espacio").description("Nombre y región"),
            StepItem::new("Confirmar").description("Revisión final"),
        ]
    }

    #[test]
    fn step_flow_pose_drops_items_20px_in_500ms_flow_50ms_apart() {
        let _r = reduced_motion_override(false);
        let t0 = motion::now();

        assert_eq!(step_flow_pose_at(0, None, t0), (0.0, 1.0));
        assert_eq!(step_flow_pose_at(0, Some(t0), t0), (-20.0, 0.0));
        // The second item waits its 50 ms turn (`TIMING.flowStagger`).
        assert_eq!(step_flow_pose_at(1, Some(t0), t0 + ms(50)), (-20.0, 0.0));

        let (y_mid, op_mid) = step_flow_pose_at(0, Some(t0), t0 + ms(250));
        let e = ease::FLOW.solve(0.5);
        assert!((y_mid + 20.0 * (1.0 - e)).abs() < 1e-4, "y_mid={y_mid}");
        assert!((op_mid - e * e).abs() < 1e-4, "op_mid={op_mid}");

        assert_eq!(
            step_flow_pose_at(0, Some(t0), t0 + STEP_CHANGE_DURATION),
            (0.0, 1.0)
        );
        assert_eq!(step_flow_pose_at(1, Some(t0), t0 + ms(550)), (0.0, 1.0));
        assert_eq!(step_change_total(3), ms(600));
        assert_eq!(STEP_CHANGE_DURATION, ms(500));
    }

    #[test]
    fn step_connector_progress_at_interpolates_over_300ms() {
        let _r = reduced_motion_override(false);
        let t0 = motion::now();

        assert_eq!(step_connector_progress_at(false, None, t0), 0.0);
        assert_eq!(step_connector_progress_at(true, None, t0), 1.0);

        assert_eq!(step_connector_progress_at(true, Some(t0), t0), 0.0);
        let mid_on = step_connector_progress_at(true, Some(t0), t0 + ms(150));
        assert!(mid_on > 0.5 && mid_on < 1.0, "mid_on={mid_on}");
        assert_eq!(
            step_connector_progress_at(true, Some(t0), t0 + ms(300)),
            1.0
        );

        assert_eq!(step_connector_progress_at(false, Some(t0), t0), 1.0);
        let mid_off = step_connector_progress_at(false, Some(t0), t0 + ms(150));
        assert!(mid_off > 0.0 && mid_off < 0.5, "mid_off={mid_off}");
        assert_eq!(
            step_connector_progress_at(false, Some(t0), t0 + ms(300)),
            0.0
        );
    }

    #[test]
    fn reduced_motion_snaps_slide_and_connector_immediately() {
        let _r = reduced_motion_override(true);
        let t0 = motion::now();

        assert_eq!(step_flow_pose_at(0, Some(t0), t0), (0.0, 1.0));
        assert_eq!(step_flow_pose_at(3, Some(t0), t0), (0.0, 1.0));
        assert_eq!(step_connector_progress_at(true, Some(t0), t0), 1.0);
        assert_eq!(step_connector_progress_at(false, Some(t0), t0), 0.0);
    }

    struct IndicatorHost {
        layout: StepLayout,
        current: usize,
        changed_at: Option<Instant>,
        clickable: bool,
        with_error: bool,
        selected_count: Rc<Cell<u32>>,
    }

    impl Render for IndicatorHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let this = cx.entity();
            let selected_count = self.selected_count.clone();
            let mut items = sample_items();
            if self.with_error {
                items[1] = items[1].clone().state(Some(StepState::Error));
            }
            let indicator = StepIndicator::new("ind-test", &t, items, self.current)
                .layout(self.layout)
                .changed_at(self.changed_at)
                .clickable(self.clickable)
                .on_select(move |ix, _, cx| {
                    selected_count.set(selected_count.get() + 1);
                    this.update(cx, |s, cx| {
                        s.current = ix;
                        s.changed_at = Some(motion::now());
                        cx.notify();
                    });
                });
            mark(
                div().w_full().max_w(px(520.0)).p(px(16.0)).child(indicator),
                BoxKind::Region,
                "ind-root",
                false,
            )
        }
    }

    #[gpui::test]
    fn step_indicator_renders_all_four_layouts_and_is_idle_at_rest(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        for layout in [
            StepLayout::Horizontal,
            StepLayout::Vertical,
            StepLayout::Compact,
            StepLayout::Dots,
        ] {
            let (view, vcx) = testing::open_window(cx, |_, _| IndicatorHost {
                layout,
                current: 1,
                changed_at: None,
                clickable: true,
                with_error: false,
                selected_count: Rc::new(Cell::new(0)),
            });
            assert_idle(vcx);

            // Click step 2 -> starts transition, settles back to 0 frames.
            let probe = FrameProbe::start();
            testing::click_id(vcx, "ind-test-step-2");
            assert_eq!(view.read_with(vcx, |v, _| v.current), 2);
            assert!(
                probe.requested() > 0,
                "layout {layout:?} should animate on step change"
            );
            settle(vcx);
            assert_idle(vcx);
        }

        // Explicit StepState::Error renders cleanly with 0 idle frames.
        let (_err_view, err_vcx) = testing::open_window(cx, |_, _| IndicatorHost {
            layout: StepLayout::Vertical,
            current: 1,
            changed_at: None,
            clickable: false,
            with_error: true,
            selected_count: Rc::new(Cell::new(0)),
        });
        assert_idle(err_vcx);
    }

    #[gpui::test]
    fn step_indicator_keyboard_navigation_and_non_clickable_mode(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let hits = Rc::new(Cell::new(0));
        let (view, vcx) = testing::open_window(cx, |_, _| IndicatorHost {
            layout: StepLayout::Dots,
            current: 0,
            changed_at: None,
            clickable: true,
            with_error: false,
            selected_count: hits.clone(),
        });
        assert_idle(vcx);

        // Tab to step 0, Tab to step 1, Space activates step 1.
        press(vcx, "tab tab space");
        assert_eq!(view.read_with(vcx, |v, _| v.current), 1);
        assert_eq!(hits.get(), 1);
        assert_idle(vcx);

        // Enter on next step (step 2).
        press(vcx, "tab enter");
        assert_eq!(view.read_with(vcx, |v, _| v.current), 2);
        assert_eq!(hits.get(), 2);

        // Non-clickable mode drops focus/click targets cleanly.
        view.update(vcx, |v, cx| {
            v.clickable = false;
            cx.notify();
        });
        render_frame(vcx);
        assert!(testing::bounds_of(vcx, "ind-test-step-0").is_some());
        testing::click_id(vcx, "ind-test-step-0");
        assert_eq!(view.read_with(vcx, |v, _| v.current), 2);
    }

    struct StepsHost {
        layout: StepLayout,
        current: usize,
        direction: StepDirection,
        changed_at: Option<Instant>,
        busy: bool,
        finished: Rc<Cell<u32>>,
    }

    impl Render for StepsHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let this = cx.entity();
            let this_prev = this.clone();
            let this_next = this.clone();
            let finished = self.finished.clone();
            let items = sample_items();
            let len = items.len();
            let body_title = items[self.current].title.clone();
            let body = div()
                .w_full()
                .p(px(14.0))
                .rounded(px(12.0))
                .bg(t.colors.surface_2)
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.colors.text)
                        .child(body_title),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .line_height(px(19.0))
                        .text_color(t.colors.muted)
                        .child("Contenido del paso activo para verificar layout y transición."),
                );

            let wiz = Steps::new("wiz", &t, items, self.current)
                .layout(self.layout)
                .direction(self.direction)
                .changed_at(self.changed_at)
                .busy(self.busy)
                .clickable_steps(true)
                .content(body)
                .on_select(move |ix, _, cx| {
                    this.update(cx, |s, cx| {
                        s.direction = if ix >= s.current {
                            StepDirection::Forward
                        } else {
                            StepDirection::Backward
                        };
                        s.current = ix;
                        s.changed_at = Some(motion::now());
                        cx.notify();
                    });
                })
                .on_prev(move |_, cx| {
                    this_prev.update(cx, |s, cx| {
                        if s.current > 0 {
                            s.current -= 1;
                            s.direction = StepDirection::Backward;
                            s.changed_at = Some(motion::now());
                            cx.notify();
                        }
                    });
                })
                .on_next(move |_, cx| {
                    this_next.update(cx, |s, cx| {
                        if s.current + 1 < len {
                            s.current += 1;
                            s.direction = StepDirection::Forward;
                            s.changed_at = Some(motion::now());
                            cx.notify();
                        } else {
                            finished.set(finished.get() + 1);
                        }
                    });
                });

            mark(
                div().w_full().max_w(px(520.0)).p(px(16.0)).child(wiz),
                BoxKind::Region,
                "wiz-root",
                false,
            )
        }
    }

    #[gpui::test]
    fn steps_navigation_busy_blocking_and_idle_at_rest(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let finished = Rc::new(Cell::new(0));
        let (view, vcx) = testing::open_window(cx, |_, _| StepsHost {
            layout: StepLayout::Horizontal,
            current: 0,
            direction: StepDirection::Forward,
            changed_at: None,
            busy: false,
            finished: finished.clone(),
        });
        assert_idle(vcx);

        // Prev is disabled at step 0.
        testing::click_id(vcx, "wiz-prev");
        assert_eq!(view.read_with(vcx, |v, _| v.current), 0);

        // Next advances to step 1 and animates, then settles.
        let probe = FrameProbe::start();
        testing::click_id(vcx, "wiz-next");
        assert_eq!(view.read_with(vcx, |v, _| v.current), 1);
        assert!(probe.requested() > 0);
        advance(ms(125));
        render_frame(vcx);
        settle(vcx);
        assert_idle(vcx);

        // Busy blocks prev, next, and step selection.
        view.update(vcx, |v, cx| {
            v.busy = true;
            cx.notify();
        });
        render_frame(vcx);
        testing::click_id(vcx, "wiz-next");
        testing::click_id(vcx, "wiz-prev");
        testing::click_id(vcx, "wiz-indicator-step-2");
        assert_eq!(view.read_with(vcx, |v, _| v.current), 1);

        // Clear busy -> advance to step 2 (Finalizar) -> finish callback runs.
        view.update(vcx, |v, cx| {
            v.busy = false;
            cx.notify();
        });
        render_frame(vcx);
        testing::click_id(vcx, "wiz-next");
        assert_eq!(view.read_with(vcx, |v, _| v.current), 2);
        settle(vcx);
        assert_idle(vcx);

        testing::click_id(vcx, "wiz-next");
        assert_eq!(finished.get(), 1);

        // Prev returns to step 1 cleanly.
        testing::click_id(vcx, "wiz-prev");
        assert_eq!(view.read_with(vcx, |v, _| v.current), 1);
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn steps_reduced_motion_requests_zero_frames_on_transition(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (view, vcx) = testing::open_window(cx, |_, _| StepsHost {
            layout: StepLayout::Compact,
            current: 0,
            direction: StepDirection::Forward,
            changed_at: None,
            busy: false,
            finished: Rc::new(Cell::new(0)),
        });
        assert_idle(vcx);

        let probe = FrameProbe::start();
        testing::click_id(vcx, "wiz-next");
        assert_eq!(view.read_with(vcx, |v, _| v.current), 1);
        probe.assert_none("reduced motion step transition must request 0 frames");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn layout_audit_passes_for_all_layouts_at_regular_and_narrow_widths(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        for layout in [
            StepLayout::Horizontal,
            StepLayout::Vertical,
            StepLayout::Compact,
            StepLayout::Dots,
        ] {
            let (_view, vcx) = testing::open_window(cx, |_, _| StepsHost {
                layout,
                current: 1,
                direction: StepDirection::Forward,
                changed_at: None,
                busy: false,
                finished: Rc::new(Cell::new(0)),
            });

            for w in [320.0_f32, 540.0_f32] {
                let frame = measure(vcx, w, 460.0);
                assert!(frame.settled, "layout {layout:?} did not settle at {w}");
                let mut bad = Vec::new();
                let at = |what: &str| format!("layout={layout:?} w={w}: {what}");
                check_texts(&at, &frame.texts, true, &mut bad);
                audit_scene(&at, &frame, "wiz-root", &["wiz-root"], &mut bad);
                assert!(bad.is_empty(), "{bad:?}");
            }
        }
    }

    #[gpui::test]
    fn steps_counter_rolls_and_current_badge_pops_then_idles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = testing::open_window(cx, |_, _| StepsHost {
            layout: StepLayout::Horizontal,
            current: 0,
            direction: StepDirection::Forward,
            changed_at: None,
            busy: false,
            finished: Rc::new(Cell::new(0)),
        });
        assert_idle(vcx);

        let probe = FrameProbe::start();
        testing::click_id(vcx, "wiz-next");
        assert_eq!(view.read_with(vcx, |v, _| v.current), 1);
        assert!(
            probe.requested() > 0,
            "rolling counter + pop badge should animate"
        );
        settle(vcx);
        assert_idle(vcx);
    }
}
