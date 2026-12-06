//! `AsyncState` and `AsyncPhase`: wrapper for the four states of asynchronous data (`Loading`,
//! `Ready`, `Empty`, `Error`) with smooth height and opacity transition (`300 ms`,
//! `ease::SIGNATURE`) and zero frames at rest.
//!
//! Parity with web `async-state` (`@yewdiel21/motion-kit`):
//! - Four phases: [`AsyncPhase::Loading`] (skeleton blocks in `surface_2` by default),
//!   [`AsyncPhase::Ready`] (content), [`AsyncPhase::Empty`] (`EmptyState::new(theme, "Sin datos")`
//!   by default), and [`AsyncPhase::Error`] (`Icon::Alert`, message, and optional retry button).
//! - Interruptible transition over [`ASYNC_TRANSITION_DURATION`] (`300 ms`, `ease::SIGNATURE`):
//!   measures the content height in `prepaint` with `window.use_keyed_state`, interpolates from the
//!   previous visual height to the new natural height, and fades opacity `0.25 -> 1.0`.
//! - Once settled (`>= duration`), when `changed_at` is `None`, or under
//!   [`reduced_motion`](crate::reduced_motion), the wrapper stops fixing height (natural reflow)
//!   and requests **0 frames at rest**.
//!
//! ```ignore
//! AsyncState::new("feed-state", &theme, self.phase)
//!     .changed_at(self.changed_at)
//!     .ready(div().child("Contenido cargado"))
//!     .error_message("No se pudo cargar el feed.")
//!     .on_retry(cx.listener(|this, _, _, cx| {
//!         this.reload(cx);
//!     }))
//! ```

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ClickEvent, ElementId, FontWeight, IntoElement, ParentElement, Pixels,
    RenderOnce, SharedString, Window, canvas, div, prelude::*, px, relative,
};
use mk_icons::{Icon, icon};
use mk_theme::{Radius, Theme, rgb};

use crate::button::{ClickFn, finalize_button, is_squashing, press_state};
use crate::empty_state::EmptyState;
use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::motion::{self, DISABLED_OPACITY, Interaction, state_layer};

/// Default transition duration when switching [`AsyncPhase`] (`300 ms`, matching web
/// `async-state`).
pub const ASYNC_TRANSITION_DURATION: Duration = Duration::from_millis(300);

const RETRY_HEIGHT: f32 = 30.0;
const START_OPACITY: f32 = 0.25;

/// Asynchronous lifecycle phase rendered by [`AsyncState`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AsyncPhase {
    /// Data is currently loading (shows skeleton blocks by default).
    #[default]
    Loading,
    /// Data loaded successfully and is non-empty.
    Ready,
    /// Data loaded successfully with no items to show.
    Empty,
    /// Loading failed (shows error state and optional retry action).
    Error,
}

/// Eased transition progress in `0.0..=1.0` at `at` on `ease::SIGNATURE`.
///
/// Returns `1.0` when `changed_at` is `None`, [`motion::reduced_motion()`] is `true`, `duration`
/// is zero, or `at` has reached `changed_at + duration`.
///
/// ```
/// use std::time::{Duration, Instant};
/// use mk_ui::async_state::{ASYNC_TRANSITION_DURATION, async_transition_at};
///
/// let t0 = Instant::now();
/// assert_eq!(async_transition_at(None, ASYNC_TRANSITION_DURATION, t0), 1.0);
/// assert_eq!(
///     async_transition_at(Some(t0), ASYNC_TRANSITION_DURATION, t0 + ASYNC_TRANSITION_DURATION),
///     1.0
/// );
/// ```
pub fn async_transition_at(changed_at: Option<Instant>, duration: Duration, at: Instant) -> f32 {
    if motion::reduced_motion() || duration.is_zero() {
        return 1.0;
    }
    let Some(start) = changed_at else {
        return 1.0;
    };
    let linear = motion::progress(start, duration, at);
    if linear >= 1.0 {
        1.0
    } else {
        motion::ease::SIGNATURE.solve(linear).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy, Default)]
struct AsyncStateMeasure {
    last_phase: Option<AsyncPhase>,
    from_height: Option<Pixels>,
    current_height: Option<Pixels>,
    settled_height: Option<Pixels>,
    last_visual_height: Option<Pixels>,
    auto_changed_at: Option<Instant>,
}

struct DefaultErrorSpec<'a> {
    theme: Theme,
    id: &'a ElementId,
    retry_id: Option<ElementId>,
    message: SharedString,
    retry_label: SharedString,
    disabled: bool,
    focusable: bool,
    on_retry: Option<ClickFn>,
}

/// Container that renders one of four asynchronous phases ([`AsyncPhase`]) with smooth height
/// and opacity transitions and zero idle frames at rest.
#[derive(IntoElement)]
pub struct AsyncState {
    id: ElementId,
    theme: Theme,
    phase: AsyncPhase,
    changed_at: Option<Instant>,
    changed_at_set: bool,
    duration: Duration,
    loading: Option<AnyElement>,
    ready: Option<AnyElement>,
    empty: Option<AnyElement>,
    error: Option<AnyElement>,
    error_message: SharedString,
    retry_label: SharedString,
    retry_id: Option<ElementId>,
    disabled: bool,
    focusable: bool,
    on_retry: Option<ClickFn>,
}

impl AsyncState {
    /// Creates an [`AsyncState`] container showing `phase`.
    pub fn new(id: impl Into<ElementId>, theme: &Theme, phase: AsyncPhase) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            phase,
            changed_at: None,
            changed_at_set: false,
            duration: ASYNC_TRANSITION_DURATION,
            loading: None,
            ready: None,
            empty: None,
            error: None,
            error_message: SharedString::new_static("No se pudo cargar el contenido."),
            retry_label: SharedString::new_static("Reintentar"),
            retry_id: None,
            disabled: false,
            focusable: true,
            on_retry: None,
        }
    }

    /// Timestamp (`motion::now()`) of the latest phase change.
    ///
    /// Pass `Some(motion::now())` when updating `phase` to drive the transition, or `None` to
    /// settle immediately without animation. When omitted, [`AsyncState`] starts the transition
    /// automatically whenever `phase` changes between renders.
    pub fn changed_at(mut self, changed_at: Option<Instant>) -> Self {
        self.changed_at = changed_at;
        self.changed_at_set = true;
        self
    }

    /// Transition duration (default [`ASYNC_TRANSITION_DURATION`] = `300 ms`).
    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = duration;
        self
    }

    /// Custom element shown during [`AsyncPhase::Loading`] (defaults to `surface_2` skeleton
    /// blocks).
    pub fn loading(mut self, loading: impl IntoElement) -> Self {
        self.loading = Some(loading.into_any_element());
        self
    }

    /// Content element shown during [`AsyncPhase::Ready`].
    pub fn ready(mut self, ready: impl IntoElement) -> Self {
        self.ready = Some(ready.into_any_element());
        self
    }

    /// Custom element shown during [`AsyncPhase::Empty`] (defaults to
    /// `EmptyState::new(theme, "Sin datos")`).
    pub fn empty(mut self, empty: impl IntoElement) -> Self {
        self.empty = Some(empty.into_any_element());
        self
    }

    /// Custom element shown during [`AsyncPhase::Error`] (replaces the default alert + retry
    /// layout).
    pub fn error(mut self, error: impl IntoElement) -> Self {
        self.error = Some(error.into_any_element());
        self
    }

    /// Message displayed by the default [`AsyncPhase::Error`] panel.
    pub fn error_message(mut self, message: impl Into<SharedString>) -> Self {
        self.error_message = message.into();
        self
    }

    /// Label for the default error panel's retry button (default `"Reintentar"`).
    pub fn retry_label(mut self, label: impl Into<SharedString>) -> Self {
        self.retry_label = label.into();
        self
    }

    /// Explicit element id for the default error panel's retry button (defaults to `"{id}-retry"`).
    pub fn retry_id(mut self, id: impl Into<ElementId>) -> Self {
        self.retry_id = Some(id.into());
        self
    }

    /// Disables the retry button in the default error panel (`DISABLED_OPACITY`, inert,
    /// non-focusable).
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Controls whether the retry button is a keyboard tab stop (on by default).
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Handler invoked when the default error panel's retry button is activated via click,
    /// `Enter`, or `Space`.
    pub fn on_retry(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_retry = Some(Box::new(f));
        self
    }

    fn default_loading(theme: Theme) -> AnyElement {
        let c = theme.colors;
        div()
            .w_full()
            .py(px(12.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .w(relative(0.42))
                    .h(px(14.0))
                    .rounded(px(6.0))
                    .bg(c.surface_2),
            )
            .child(div().w_full().h(px(12.0)).rounded(px(6.0)).bg(c.surface_2))
            .child(
                div()
                    .w(relative(0.72))
                    .h(px(12.0))
                    .rounded(px(6.0))
                    .bg(c.surface_2),
            )
            .into_any_element()
    }

    fn default_error(spec: DefaultErrorSpec<'_>, window: &mut Window, cx: &mut App) -> AnyElement {
        let DefaultErrorSpec {
            theme,
            id,
            retry_id,
            message,
            retry_label,
            disabled,
            focusable,
            on_retry,
        } = spec;
        let c = theme.colors;
        let ty = theme.typography;
        let retry_btn = on_retry.map(|cb| {
            let btn_id = retry_id.unwrap_or_else(|| {
                ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("retry"))
            });
            let enabled = !disabled;
            let focus = (enabled && focusable).then(|| focus::handle(window, cx, &btn_id));
            let ps_entity = press_state(window, cx, &btn_id);
            let ps_val = *ps_entity.read(cx);
            let squashing = is_squashing(ps_val, enabled);

            let on_error = rgb(theme.mk_roles().on_error);
            let hover_bg = state_layer(on_error, c.error, Interaction::Hover);
            let press_bg = state_layer(on_error, c.error, Interaction::Press);

            let btn = div()
                .id(btn_id.clone())
                .block_mouse_except_scroll()
                .when(squashing.is_some(), |d| d.size_full())
                .when(squashing.is_none(), |d| d.h(px(RETRY_HEIGHT)))
                .flex_none()
                .px(px(14.0))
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
                .when(disabled, |d| d.opacity(DISABLED_OPACITY))
                .when(enabled, |d| {
                    d.cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .active(move |s| s.bg(press_bg))
                })
                .child(retry_label);

            let mut btn = layout_probe::mark(btn, BoxKind::Widget, btn_id.to_string(), false);
            if enabled {
                btn = btn.on_click(move |ev, window, cx| cb(ev, window, cx));
            }
            finalize_button(
                btn,
                &btn_id,
                focus,
                Radius::FULL,
                theme.focus_ring(),
                enabled,
                ps_entity,
                ps_val,
                squashing,
                window,
            )
        });

        div()
            .w_full()
            .py(px(20.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .font_family(ty.ui_family)
            .child(div().pb(px(4.0)).child(icon(Icon::Alert, 24.0, c.error)))
            .child(
                div()
                    .px(px(12.0))
                    .max_w(px(360.0))
                    .text_size(px(ty.ui_size_md))
                    .line_height(px(20.0))
                    .text_color(c.text)
                    .text_center()
                    .child(message),
            )
            .when_some(retry_btn, |d, btn| {
                d.child(div().pt(px(6.0)).flex().justify_center().child(btn))
            })
            .into_any_element()
    }
}

impl RenderOnce for AsyncState {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let at = motion::now();
        let id = self.id.clone();
        let state_id = ElementId::NamedChild(
            Box::new(id.clone()),
            SharedString::new_static("async-state"),
        );
        let state_entity =
            window.use_keyed_state(state_id, cx, |_, _| AsyncStateMeasure::default());

        let dur = self.duration;
        let phase = self.phase;
        let changed_at_set = self.changed_at_set;
        let explicit_changed_at = self.changed_at;

        let (p, running, visual_h) = state_entity.update(cx, |st, _| {
            let eff = if changed_at_set {
                if st.last_phase != Some(phase) {
                    st.from_height = st
                        .last_visual_height
                        .or(st.settled_height)
                        .or(st.current_height);
                    st.current_height = None;
                    st.last_phase = Some(phase);
                }
                st.auto_changed_at = None;
                explicit_changed_at
            } else {
                match st.last_phase {
                    None => {
                        st.last_phase = Some(phase);
                        st.auto_changed_at = None;
                    }
                    Some(prev) if prev != phase => {
                        st.from_height = st
                            .last_visual_height
                            .or(st.settled_height)
                            .or(st.current_height);
                        st.current_height = None;
                        st.last_phase = Some(phase);
                        st.auto_changed_at = Some(at);
                    }
                    Some(_) => {
                        if let Some(started) = st.auto_changed_at
                            && motion::progress(started, dur, at) >= 1.0
                        {
                            st.auto_changed_at = None;
                        }
                    }
                }
                st.auto_changed_at
            };

            let p = async_transition_at(eff, dur, at);
            let running = !motion::reduced_motion()
                && !dur.is_zero()
                && eff.is_some_and(|s| motion::progress(s, dur, at) < 1.0);

            let visual_h = if running {
                let h = match (st.from_height, st.current_height) {
                    (Some(from), Some(to)) => {
                        let f = f32::from(from);
                        let t = f32::from(to);
                        Some(px((f + (t - f) * p).max(0.0)))
                    }
                    (Some(from), None) => Some(from),
                    (None, Some(_)) | (None, None) => None,
                };
                st.last_visual_height = h;
                h
            } else {
                st.from_height = None;
                st.last_visual_height = st.current_height.or(st.settled_height);
                None
            };

            (p, running, visual_h)
        });

        if running {
            motion::request_frame(window);
        }

        let panel = match phase {
            AsyncPhase::Loading => self
                .loading
                .unwrap_or_else(|| Self::default_loading(self.theme)),
            AsyncPhase::Ready => self
                .ready
                .unwrap_or_else(|| div().w_full().into_any_element()),
            AsyncPhase::Empty => self
                .empty
                .unwrap_or_else(|| EmptyState::new(&self.theme, "Sin datos").into_any_element()),
            AsyncPhase::Error => self.error.unwrap_or_else(|| {
                Self::default_error(
                    DefaultErrorSpec {
                        theme: self.theme,
                        id: &id,
                        retry_id: self.retry_id,
                        message: self.error_message,
                        retry_label: self.retry_label,
                        disabled: self.disabled,
                        focusable: self.focusable,
                        on_retry: self.on_retry,
                    },
                    window,
                    cx,
                )
            }),
        };

        let ps = state_entity;
        let measure = canvas(
            move |bounds, _, cx| {
                ps.update(cx, |s, _| {
                    s.current_height = Some(bounds.size.height);
                    if !running {
                        s.settled_height = Some(bounds.size.height);
                        s.last_visual_height = Some(bounds.size.height);
                    }
                });
            },
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let inner = div()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .when(running, |d| {
                d.flex_none()
                    .opacity(START_OPACITY + (1.0 - START_OPACITY) * p)
            })
            .child(panel)
            .child(measure);

        div()
            .id(id)
            .w_full()
            .flex()
            .flex_col()
            .when(running, |d| {
                d.overflow_hidden().when_some(visual_h, |d, h| d.h(h))
            })
            .child(inner)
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
    fn async_transition_at_follows_signature_and_bounds() {
        let _r = reduced_motion_override(false);
        let t0 = motion::now();

        assert_eq!(
            async_transition_at(None, ASYNC_TRANSITION_DURATION, t0),
            1.0
        );
        assert_eq!(async_transition_at(Some(t0), Duration::ZERO, t0), 1.0);
        assert_eq!(
            async_transition_at(Some(t0), ASYNC_TRANSITION_DURATION, t0),
            0.0
        );

        let mid = async_transition_at(Some(t0), ASYNC_TRANSITION_DURATION, t0 + ms(150));
        assert!(mid > 0.4 && mid < 1.0, "mid={mid}");

        assert_eq!(
            async_transition_at(
                Some(t0),
                ASYNC_TRANSITION_DURATION,
                t0 + ASYNC_TRANSITION_DURATION
            ),
            1.0
        );
        assert_eq!(
            async_transition_at(Some(t0), ASYNC_TRANSITION_DURATION, t0 + ms(500)),
            1.0
        );
    }

    #[test]
    fn reduced_motion_snaps_async_transition_at_once() {
        let _r = reduced_motion_override(true);
        let t0 = motion::now();
        assert_eq!(
            async_transition_at(Some(t0), ASYNC_TRANSITION_DURATION, t0),
            1.0
        );
    }

    struct AsyncHost {
        phase: AsyncPhase,
        changed_at: Option<Instant>,
        disabled: bool,
        retries: Rc<Cell<u32>>,
    }

    impl Render for AsyncHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            let retries = self.retries.clone();
            let ready = div()
                .w_full()
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().text_color(theme.colors.text).child("Resumen listo"))
                .child(
                    div()
                        .h(px(140.0))
                        .rounded(px(8.0))
                        .bg(theme.colors.surface_2),
                );

            let widget = AsyncState::new("async", &theme, self.phase)
                .changed_at(self.changed_at)
                .ready(ready)
                .error_message("No se pudo conectar con el servidor.")
                .disabled(self.disabled)
                .on_retry(move |_, _, _| {
                    retries.set(retries.get() + 1);
                });

            mark(
                div()
                    .w(px(460.0))
                    .p(px(16.0))
                    .debug_selector(|| "async-root".to_string())
                    .child(widget),
                BoxKind::Region,
                "async-root",
                false,
            )
        }
    }

    #[gpui::test]
    fn transitions_height_and_settles_with_zero_idle_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let retries = Rc::new(Cell::new(0));
        let (view, vcx) = testing::open_window(cx, |_, _| AsyncHost {
            phase: AsyncPhase::Loading,
            changed_at: None,
            disabled: false,
            retries,
        });
        assert_idle(vcx);
        let loading_h = f32::from(testing::bounds_of(vcx, "async-root").unwrap().size.height);

        // Switch from shorter Loading to taller Ready.
        let t0 = motion::now();
        view.update(vcx, |h, cx| {
            h.phase = AsyncPhase::Ready;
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
        let mid_h = f32::from(testing::bounds_of(vcx, "async-root").unwrap().size.height);

        settle(vcx);
        assert_idle(vcx);
        let ready_h = f32::from(testing::bounds_of(vcx, "async-root").unwrap().size.height);
        assert!(
            mid_h > loading_h + 1.0 && mid_h < ready_h - 1.0,
            "loading={loading_h}, mid={mid_h}, ready={ready_h}"
        );

        // Empty and Error also settle cleanly with 0 frames at rest.
        view.update(vcx, |h, cx| {
            h.phase = AsyncPhase::Empty;
            h.changed_at = Some(motion::now());
            cx.notify();
        });
        settle(vcx);
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.phase = AsyncPhase::Error;
            h.changed_at = Some(motion::now());
            cx.notify();
        });
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_skips_frames_and_snaps_immediately(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (view, vcx) = testing::open_window(cx, |_, _| AsyncHost {
            phase: AsyncPhase::Loading,
            changed_at: None,
            disabled: false,
            retries: Rc::new(Cell::new(0)),
        });
        assert_idle(vcx);

        let probe = FrameProbe::start();
        view.update(vcx, |h, cx| {
            h.phase = AsyncPhase::Ready;
            h.changed_at = Some(motion::now());
            cx.notify();
        });
        render_frame(vcx);
        probe.assert_none("reduced motion must not request animation frames");
        assert_idle(vcx);
    }

    #[gpui::test]
    fn error_retry_click_keyboard_and_disabled(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let retries = Rc::new(Cell::new(0));
        let (view, vcx) = testing::open_window(cx, |_, _| AsyncHost {
            phase: AsyncPhase::Error,
            changed_at: None,
            disabled: false,
            retries: retries.clone(),
        });

        testing::click_id(vcx, "async-retry");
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
        testing::click_id(vcx, "async-retry");
        assert_eq!(retries.get(), 3);
    }

    #[gpui::test]
    fn layout_audit_passes_across_all_four_phases(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = testing::open_window(cx, |_, _| AsyncHost {
            phase: AsyncPhase::Loading,
            changed_at: None,
            disabled: false,
            retries: Rc::new(Cell::new(0)),
        });

        for phase in [
            AsyncPhase::Loading,
            AsyncPhase::Ready,
            AsyncPhase::Empty,
            AsyncPhase::Error,
        ] {
            view.update(vcx, |h, cx| {
                h.phase = phase;
                cx.notify();
            });
            for w in [320.0_f32, 480.0_f32] {
                let frame = measure(vcx, w, 400.0);
                assert!(frame.settled, "layout did not settle at {w}");
                let mut bad = Vec::new();
                let at = |what: &str| format!("w={w}: {what}");
                check_texts(&at, &frame.texts, true, &mut bad);
                audit_scene(&at, &frame, "async-root", &["async-root"], &mut bad);
                assert!(bad.is_empty(), "{bad:?}");
            }
        }
    }
}
