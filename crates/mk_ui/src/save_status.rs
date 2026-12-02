//! `SaveStatus` and `SavePhase`: compact autosave status pill with per-phase icon, animated
//! confirmation check (`AnimatedCheck`), inline retry button on error, and zero idle frames.
//!
//! Parity with web `save-status` (`@yewdiel21/motion-kit`):
//! - Five phases: `Idle` (`Icon::CheckCircle` muted), `Dirty` (8 px warning dot), `Saving`
//!   (`Spinner` in `accent`), `Saved` (`AnimatedCheck` in `success`), and `Error` (`Icon::Alert` +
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

use crate::animated_check::{ANIMATED_CHECK_DURATION, AnimatedCheck};
use crate::button::{ClickFn, finalize_button, is_squashing, press_state};
use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::list::Spinner;
use crate::motion::{DISABLED_OPACITY, Enter, Interaction, Stagger, enter_with, state_layer};

const PILL_HEIGHT: f32 = 30.0;
const RETRY_HEIGHT: f32 = 22.0;
const ICON_SIZE: f32 = 16.0;
const DIRTY_DOT_SIZE: f32 = 8.0;
const SAVE_ENTER_STAGGER: Stagger =
    Stagger::new(ANIMATED_CHECK_DURATION, Duration::ZERO, Duration::ZERO);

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

    fn resolve_label(&self) -> SharedString {
        match &self.phase {
            SavePhase::Idle => self.idle_label.clone(),
            SavePhase::Dirty => self.dirty_label.clone(),
            SavePhase::Saving => self.saving_label.clone(),
            SavePhase::Saved(Some(custom)) => custom.clone(),
            SavePhase::Saved(None) => self.saved_label.clone(),
            SavePhase::Error(Some(custom)) => custom.clone(),
            SavePhase::Error(None) => self.error_label.clone(),
        }
    }
}

impl RenderOnce for SaveStatus {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let label = self.resolve_label();
        let is_error = matches!(self.phase, SavePhase::Error(_));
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
            SavePhase::Saving => Spinner::new(c.accent).into_any_element(),
            SavePhase::Saved(_) => AnimatedCheck::new(c.success.into())
                .size(px(ICON_SIZE))
                .animate_from(self.changed_at)
                .into_any_element(),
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
                .occlude()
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
                SAVE_ENTER_STAGGER,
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

        let pill = div()
            .id(self.id.clone())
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
            .child(icon_el)
            .children(label_el)
            .children(retry_el);

        layout_probe::mark(pill, BoxKind::Widget, self.id.to_string(), false)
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
    fn all_phases_idle_at_rest_and_saved_settles_after_300ms(cx: &mut TestAppContext) {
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

        // Saved with changed_at: animates for 300 ms, then 0 frames at rest.
        let t0 = motion::now();
        view.update(vcx, |h, cx| {
            h.phase = SavePhase::saved_label("Guardado · ahora");
            h.changed_at = Some(t0);
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);

        advance(ms(150));
        let mid_probe = FrameProbe::start();
        render_frame(vcx);
        assert!(mid_probe.requested() > 0);

        advance(ms(150));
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
