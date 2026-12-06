//! `SaveStatus` and `SavePhase`: compact autosave status pill with per-phase icon, animated
//! confirmation check (`AnimatedCheck`), inline retry button on error, and zero idle frames.
//!
//! Parity with web `save-status` (`@yewdiel21/motion-kit`):
//! - Five phases: `Idle` (`Icon::CheckCircle` muted), `Dirty` (8 px warning dot), `Saving`
//!   (an upload icon pulsing in `accent`), `Saved` (`AnimatedCheck` in `success`), and `Error` (`Icon::Alert` +
//!   optional retry pill button).
//! - Soft 300 ms label entrance (`Enter::Soft`) driven by `changed_at` (`None` or under
//!   [`reduced_motion`](crate::reduced_motion) renders at rest immediately).
//! - Zero frames at rest in `Idle`, `Dirty`, `Saved` (after 300 ms or `None`), `Error`, and in
//!   `Saving` under reduced motion.
//!
//! ```ignore
//! SaveStatus::new("doc-save", &theme, self.phase.clone())
//!     .changed_at(self.changed_at)
//!     .on_retry(cx.listener(|this, _, _, cx| {
//!         this.retry_save(cx);
//!     }))
//! ```

use std::time::{Duration, Instant};

use gpui::{
    App, ClickEvent, ElementId, FontWeight, IntoElement, ParentElement, RenderOnce, Rgba,
    SharedString, Window, div, prelude::*, px,
};
use mk_icons::{Icon, icon};
use mk_theme::{Radius, Theme, rgb};

use crate::animated_check::AnimatedCheck;
use crate::button::{ClickFn, finalize_button, is_squashing, press_state};
use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::motion::{
    self, DISABLED_OPACITY, Enter, Interaction, RollAlign, RollingText, SHAKE_AMPLITUDE, Stagger,
    ease, enter_with, ring_pulse, shake, state_layer,
};
use crate::paint::rgba_bits;

const PILL_HEIGHT: f32 = 30.0;
const RETRY_HEIGHT: f32 = 22.0;
const ICON_SIZE: f32 = 16.0;
const DIRTY_DOT_SIZE: f32 = 8.0;
const TIME_ROLL_DURATION: Duration = Duration::from_millis(400);
/// The saving pulse loop (`save-status/engine.ts:356`: two 0.5 s `sine.inOut` legs).
const SAVING_PULSE_PERIOD: Duration = Duration::from_millis(1000);
/// The saved icon pop (`engine.ts:361`).
const SAVED_POP_DURATION: Duration = Duration::from_millis(500);

/// `(opacity, scale)` of the saving icon at `phase` (`0..1`) of its pulse: `.4 -> 1` and
/// `1 -> 1.1` on `sine.inOut`, then back.
fn saving_pulse_at(phase: f32) -> (f32, f32) {
    let leg = if phase < 0.5 {
        phase * 2.0
    } else {
        2.0 - phase * 2.0
    };
    let e = (1.0 - (std::f32::consts::PI * leg.clamp(0.0, 1.0)).cos()) * 0.5;
    (0.4 + 0.6 * e, 1.0 + 0.1 * e)
}
const SAVE_ENTER_STAGGER: Stagger =
    Stagger::new(Duration::from_millis(300), Duration::ZERO, Duration::ZERO);
const RETRY_ENTER_STAGGER: Stagger =
    Stagger::new(Duration::from_millis(350), Duration::ZERO, Duration::ZERO);

struct SaveTimeState {
    rolling: RollingText,
    last_phase_saved: bool,
    color_bits: u32,
    size_bits: u32,
}

fn make_time_rolling(text: &str, family: &'static str, text_size: f32, color: Rgba) -> RollingText {
    let mut r = RollingText::new(text)
        .font_family(family)
        .text_size(px(text_size))
        .line_height(px(16.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .align(RollAlign::Right)
        .duration(TIME_ROLL_DURATION)
        .stagger(Duration::ZERO);
    r.jump_to(text);
    r
}

/// Lifecycle phase of an autosave indicator rendered by [`SaveStatus`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SavePhase {
    /// No pending changes.
    #[default]
    Idle,
    /// Local edits exist that have not been saved yet.
    Dirty,
    /// Save operation currently in flight.
    Saving,
    /// Save succeeded, optionally overriding the status text (e.g. `"Guardado · ahora"`).
    Saved(Option<SharedString>),
    /// Save failed, optionally overriding the error text.
    Error(Option<SharedString>),
}

impl SavePhase {
    /// Returns [`SavePhase::Saved`] using the widget's default `saved_label`.
    pub fn saved() -> Self {
        Self::Saved(None)
    }

    /// Returns [`SavePhase::Saved`] with a custom label.
    pub fn saved_label(label: impl Into<SharedString>) -> Self {
        Self::Saved(Some(label.into()))
    }

    /// Returns [`SavePhase::Error`] using the widget's default `error_label`.
    pub fn error() -> Self {
        Self::Error(None)
    }

    /// Returns [`SavePhase::Error`] with a custom label.
    pub fn error_label(label: impl Into<SharedString>) -> Self {
        Self::Error(Some(label.into()))
    }
}

fn mix_rgba(fg: Rgba, bg: Rgba, amount: f32) -> Rgba {
    let t = amount.clamp(0.0, 1.0);
    Rgba {
        r: fg.r * t + bg.r * (1.0 - t),
        g: fg.g * t + bg.g * (1.0 - t),
        b: fg.b * t + bg.b * (1.0 - t),
        a: bg.a,
    }
}

/// Compact autosave status pill with phase icon, concise label, and optional retry button.
#[derive(IntoElement)]
pub struct SaveStatus {
    id: ElementId,
    theme: Theme,
    phase: SavePhase,
    changed_at: Option<Instant>,
    idle_label: SharedString,
    dirty_label: SharedString,
    saving_label: SharedString,
    saved_label: SharedString,
    saved_time: Option<SharedString>,
    error_label: SharedString,
    retry_label: SharedString,
    retry_id: Option<ElementId>,
    disabled: bool,
    focusable: bool,
    on_retry: Option<ClickFn>,
}

impl SaveStatus {
    /// Creates a [`SaveStatus`] indicator for `phase`.
    pub fn new(id: impl Into<ElementId>, theme: &Theme, phase: SavePhase) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            phase,
            changed_at: None,
            idle_label: SharedString::new_static("Sin cambios"),
            dirty_label: SharedString::new_static("Cambios sin guardar"),
            saving_label: SharedString::new_static("Guardando…"),
            saved_label: SharedString::new_static("Guardado"),
            saved_time: None,
            error_label: SharedString::new_static("Error al guardar"),
            retry_label: SharedString::new_static("Reintentar"),
            retry_id: None,
            disabled: false,
            focusable: true,
            on_retry: None,
        }
    }

    /// Timestamp (`motion::now()`) of the latest phase transition, driving the soft 300 ms text
    /// entrance and [`AnimatedCheck`] draw-in when `phase` is [`SavePhase::Saved`].
    pub fn changed_at(mut self, changed_at: Option<Instant>) -> Self {
        self.changed_at = changed_at;
        self
    }

    /// Label shown during [`SavePhase::Idle`] (default `"Sin cambios"`).
    pub fn idle_label(mut self, label: impl Into<SharedString>) -> Self {
        self.idle_label = label.into();
        self
    }

    /// Label shown during [`SavePhase::Dirty`] (default `"Cambios sin guardar"`).
    pub fn dirty_label(mut self, label: impl Into<SharedString>) -> Self {
        self.dirty_label = label.into();
        self
    }

    /// Label shown during [`SavePhase::Saving`] (default `"Guardando…"`).
    pub fn saving_label(mut self, label: impl Into<SharedString>) -> Self {
        self.saving_label = label.into();
        self
    }

    /// Default label shown during [`SavePhase::Saved(None)`] (default `"Guardado"`).
    pub fn saved_label(mut self, label: impl Into<SharedString>) -> Self {
        self.saved_label = label.into();
        self
    }

    /// Relative time text shown after the `"Guardado"` label (e.g. `"ahora"`, `"hace 5 s"`).
    /// Updates roll changed digits with [`RollingText`].
    pub fn saved_time(mut self, time: impl Into<SharedString>) -> Self {
        self.saved_time = Some(time.into());
        self
    }

    /// Default label shown during [`SavePhase::Error(None)`] (default `"Error al guardar"`).
    pub fn error_label(mut self, label: impl Into<SharedString>) -> Self {
        self.error_label = label.into();
        self
    }

    /// Label for the inline retry button shown during [`SavePhase::Error`] (default
    /// `"Reintentar"`).
    pub fn retry_label(mut self, label: impl Into<SharedString>) -> Self {
        self.retry_label = label.into();
        self
    }

    /// Explicit element id for the inline retry button (defaults to `"{id}-retry"`).
    pub fn retry_id(mut self, id: impl Into<ElementId>) -> Self {
        self.retry_id = Some(id.into());
        self
    }

    /// Disables the inline retry button (`DISABLED_OPACITY`, non-clickable, non-focusable).
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Controls whether the inline retry button is a keyboard tab stop (on by default).
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Handler invoked when the retry button is activated by click, `Enter`, or `Space`.
    pub fn on_retry(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_retry = Some(Box::new(f));
        self
    }

    fn resolve_label_and_time(&self) -> (SharedString, Option<SharedString>) {
        match &self.phase {
            SavePhase::Idle => (self.idle_label.clone(), None),
            SavePhase::Dirty => (self.dirty_label.clone(), None),
            SavePhase::Saving => (self.saving_label.clone(), None),
            SavePhase::Saved(Some(custom)) => {
                if let Some(time) = &self.saved_time {
                    (custom.clone(), Some(time.clone()))
                } else if let Some((head, tail)) = custom.as_ref().split_once(" · ") {
                    (
                        SharedString::from(head.to_string()),
                        Some(SharedString::from(tail.to_string())),
                    )
                } else {
                    (custom.clone(), None)
                }
            }
            SavePhase::Saved(None) => (self.saved_label.clone(), self.saved_time.clone()),
            SavePhase::Error(Some(custom)) => (custom.clone(), None),
            SavePhase::Error(None) => (self.error_label.clone(), None),
        }
    }
}

impl RenderOnce for SaveStatus {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let (label, time_text) = self.resolve_label_and_time();
        let is_error = matches!(self.phase, SavePhase::Error(_));
        let is_saved = matches!(self.phase, SavePhase::Saved(_));
        let is_idle = matches!(self.phase, SavePhase::Idle);

        let icon_el = match &self.phase {
            SavePhase::Idle => div()
                .size(px(ICON_SIZE))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Icon::CheckCircle, ICON_SIZE, c.muted))
                .into_any_element(),
            SavePhase::Dirty => div()
                .size(px(ICON_SIZE))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(div().size(px(DIRTY_DOT_SIZE)).rounded_full().bg(c.warning))
                .into_any_element(),
            SavePhase::Saving => {
                // The web's loading icon: opacity .4 <-> 1 with a 1.1 scale, 1 s loop
                // (`save-status/engine.ts:356`). An activity loop: frames while it is shown.
                let (opacity, scale) = if motion::reduced_motion() {
                    (1.0, 1.0)
                } else {
                    motion::request_frame(window);
                    saving_pulse_at(motion::loop_phase(SAVING_PULSE_PERIOD))
                };
                div()
                    .size(px(ICON_SIZE))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(opacity)
                    .child(icon(Icon::Upload, ICON_SIZE * scale, c.accent))
                    .into_any_element()
            }
            SavePhase::Saved(_) => {
                // The saved icon pops `scale .6 -> 1` in 500 ms `POP` (`engine.ts:361`).
                let scale = match self.changed_at {
                    Some(start) => {
                        let t = motion::progress(start, SAVED_POP_DURATION, motion::now());
                        if t < 1.0 {
                            motion::request_frame(window);
                        }
                        0.6 + 0.4 * ease::POP.solve(t)
                    }
                    None => 1.0,
                };
                div()
                    .size(px(ICON_SIZE))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        AnimatedCheck::new(c.success.into())
                            .size(px(ICON_SIZE * scale))
                            .animate_from(self.changed_at),
                    )
                    .into_any_element()
            }
            SavePhase::Error(_) => div()
                .size(px(ICON_SIZE))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Icon::Alert, ICON_SIZE, c.error))
                .into_any_element(),
        };

        let label_color = if is_error {
            c.error
        } else if is_idle {
            c.muted
        } else {
            c.text
        };

        let retry_el = if is_error && let Some(on_retry) = self.on_retry {
            let retry_id = self.retry_id.unwrap_or_else(|| {
                ElementId::NamedChild(Box::new(self.id.clone()), SharedString::new_static("retry"))
            });
            let enabled = !self.disabled;
            let focus = (enabled && self.focusable).then(|| focus::handle(window, cx, &retry_id));
            let ps_entity = press_state(window, cx, &retry_id);
            let ps_val = *ps_entity.read(cx);
            let squashing = is_squashing(ps_val, enabled);

            let on_error = rgb(self.theme.mk_roles().on_error);
            let hover_bg = state_layer(on_error, c.error, Interaction::Hover);
            let press_bg = state_layer(on_error, c.error, Interaction::Press);

            let btn = div()
                .id(retry_id.clone())
                .block_mouse_except_scroll()
                .when(squashing.is_some(), |d| d.size_full())
                .when(squashing.is_none(), |d| d.h(px(RETRY_HEIGHT)))
                .flex_none()
                .px(px(10.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(c.error)
                .text_color(on_error)
                .font_family(ty.ui_family)
                .text_size(px(ty.ui_size_sm))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .when(self.disabled, |d| d.opacity(DISABLED_OPACITY))
                .when(enabled, |d| {
                    d.cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .active(move |s| s.bg(press_bg))
                })
                .child(self.retry_label);

            let mut btn = layout_probe::mark(btn, BoxKind::Widget, retry_id.to_string(), false);
            if enabled {
                btn = btn.on_click(move |ev, window, cx| on_retry(ev, window, cx));
            }
            let finalized = finalize_button(
                btn,
                &retry_id,
                focus,
                Radius::FULL,
                self.theme.focus_ring(),
                enabled,
                ps_entity,
                ps_val,
                squashing,
                window,
            );
            Some(enter_with(
                finalized,
                Enter::Soft,
                None,
                0,
                RETRY_ENTER_STAGGER,
                self.changed_at,
            ))
        } else {
            None
        };

        let has_retry = retry_el.is_some();
        let pill_bg = if is_error {
            mix_rgba(c.error, c.surface_3, 0.12)
        } else {
            c.surface_3
        };

        let time_key = ElementId::NamedChild(
            Box::new(self.id.clone()),
            SharedString::new_static("save-time-roll"),
        );
        let time_color = c.muted;
        let time_size = ty.ui_size_sm;
        let time_entity = window.use_keyed_state(time_key, cx, |_, _| SaveTimeState {
            rolling: make_time_rolling(
                time_text.as_ref().map_or("", |t| t.as_ref()),
                ty.ui_family,
                time_size,
                time_color,
            ),
            last_phase_saved: is_saved,
            color_bits: rgba_bits(time_color),
            size_bits: time_size.to_bits(),
        });

        let at = motion::now();
        let time_rolling_el = time_entity.update(cx, |st, _| {
            let color_bits = rgba_bits(time_color);
            let size_bits = time_size.to_bits();
            if st.color_bits != color_bits || st.size_bits != size_bits {
                st.color_bits = color_bits;
                st.size_bits = size_bits;
                st.rolling = make_time_rolling(
                    time_text.as_ref().map_or("", |t| t.as_ref()),
                    ty.ui_family,
                    time_size,
                    time_color,
                );
            }
            match &time_text {
                Some(next_time) if is_saved => {
                    if !st.last_phase_saved || st.rolling.text().is_empty() {
                        st.rolling.jump_to(next_time.as_ref());
                    } else if st.rolling.text() != next_time.as_ref() {
                        st.rolling.set(next_time.as_ref());
                    }
                }
                _ => {
                    st.rolling.jump_to("");
                }
            }
            st.last_phase_saved = is_saved;
            st.rolling
                .is_rolling_at(at)
                .then(|| st.rolling.element(window))
        });

        let time_el = time_text.map(|txt| {
            let content = match time_rolling_el {
                Some(el) => el.into_any_element(),
                None => div()
                    .whitespace_nowrap()
                    .text_size(px(time_size))
                    .line_height(px(16.0))
                    .text_color(time_color)
                    .child(txt)
                    .into_any_element(),
            };
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .whitespace_nowrap()
                        .text_size(px(time_size))
                        .line_height(px(16.0))
                        .text_color(Rgba {
                            a: time_color.a * 0.7,
                            ..time_color
                        })
                        .child("·"),
                )
                .child(content)
        });

        let label_el = (!label.is_empty()).then(|| {
            enter_with(
                div()
                    .whitespace_nowrap()
                    .text_color(label_color)
                    .child(label),
                Enter::Soft,
                None,
                0,
                SAVE_ENTER_STAGGER,
                self.changed_at,
            )
        });

        let ring_el = is_saved.then(|| {
            ring_pulse(
                self.changed_at,
                Rgba {
                    a: 0.40,
                    ..c.success
                },
            )
            .rounded_full()
        });

        let pill = div()
            .id(self.id.clone())
            .relative()
            .h(px(PILL_HEIGHT))
            .flex_none()
            .pl(px(10.0))
            .pr(px(if has_retry { 4.0 } else { 10.0 }))
            .rounded_full()
            .bg(pill_bg)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .font_family(ty.ui_family)
            .text_size(px(ty.ui_size_md))
            .font_weight(FontWeight::MEDIUM)
            .children(ring_el)
            .child(icon_el)
            .children(label_el)
            .children(time_el)
            .children(retry_el);

        let marked = layout_probe::mark(pill, BoxKind::Widget, self.id.to_string(), false);
        if is_error {
            shake(marked, self.changed_at, SHAKE_AMPLITUDE).into_any_element()
        } else {
            marked.into_any_element()
        }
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
    use crate::motion;
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
    };
    use crate::testing::{self, press};

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    struct SaveHost {
        phase: SavePhase,
        changed_at: Option<Instant>,
        disabled: bool,
        with_retry: bool,
        retries: Rc<Cell<u32>>,
    }

    impl Render for SaveHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            let retries = self.retries.clone();
            let mut status = SaveStatus::new("save", &theme, self.phase.clone())
                .changed_at(self.changed_at)
                .disabled(self.disabled);
            if self.with_retry {
                status = status.on_retry(move |_, _, _| {
                    retries.set(retries.get() + 1);
                });
            }
            mark(
                div().w(px(460.0)).p(px(16.0)).child(status),
                BoxKind::Region,
                "save-root",
                false,
            )
        }
    }

    #[test]
    fn saving_pulse_follows_the_engine() {
        assert_eq!(saving_pulse_at(0.0), (0.4, 1.0));
        let (o, s) = saving_pulse_at(0.5);
        assert!((o - 1.0).abs() < 1e-5 && (s - 1.1).abs() < 1e-5);
        assert!((saving_pulse_at(0.25).0 - saving_pulse_at(0.75).0).abs() < 1e-5);
    }

    #[test]
    fn phase_constructors_and_default() {
        assert_eq!(SavePhase::default(), SavePhase::Idle);
        assert_eq!(SavePhase::saved(), SavePhase::Saved(None));
        assert_eq!(
            SavePhase::saved_label("Guardado · ahora"),
            SavePhase::Saved(Some("Guardado · ahora".into()))
        );
        assert_eq!(SavePhase::error(), SavePhase::Error(None));
        assert_eq!(
            SavePhase::error_label("Sin red"),
            SavePhase::Error(Some("Sin red".into()))
        );
    }

    #[gpui::test]
    fn all_phases_idle_at_rest_and_saved_settles_after_ring_pulse(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let retries = Rc::new(Cell::new(0));
        let (view, vcx) = testing::open_window(cx, |_, _| SaveHost {
            phase: SavePhase::Idle,
            changed_at: None,
            disabled: false,
            with_retry: true,
            retries: retries.clone(),
        });
        assert_idle(vcx);

        // Dirty at rest -> 0 frames.
        view.update(vcx, |h, cx| {
            h.phase = SavePhase::Dirty;
            h.changed_at = None;
            cx.notify();
        });
        assert_idle(vcx);

        // Error at rest -> 0 frames.
        view.update(vcx, |h, cx| {
            h.phase = SavePhase::error_label("Fallo de red");
            h.changed_at = None;
            cx.notify();
        });
        assert_idle(vcx);

        // Error with changed_at: shakes for 500 ms + retry entrance (350 ms), then 0 frames.
        let t_err = motion::now();
        view.update(vcx, |h, cx| {
            h.phase = SavePhase::error_label("Sin red");
            h.changed_at = Some(t_err);
            cx.notify();
        });
        let err_probe = FrameProbe::start();
        render_frame(vcx);
        assert!(err_probe.requested() > 0);
        advance(motion::SHAKE_DURATION);
        render_frame(vcx);
        assert_idle(vcx);

        // Saved with changed_at: AnimatedCheck (300 ms) + ring_pulse (1000 ms), then 0 frames.
        let t0 = motion::now();
        view.update(vcx, |h, cx| {
            h.phase = SavePhase::saved_label("Guardado · ahora");
            h.changed_at = Some(t0);
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);

        advance(ms(500));
        let mid_probe = FrameProbe::start();
        render_frame(vcx);
        assert!(mid_probe.requested() > 0);

        advance(motion::RING_PULSE_DURATION - ms(500));
        render_frame(vcx);
        assert_idle(vcx);

        // Updating relative time in Saved triggers RollingText (400 ms) and settles to 0 frames.
        view.update(vcx, |h, cx| {
            h.phase = SavePhase::saved_label("Guardado · hace 5 s");
            h.changed_at = None;
            cx.notify();
        });
        let roll_probe = FrameProbe::start();
        render_frame(vcx);
        assert!(roll_probe.requested() > 0, "time change should roll digits");
        advance(TIME_ROLL_DURATION);
        render_frame(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn saving_and_saved_under_reduced_motion_request_zero_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let t0 = motion::now();
        let (view, vcx) = testing::open_window(cx, |_, _| SaveHost {
            phase: SavePhase::Saving,
            changed_at: Some(t0),
            disabled: false,
            with_retry: false,
            retries: Rc::new(Cell::new(0)),
        });
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.phase = SavePhase::saved();
            h.changed_at = Some(motion::now());
            cx.notify();
        });
        assert_idle(vcx);
    }

    #[gpui::test]
    fn retry_works_via_click_and_keyboard_and_respects_disabled(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let retries = Rc::new(Cell::new(0));
        let (view, vcx) = testing::open_window(cx, |_, _| SaveHost {
            phase: SavePhase::Error(None),
            changed_at: None,
            disabled: false,
            with_retry: true,
            retries: retries.clone(),
        });

        testing::click_id(vcx, "save-retry");
        assert_eq!(retries.get(), 1);

        press(vcx, "tab enter");
        assert_eq!(retries.get(), 2);

        press(vcx, "space");
        assert_eq!(retries.get(), 3);

        view.update(vcx, |h, cx| {
            h.disabled = true;
            cx.notify();
        });
        render_frame(vcx);
        testing::click_id(vcx, "save-retry");
        assert_eq!(retries.get(), 3);
    }

    #[gpui::test]
    fn layout_audit_passes_across_phases(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let retries = Rc::new(Cell::new(0));
        let (view, vcx) = testing::open_window(cx, |_, _| SaveHost {
            phase: SavePhase::Error(None),
            changed_at: None,
            disabled: false,
            with_retry: true,
            retries,
        });

        for phase in [
            SavePhase::Idle,
            SavePhase::Dirty,
            SavePhase::Saving,
            SavePhase::saved_label("Guardado · ahora"),
            SavePhase::Error(None),
        ] {
            view.update(vcx, |h, cx| {
                h.phase = phase;
                cx.notify();
            });
            for w in [320.0_f32, 480.0_f32] {
                let frame = measure(vcx, w, 200.0);
                assert!(frame.settled, "layout did not settle at {w}");
                let mut bad = Vec::new();
                let at = |what: &str| format!("w={w}: {what}");
                check_texts(&at, &frame.texts, true, &mut bad);
                audit_scene(&at, &frame, "save-root", &["save-root"], &mut bad);
                assert!(bad.is_empty(), "{bad:?}");
            }
        }
    }
}
