//! `StepIndicator` and `Steps`: multi-step progress indicators and interactive step wizards.
//!
//! Parity with web `stepper` and `steps` (`@yewdiel21/motion-kit`):
//! - Four layouts via [`StepLayout`]: [`StepLayout::Horizontal`], [`StepLayout::Vertical`],
//!   [`StepLayout::Compact`], and [`StepLayout::Dots`]. These mirror `components/stepper`'s
//!   `variant`, not the content-only `components/steps`.
//! - Step states via [`StepState`] (`Pending`, `Current`, `Completed`, `Error`) with automatic
//!   resolution from `current` when `StepItem::state` is `None`.
//! - Stepper markers follow the web sizes and surfaces (`36 px`, `12 px` radius, `13 px` number;
//!   active marker inverts text/background; completed markers use a textual `✓`; the error marker
//!   uses `error_soft`). Labels are `14 px` medium; descriptions are `12 px` muted. The active step
//!   card takes `surface-2` and a `24 px` radius. The active `Dots` capsule resizes `8 px -> 28 px`
//!   in `250 ms` (`stepper.css:6-30`). The web stepper draws no connectors.
//! - [`Steps`] drops the new step's content in like the web `flowIn` (`y -20 -> 0` out of a blur,
//!   [`STEP_CHANGE_DURATION`] `500 ms` `ease::FLOW`, items `50 ms` apart; `motion/flow.ts`,
//!   `steps/engine.ts:106-117`) via [`step_flow_pose_at`], and, when the caller provides content for
//!   every step (see [`Steps::content_for`]), first flows the old items out (`flowOut`, `y 0 -> 20`
//!   down, `500 ms`, `50 ms` apart) via [`step_flow_out_pose_at`]. gpui cannot blur: opacity stands
//!   in for the blur (`1 - e` out, `e²` in).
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
    SharedString, Window, div, prelude::*, px, size,
};
use mk_theme::{Radius, Theme, motion::ease, rgb};

use crate::button::{Button, ButtonVariant};
use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::loading_button::{LoadingButton, LoadingState};
use crate::motion::{self, Enter, RollAlign, RollDirection, RollingText, Tween};

/// Duration of the dot capsule transition (`250 ms`).
pub const STEP_TRANSITION_DURATION: Duration = Duration::from_millis(250);

/// Duration of the web stepper marker transition (`.4s var(--mk-ease-swatch)`).
const STEP_MARKER_DURATION: Duration = Duration::from_millis(400);

/// Duration retained by the pure connector-progress helper. The web stepper has no connectors;
/// keeping this helper preserves the existing motion contract for callers and tests.
const STEP_CONNECTOR_DURATION: Duration = Duration::from_millis(300);

/// Duration of one content item's entrance on a step change: `TIMING.onboarding.step`, `500 ms`
/// (`core/timing.ts:83`, `steps/engine.ts:68`).
pub const STEP_CHANGE_DURATION: Duration = Duration::from_millis(500);

/// Delay between consecutive content items: `TIMING.flowStagger`, `50 ms` (`core/timing.ts:8`).
const STEP_CHANGE_STAGGER: Duration = Duration::from_millis(50);

/// Distance the content drops from: `flowIn`'s `y = 20` (`motion/flow.ts:61`).
const FLOW_DROP_PX: f32 = 20.0;

const CIRCLE_SIZE_PX: f32 = 36.0;
const DOT_CURRENT_WIDTH_PX: f32 = 28.0;
const DOT_IDLE_WIDTH_PX: f32 = 8.0;
const DOT_HEIGHT_PX: f32 = 8.0;

type StepSelectFn = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;
type StepActionFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;
/// Builds the flowing content items of a given step index (see [`Steps::content_for`]).
type StepContentFn = Rc<dyn Fn(usize) -> Vec<AnyElement> + 'static>;

/// Visual layout preset for [`StepIndicator`] and [`Steps`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StepLayout {
    /// Steps laid out in a horizontal row.
    #[default]
    Horizontal,
    /// Steps stacked vertically.
    Vertical,
    /// Compact row with only the active step's title expanded.
    Compact,
    /// Minimal row of capsules (`28 px` for current, `8 px` for the rest).
    Dots,
}

/// Visual state of an individual step in [`StepIndicator`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    /// Upcoming step not yet reached.
    Pending,
    /// Currently active step.
    Current,
    /// Completed step: textual `✓` on the marker.
    Completed,
    /// Step requiring attention: `!` on the `error_soft` marker.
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

/// `(offset_y_px, opacity)` of the outgoing content item `index` after a step change at `changed_at`,
/// at `at`: the web `flowOut` (`y 0 -> 20` down, opacity `1 -> 0`, `500 ms` `ease::FLOW`, `50 ms`
/// apart; `motion/flow.ts:88-98`). It stays at `(20.0, 0.0)` once done; `(0.0, 1.0)` without a
/// change and under reduced motion.
///
/// ```
/// use std::time::Instant;
/// use mk_ui::steps::{STEP_CHANGE_DURATION, step_flow_out_pose_at};
///
/// let t0 = Instant::now();
/// assert_eq!(step_flow_out_pose_at(0, None, t0), (0.0, 1.0));
/// assert_eq!(
///     step_flow_out_pose_at(0, Some(t0), t0 + STEP_CHANGE_DURATION),
///     (20.0, 0.0)
/// );
/// ```
pub fn step_flow_out_pose_at(index: usize, changed_at: Option<Instant>, at: Instant) -> (f32, f32) {
    let Some(start) = changed_at else {
        return (0.0, 1.0);
    };
    if motion::reduced_motion() {
        return (0.0, 1.0);
    }
    let elapsed = at.saturating_duration_since(start);
    let delay = STEP_CHANGE_STAGGER * index as u32;
    if elapsed <= delay {
        return (0.0, 1.0);
    }
    let p = ((elapsed - delay).as_secs_f32() / STEP_CHANGE_DURATION.as_secs_f32()).min(1.0);
    let e = ease::FLOW.solve(p).clamp(0.0, 1.0);
    (FLOW_DROP_PX * e, 1.0 - e)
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
}

#[derive(Clone, Default)]
struct StepIndicatorAnimState {
    entries: Vec<StepAnimEntry>,
    dot_widths: Vec<Tween<f32>>,
    compact_roll: Option<(usize, RollingText)>,
}

struct ResolvedIndicatorAnim {
    state_changed_at: Vec<Option<Instant>>,
    dot_widths: Vec<f32>,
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
        let ty = self.theme.typography;
        // `stepper.css:6`: 36 x 36, 12 px radius, 13 px / 500 marker text.
        let marker_text = |color: Rgba, glyph: String| {
            div()
                .whitespace_nowrap()
                .font_family(ty.ui_family)
                .text_size(px(ty.ui_size_md))
                .line_height(px(16.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color)
                .child(glyph)
        };
        let base = div()
            .flex_none()
            .size(px(CIRCLE_SIZE_PX))
            .rounded(px(Radius::SM))
            .flex()
            .items_center()
            .justify_center();

        match state {
            // `stepper.css:11`: `--mk-surface-3` marker, pill, text colour.
            StepState::Completed => base
                .rounded_full()
                .bg(c.surface_2)
                .child(marker_text(c.text, "✓".to_string()))
                .into_any_element(),
            // `stepper.css:10`: text/background inversion inside a pill.
            StepState::Current => {
                let badge = div()
                    .flex_none()
                    .size(px(CIRCLE_SIZE_PX))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(c.text)
                    .child(marker_text(c.bg, (index + 1).to_string()));
                motion::enter_sized(
                    badge,
                    Enter::Pop,
                    size(px(CIRCLE_SIZE_PX), px(CIRCLE_SIZE_PX)),
                    0,
                    check_started,
                )
                .into_any_element()
            }
            // `stepper.css:6`: `--mk-surface-2` marker in the muted tone.
            StepState::Pending => base
                .bg(c.surface_1)
                .child(marker_text(c.muted, (index + 1).to_string()))
                .into_any_element(),
            // `stepper.css:12`: `--mk-error-soft` marker with the error ink, 12 px radius.
            StepState::Error => base
                .bg(rgb(self.theme.mk_roles().error_soft))
                .child(marker_text(c.error, "!".to_string()))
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
        // `stepper.css:34`: hover fills the step with `--mk-surface-2`.
        let hover_bg = c.surface_1;
        let focus = self.focusable.then(|| focus::handle(window, cx, &step_id));
        let mut target = el
            .id(step_id.clone())
            .block_mouse_except_scroll()
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg));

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
                        StepAnimEntry {
                            last_state: states[ix],
                            state_changed_at: initial_state_ts,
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
                            || at.saturating_duration_since(started) >= STEP_MARKER_DURATION)
                    {
                        entry.state_changed_at = None;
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
                dot_widths,
                compact_roll,
            }
        });

        match self.layout {
            StepLayout::Horizontal => {
                if len == 0 {
                    return div().into_any_element();
                }
                let mut row = div().w_full().flex().flex_row().gap(px(8.0));
                for (ix, item) in self.items.iter().enumerate() {
                    let state = states[ix];
                    let step_id =
                        ElementId::from(SharedString::from(format!("{id_str}-step-{ix}")));
                    let circle = self.render_circle(ix, state, resolved.state_changed_at[ix]);

                    // `stepper.css:1-9`: labels inherit the 14 px medium root tone; only the
                    // current step lifts to `--mk-text`.
                    let title_color = if state == StepState::Current {
                        c.text
                    } else {
                        c.muted
                    };

                    let copy = div()
                        .w_full()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .w_full()
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .font_family(ty.ui_family)
                                .text_size(px(ty.ui_size_body))
                                .line_height(px(19.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(title_color)
                                .child(item.title.clone()),
                        )
                        .when_some(item.description.clone(), |d, desc| {
                            d.child(
                                div()
                                    .w_full()
                                    .min_w(px(0.0))
                                    .font_family(ty.ui_family)
                                    .text_size(px(ty.ui_size_sm))
                                    .line_height(px(16.0))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(c.muted)
                                    .child(desc),
                            )
                        });

                    // `stepper.css:4-9`: `flex: 1`, 12 px padding, 16 px radius; the current step
                    // becomes a `surface-2` card with a 24 px radius.
                    let step_box = div()
                        .flex_1()
                        .min_w(px(0.0))
                        .p(px(12.0))
                        .rounded(px(Radius::MD))
                        .when(state == StepState::Current, |d| {
                            d.bg(c.surface_1).rounded(px(Radius::LG))
                        })
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(12.0))
                        .child(circle)
                        .child(copy);

                    let radius = if state == StepState::Current {
                        Radius::LG
                    } else {
                        Radius::MD
                    };
                    let step_target =
                        self.wrap_step_target(step_box, step_id, ix, radius, window, cx);
                    row = row.child(step_target);
                }
                row.into_any_element()
            }
            StepLayout::Vertical => {
                if len == 0 {
                    return div().into_any_element();
                }
                let mut col = div().w_full().flex().flex_col().gap(px(6.0));
                for (ix, item) in self.items.iter().enumerate() {
                    let state = states[ix];
                    let step_id =
                        ElementId::from(SharedString::from(format!("{id_str}-step-{ix}")));
                    let circle = self.render_circle(ix, state, resolved.state_changed_at[ix]);

                    let title_color = if state == StepState::Current {
                        c.text
                    } else {
                        c.muted
                    };

                    let copy = div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .w_full()
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .font_family(ty.ui_family)
                                .text_size(px(ty.ui_size_body))
                                .line_height(px(19.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(title_color)
                                .child(item.title.clone()),
                        )
                        .when_some(item.description.clone(), |d, desc| {
                            d.child(
                                div()
                                    .w_full()
                                    .min_w(px(0.0))
                                    .font_family(ty.ui_family)
                                    .text_size(px(ty.ui_size_sm))
                                    .line_height(px(16.0))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(c.muted)
                                    .child(desc),
                            )
                        });

                    // `stepper.css:17`: vertical steps are rows; current takes `surface-2`, 24 px.
                    let row_box = div()
                        .w_full()
                        .px(px(12.0))
                        .py(px(12.0))
                        .rounded(px(Radius::MD))
                        .when(state == StepState::Current, |d| {
                            d.bg(c.surface_1).rounded(px(Radius::LG))
                        })
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .child(circle)
                        .child(copy);

                    let radius = if state == StepState::Current {
                        Radius::LG
                    } else {
                        Radius::MD
                    };
                    let row_target =
                        self.wrap_step_target(row_box, step_id, ix, radius, window, cx);
                    col = col.child(row_target);
                }
                col.into_any_element()
            }
            StepLayout::Compact => {
                // `stepper.css:3`: the list keeps its 8 px gap in compact.
                let mut row = div().w_full().flex().flex_row().items_center().gap(px(8.0));
                for (ix, &state) in states.iter().enumerate() {
                    let step_id =
                        ElementId::from(SharedString::from(format!("{id_str}-step-{ix}")));
                    let is_current = state == StepState::Current;
                    // `stepper.css:19-25`: pill rows with 6 px padding; only the current step
                    // expands and reveals its label (12 px row gap, 12 px trailing padding).
                    let item = div()
                        .when(is_current, |d| d.flex_1())
                        .when(!is_current, |d| d.flex_none())
                        .min_w(px(0.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(6.0))
                        .py(px(6.0))
                        .rounded_full()
                        .when(is_current, |d| d.bg(c.surface_1))
                        .child(self.render_circle(ix, state, resolved.state_changed_at[ix]))
                        .when(is_current, |d| {
                            d.child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .pr(px(12.0))
                                    .font_family(ty.ui_family)
                                    .text_size(px(ty.ui_size_body))
                                    .line_height(px(19.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(c.text)
                                    .child(self.items[ix].title.clone()),
                            )
                        });
                    row = row.child(self.wrap_step_target(
                        item,
                        step_id,
                        ix,
                        Radius::FULL,
                        window,
                        cx,
                    ));
                }
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.0))
                    .child(row)
                    .child(
                        resolved
                            .compact_roll
                            .unwrap_or_else(|| div().into_any_element()),
                    )
                    .into_any_element()
            }
            StepLayout::Dots => {
                if len == 0 {
                    return div().into_any_element();
                }
                // `stepper.css:26-30`: centred, 4 px apart; markers inherit the stepper colours.
                let mut row = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0));
                for (ix, (&state, dot_w)) in states
                    .iter()
                    .zip(resolved.dot_widths.iter().copied())
                    .enumerate()
                {
                    let dot_color = match state {
                        StepState::Error => rgb(self.theme.mk_roles().error_soft),
                        StepState::Current => c.text,
                        StepState::Completed => c.surface_2,
                        StepState::Pending => c.surface_1,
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
                            .w(px(44.0))
                            .h(px(44.0))
                            .rounded(px(Radius::MD))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(dot_pill);
                        let target =
                            self.wrap_step_target(hit, step_id, ix, Radius::MD, window, cx);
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

/// Phase of the [`Steps`] content flow: the web `flowOut`, the swap, then `flowIn`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum StepPhase {
    /// Content at rest, showing `displayed`.
    #[default]
    Idle,
    /// Old content flowing down/out (`flowOut`, `500 ms`).
    Out,
    /// New content flowing in from above (`flowIn`, `500 ms`).
    In,
}

#[derive(Clone, Default)]
struct StepsSlideState {
    /// Step index currently on screen (the old one while [`StepPhase::Out`]).
    displayed: Option<usize>,
    phase: StepPhase,
    /// Start of the current out/in phase.
    phase_started: Option<Instant>,
    /// Start of the latest step change (drives the header marker transition).
    change_started: Option<Instant>,
    /// Step being flowed out and its content-item count.
    from_index: usize,
    from_count: usize,
    /// Content-item count of the step being flowed in.
    to_count: usize,
    /// Content items rendered last frame (the outgoing count on the next change).
    last_count: usize,
    counter_roll: Option<(usize, RollingText)>,
}

struct ResolvedStepsAnim {
    phase: StepPhase,
    from_index: usize,
    phase_started: Option<Instant>,
    change_started: Option<Instant>,
    counter_el: AnyElement,
    needs_frame: bool,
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
    content_for: Option<StepContentFn>,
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
            content_for: None,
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

    /// Content of every step, built on demand. Unlike [`content`](Self::content), this lets the
    /// component still draw the previous step during the web `flowOut` (`y 0 -> 20`, `500 ms`,
    /// `50 ms` apart) before swapping and flowing the new items in. Each returned element is one
    /// `[data-mk-flow-item]`.
    ///
    /// The closure is called for `from` (leaving) and `to` (entering) indices, so it must rebuild
    /// the step from owned data rather than borrowing the rendering scope.
    #[must_use]
    pub fn content_for(mut self, f: impl Fn(usize) -> Vec<AnyElement> + 'static) -> Self {
        self.content_for = Some(Rc::new(f));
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
        let content_for = self.content_for.clone();

        let slide_state_id = ElementId::NamedChild(
            Box::new(self.id.clone()),
            SharedString::new_static("steps-slide"),
        );
        let slide_entity =
            window.use_keyed_state(slide_state_id, cx, |_, _| StepsSlideState::default());

        let resolved = slide_entity.update(cx, |st, _| {
            let explicit_snap = self.changed_at_set && self.changed_at.is_none();
            let transition_at = if self.changed_at_set {
                self.changed_at
            } else {
                None
            };
            let reduced = motion::reduced_motion();
            let has_factory = content_for.is_some();

            if st.displayed.is_none() {
                st.displayed = Some(safe_current);
            }
            let changed = st.displayed != Some(safe_current);

            if changed {
                match st.phase {
                    StepPhase::Idle => {
                        st.from_index = st.displayed.unwrap_or(safe_current);
                        st.from_count = st.last_count;
                        st.change_started = transition_at.or(Some(at));
                        if has_factory && !reduced && !explicit_snap && len > 0 {
                            st.phase = StepPhase::Out;
                            st.phase_started = st.change_started;
                        } else {
                            st.displayed = Some(safe_current);
                            st.phase = StepPhase::Idle;
                            st.phase_started = st.change_started;
                        }
                    }
                    StepPhase::In => {
                        // A new target arrives mid-entrance: send the shown step back out.
                        st.from_index = st.displayed.unwrap_or(safe_current);
                        st.from_count = st.last_count;
                        st.change_started = Some(at);
                        if has_factory && !reduced && !explicit_snap && len > 0 {
                            st.phase = StepPhase::Out;
                            st.phase_started = Some(at);
                        } else {
                            st.displayed = Some(safe_current);
                            st.phase = StepPhase::Idle;
                            st.phase_started = Some(at);
                        }
                    }
                    StepPhase::Out => {
                        // Keep flowing the displayed step out; the swap takes the latest target.
                    }
                }
            }

            loop {
                match st.phase {
                    StepPhase::Out => {
                        let started = st.phase_started.unwrap_or(at);
                        let out_total = step_change_total(st.from_count);
                        if reduced
                            || explicit_snap
                            || at.saturating_duration_since(started) >= out_total
                        {
                            st.displayed = Some(safe_current);
                            st.phase = StepPhase::In;
                            st.phase_started = Some(started + out_total);
                            st.to_count = content_for
                                .as_ref()
                                .map(|f| f(safe_current).len())
                                .unwrap_or(content_len);
                        } else {
                            break;
                        }
                    }
                    StepPhase::In => {
                        let started = st.phase_started.unwrap_or(at);
                        if reduced
                            || explicit_snap
                            || at.saturating_duration_since(started)
                                >= step_change_total(st.to_count)
                        {
                            st.phase = StepPhase::Idle;
                        } else {
                            break;
                        }
                    }
                    StepPhase::Idle => break,
                }
            }

            let displayed = st.displayed.unwrap_or(safe_current);
            let needs_frame = if reduced || explicit_snap {
                false
            } else {
                match st.phase {
                    StepPhase::Out | StepPhase::In => true,
                    StepPhase::Idle => {
                        !has_factory
                            && st.change_started.is_some_and(|s| {
                                at.saturating_duration_since(s) < step_change_total(content_len)
                            })
                    }
                }
            };
            let roll_el = step_counter_div(
                &mut st.counter_roll,
                len,
                displayed,
                " de ",
                explicit_snap,
                (ty, c.muted),
                window,
            );
            ResolvedStepsAnim {
                phase: st.phase,
                from_index: st.from_index,
                phase_started: st.phase_started,
                change_started: st.change_started,
                counter_el: roll_el,
                needs_frame,
            }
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
        .changed_at(if self.changed_at_set {
            self.changed_at
        } else {
            resolved.change_started
        })
        .clickable(self.clickable_steps && !self.busy)
        .focusable(self.focusable);

        if !self.busy
            && let Some(on_select) = self.on_select
        {
            indicator = indicator.on_select(move |ix, w, cx| on_select(ix, w, cx));
        }

        let content_items: Vec<AnyElement> = match content_for {
            Some(f) => {
                if resolved.phase == StepPhase::Out {
                    f(resolved.from_index)
                } else {
                    f(safe_current)
                }
            }
            None => self.content,
        };
        let displayed_count = content_items.len();
        slide_entity.update(cx, |st, _| {
            st.last_count = displayed_count;
        });

        if resolved.needs_frame {
            motion::request_frame(window);
        }
        let content_el =
            (!content_items.is_empty()).then(|| {
                div().w_full().flex().flex_col().children(
                    content_items.into_iter().enumerate().map(|(ix, item)| {
                        let (offset_y, opacity) = match resolved.phase {
                            StepPhase::Out => step_flow_out_pose_at(ix, resolved.phase_started, at),
                            StepPhase::In => step_flow_pose_at(ix, resolved.phase_started, at),
                            StepPhase::Idle => step_flow_pose_at(ix, resolved.change_started, at),
                        };
                        div()
                            .relative()
                            .top(px(offset_y))
                            .opacity(opacity)
                            .w_full()
                            .child(item)
                    }),
                )
            });

        let counter_el = resolved.counter_el;
        let effective_changed_at = if self.changed_at_set {
            self.changed_at
        } else {
            resolved.change_started
        };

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
    fn step_flow_out_pose_sinks_items_20px_in_500ms_50ms_apart() {
        let _r = reduced_motion_override(false);
        let t0 = motion::now();

        assert_eq!(step_flow_out_pose_at(0, None, t0), (0.0, 1.0));
        assert_eq!(step_flow_out_pose_at(0, Some(t0), t0), (0.0, 1.0));
        // The second item waits its 50 ms turn (`TIMING.flowStagger`).
        assert_eq!(step_flow_out_pose_at(1, Some(t0), t0 + ms(50)), (0.0, 1.0));

        let (y_mid, op_mid) = step_flow_out_pose_at(0, Some(t0), t0 + ms(250));
        let e = ease::FLOW.solve(0.5);
        assert!((y_mid - 20.0 * e).abs() < 1e-4, "y_mid={y_mid}");
        assert!((op_mid - (1.0 - e)).abs() < 1e-4, "op_mid={op_mid}");

        assert_eq!(
            step_flow_out_pose_at(0, Some(t0), t0 + STEP_CHANGE_DURATION),
            (FLOW_DROP_PX, 0.0)
        );
        assert_eq!(
            step_flow_out_pose_at(1, Some(t0), t0 + ms(550)),
            (FLOW_DROP_PX, 0.0)
        );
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
            let titles: Vec<SharedString> = items.iter().map(|item| item.title.clone()).collect();
            let body_for = move |ix: usize| {
                let title = titles.get(ix).cloned().unwrap_or_default();
                vec![
                    div()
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
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(13.0))
                                .line_height(px(19.0))
                                .text_color(t.colors.muted)
                                .child(
                                    "Contenido del paso activo para verificar layout y transición.",
                                ),
                        )
                        .into_any_element(),
                ]
            };

            let wiz = Steps::new("wiz", &t, items, self.current)
                .layout(self.layout)
                .direction(self.direction)
                .changed_at(self.changed_at)
                .busy(self.busy)
                .clickable_steps(true)
                .content_for(body_for)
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
    fn steps_flow_out_then_in_extends_the_change_past_a_single_entrance(cx: &mut TestAppContext) {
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

        testing::click_id(vcx, "wiz-next");
        assert_eq!(view.read_with(vcx, |v, _| v.current), 1);

        // A lone `flowIn` is over at 500 ms; `flowOut` (500 ms) + `flowIn` (500 ms) is not.
        advance(ms(700));
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "flowOut + flowIn should still be running at 700 ms"
        );

        settle(vcx);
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
