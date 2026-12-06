//! Copy-to-clipboard button with check feedback and one-shot revert timer support: the web
//! code-block copy button (`components/code-block`). At rest it is a translucent `text` 8 % pill
//! (14 % on hover); copied, it inverts to `text` / `bg` (colours fade 0.2 s), the check pops in
//! (scale .4 -> 1, 0.4 s `POP`, `code-block.css:247`) and the button springs to its new width
//! (0.45 s `PLAYFUL`, `code-block/engine.ts:176`). The feedback lasts 2 s (`FEEDBACK_MS`). The
//! check's `rotate(-20deg)` / `blur(6px)` entrance is not reproduced (GPUI).

use std::time::{Duration, Instant};

use gpui::{
    App, ClipboardItem, Context, ElementId, IntoElement, RenderOnce, Rgba, SharedString, Window,
    div, prelude::*, px,
};
use mk_icons::{Icon, icon};
use mk_theme::{Radius, Theme};

use crate::animated_check::AnimatedCheck;
use crate::button::ButtonSize;
use crate::button::{button_typography, label_width};
use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{self, Tween, ease};
use crate::press_wiring::{BUTTON_HOLD_SCALE, ButtonRoot, Press};
use crate::tooltip::Tooltip;

/// How long [`CopyButton`] / [`CopyFeedback`] stay in the copied confirmation state
/// (`FEEDBACK_MS = 2000`, `code-block/engine.ts:44`).
pub const COPY_REVERT_DURATION: Duration = Duration::from_millis(2000);
/// The width spring between labels (`duration: 0.45, ease: EASE.playful`, `engine.ts:176`).
pub const COPY_WIDTH_DURATION: Duration = Duration::from_millis(450);
/// The check's pop (`animation: mk-code-check 0.4s cubic-bezier(.1,.8,0,1.1)`).
pub const COPY_CHECK_POP: Duration = Duration::from_millis(400);
/// Colour fade (`transition: background-color 0.2s ease, color 0.2s ease`).
pub(crate) const COPY_COLOR_DURATION: Duration = Duration::from_millis(200);

/// How far the colours are toward the copied look at `at` (`0` rest, `1` copied): they fade in
/// over [`COPY_COLOR_DURATION`] after the copy and fade back during the last
/// [`COPY_COLOR_DURATION`] of the feedback, so the button is at rest when it reverts.
pub(crate) fn copied_mix_at(copied_at: Instant, at: Instant) -> f32 {
    let fade = COPY_COLOR_DURATION;
    let e = at.saturating_duration_since(copied_at);
    if e >= COPY_REVERT_DURATION {
        return 0.0;
    }
    if motion::reduced_motion() {
        return 1.0;
    }
    let fade_in = motion::progress(copied_at, fade, at);
    let fade_out = motion::progress(copied_at + COPY_REVERT_DURATION - fade, fade, at);
    ease::FLOW.solve(fade_in) * (1.0 - ease::FLOW.solve(fade_out))
}

/// The check's pop at `at`: `(scale, opacity)` (`scale .4 -> 1`, `opacity 0 -> 1`, `POP`).
pub(crate) fn check_pop_at(copied_at: Option<Instant>, at: Instant) -> (f32, f32) {
    let Some(start) = copied_at else {
        return (1.0, 1.0);
    };
    let t = motion::progress(start, COPY_CHECK_POP, at);
    let e = ease::POP.solve(t);
    (0.4 + 0.6 * e, e.clamp(0.0, 1.0))
}

/// What the button keeps across frames: the colour fades and the width spring.
struct CopyAnim {
    width: Tween<f32>,
    label_key: Option<SharedString>,
}

type CopyFn = Box<dyn Fn(&mut Window, &mut App) + 'static>;

/// Lightweight state helper for views driving [`CopyButton`] feedback and automatic revert.
///
/// ```
/// use std::time::Duration;
/// use mk_ui::copy_button::{COPY_REVERT_DURATION, CopyFeedback};
///
/// let mut fb = CopyFeedback::default();
/// assert!(!fb.is_copied());
/// let t0 = fb.trigger();
/// assert!(fb.is_copied_at(t0));
/// assert!(!fb.is_copied_at(t0 + COPY_REVERT_DURATION));
/// fb.clear();
/// assert!(!fb.is_copied());
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct CopyFeedback {
    /// Timestamp of the last copy action (`None` when at rest).
    pub copied_at: Option<Instant>,
}

impl CopyFeedback {
    /// Records the copy timestamp using [`motion::now()`] and returns it.
    pub fn trigger(&mut self) -> Instant {
        let now = motion::now();
        self.copied_at = Some(now);
        now
    }

    /// Resets the feedback back to rest.
    pub fn clear(&mut self) {
        self.copied_at = None;
    }

    /// Whether the copied state is currently active at [`motion::now()`].
    pub fn is_copied(&self) -> bool {
        self.is_copied_at(motion::now())
    }

    /// Whether the copied state is active at `at` (`< COPY_REVERT_DURATION`).
    pub fn is_copied_at(&self, at: Instant) -> bool {
        self.copied_at
            .is_some_and(|t| at.saturating_duration_since(t) < COPY_REVERT_DURATION)
    }

    /// Triggers copied feedback and schedules a single one-shot wake-up after
    /// [`COPY_REVERT_DURATION`] so the entity re-renders back to idle with zero intermediate
    /// frames.
    pub fn schedule_revert<V: 'static>(&mut self, cx: &mut Context<V>) -> Instant {
        let started = self.trigger();
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPY_REVERT_DURATION).await;
            let _ = this.update(cx, |_, cx| {
                cx.notify();
            });
        })
        .detach();
        started
    }
}

/// Stateless copy-to-clipboard button that swaps `Icon::Copy` for [`AnimatedCheck`] on success.
///
/// Compact icon-only (`32 × 32` at [`ButtonSize::Md`]) by default, or icon + label with
/// `.label(...)`. Writes `text` to the system clipboard on click, `Enter`, or `Space`, and then
/// invokes [`CopyButton::on_copy`].
///
/// ```ignore
/// CopyButton::new("copy-cmd", &theme, "cargo test -p mk_ui")
///     .copied_at(feedback.copied_at)
///     .on_copy(move |_, cx| {
///         this.update(cx, |view, cx| {
///             view.feedback.schedule_revert(cx);
///         });
///     })
/// ```
#[derive(IntoElement)]
pub struct CopyButton {
    id: ElementId,
    theme: Theme,
    text: SharedString,
    copied_at: Option<Instant>,
    copied: bool,
    label: Option<SharedString>,
    copied_label: Option<SharedString>,
    size: ButtonSize,
    disabled: bool,
    focusable: bool,
    tooltip: Option<SharedString>,
    on_copy: Option<CopyFn>,
}

impl CopyButton {
    /// Creates a [`CopyButton`] that copies `text` when activated.
    pub fn new(id: impl Into<ElementId>, theme: &Theme, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            text: text.into(),
            copied_at: None,
            copied: false,
            label: None,
            copied_label: None,
            size: ButtonSize::Md,
            disabled: false,
            focusable: true,
            tooltip: None,
            on_copy: None,
        }
    }

    /// Timestamp of the last copy action; shows the copied check while elapsed time is under
    /// [`COPY_REVERT_DURATION`].
    #[must_use]
    pub fn copied_at(mut self, copied_at: impl Into<Option<Instant>>) -> Self {
        self.copied_at = copied_at.into();
        self
    }

    /// Static copied state shortcut for previews and tests (no draw-in frames).
    #[must_use]
    pub fn copied(mut self, copied: bool) -> Self {
        self.copied = copied;
        if !copied {
            self.copied_at = None;
        }
        self
    }

    /// Optional resting text label; without a label the button is a compact square/circle.
    #[must_use]
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Text label shown while in the copied state (defaults to `"Copiado"` when `.label(...)` is
    /// set and `.copied_label(...)` is omitted).
    #[must_use]
    pub fn copied_label(mut self, label: impl Into<SharedString>) -> Self {
        self.copied_label = Some(label.into());
        self
    }

    /// Size preset (`Sm` 28 px, `Md` 32 px default, `Lg` 40 px).
    #[must_use]
    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    /// Dimmed (`DISABLED_OPACITY`), inert, and not focusable.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus (tab stop + ring); on by default.
    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Optional hover tooltip.
    #[must_use]
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// Callback invoked after `text` is written to the clipboard on click, `Enter`, or `Space`.
    #[must_use]
    pub fn on_copy(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_copy = Some(Box::new(f));
        self
    }
}

impl RenderOnce for CopyButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let enabled = !self.disabled;
        let now = motion::now();

        let is_copied = match self.copied_at {
            Some(t) => now.saturating_duration_since(t) < COPY_REVERT_DURATION,
            None => self.copied,
        };

        let active_label = if is_copied {
            match (&self.label, &self.copied_label) {
                (_, Some(cl)) => Some(cl.clone()),
                (Some(_), None) => Some(SharedString::new_static("Copiado")),
                (None, None) => None,
            }
        } else {
            self.label.clone()
        };

        let (text_size, weight) = button_typography(&self.theme, self.size);
        let radius = self.size.radius();
        let ring_radius = match self.size {
            ButtonSize::Sm => Radius::SM,
            ButtonSize::Md | ButtonSize::Lg => self.size.height() / 2.0,
        };

        // `code-block.css:191,214,223`: `text` 8 % at rest (14 % hover); copied inverts.
        let mix = match self.copied_at {
            Some(at0) => {
                let m = copied_mix_at(at0, now);
                let e = now.saturating_duration_since(at0);
                let fading = e < COPY_COLOR_DURATION
                    || (e >= COPY_REVERT_DURATION - COPY_COLOR_DURATION
                        && e < COPY_REVERT_DURATION);
                if fading && !motion::reduced_motion() {
                    motion::request_frame(window);
                }
                m
            }
            None if self.copied => 1.0,
            None => 0.0,
        };
        let bg = motion::lerp(Rgba { a: 0.08, ..c.text }, c.text, mix);
        let fg = motion::lerp(c.text, c.bg, mix);
        let hover_bg = Rgba { a: 0.14, ..c.text };
        let natural_w = active_label.as_ref().map(|l| {
            (self.size.padding_x() * 2.0
                + 16.0
                + 6.0
                + label_width(window, &self.theme, self.size, l))
            .ceil()
        });
        let id = self.id;
        let focus = (enabled && self.focusable).then(|| focus::handle(window, cx, &id));
        let anim = window.use_keyed_state(
            ElementId::NamedChild(Box::new(id.clone()), "copy-anim".into()),
            cx,
            |_, _| CopyAnim {
                width: Tween::new(natural_w.unwrap_or(0.0)),
                label_key: active_label.clone(),
            },
        );
        let label_key = active_label.clone();
        let width = anim.update(cx, |a, _| {
            if let Some(w) = natural_w {
                if a.label_key != label_key && a.width.target() > 0.0 {
                    a.width.to(w, COPY_WIDTH_DURATION, ease::PLAYFUL);
                } else if a.label_key != label_key || a.width.target() <= 0.0 {
                    a.width.set(w);
                }
            }
            a.label_key = label_key;
            a.width.is_running().then(|| a.width.tick(window))
        });
        let press = Press::new(window, cx, &id, enabled).hold(BUTTON_HOLD_SCALE);
        let squashing = press.squashing();

        let glyph = if is_copied {
            let (scale, alpha) = check_pop_at(self.copied_at, now);
            if self
                .copied_at
                .is_some_and(|t| motion::progress(t, COPY_CHECK_POP, now) < 1.0)
            {
                motion::request_frame(window);
            }
            div()
                .size(px(16.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .opacity(alpha)
                        .child(AnimatedCheck::new(fg.into()).size(px(16.0 * scale))),
                )
                .into_any_element()
        } else {
            icon(Icon::Copy, 16.0, fg).into_any_element()
        };

        let probe_label = active_label
            .clone()
            .unwrap_or_else(|| SharedString::from(id.to_string()));

        let mut el = div()
            .id(id.clone())
            .block_mouse_except_scroll()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .when(squashing.is_some(), |d| d.size_full())
            .when(squashing.is_none() && active_label.is_none(), |d| {
                d.size(px(self.size.height()))
            })
            .when(squashing.is_none() && active_label.is_some(), |d| {
                d.h(px(self.size.height()))
            })
            .when_some(width.filter(|_| squashing.is_none()), |d, w| {
                d.w(px(w)).overflow_hidden()
            })
            .when(active_label.is_some(), |d| {
                d.px(px(self.size.padding_x())).gap(px(6.0))
            })
            .when(radius >= Radius::FULL, |d| d.rounded_full())
            .when(radius < Radius::FULL, |d| d.rounded(px(radius)))
            .bg(bg)
            .text_color(fg)
            .font_family(ty.ui_family)
            .text_size(px(text_size))
            .font_weight(weight)
            .when(self.disabled, |d| d.opacity(crate::DISABLED_OPACITY))
            .when(enabled, |d| {
                d.when(!is_copied, |d| {
                    d.cursor_pointer().hover(move |s| s.bg(hover_bg))
                })
                .when(is_copied, |d| d.cursor_pointer())
            })
            .child(glyph)
            .when_some(active_label, |d, lbl| {
                d.child(div().whitespace_nowrap().child(lbl))
            });

        el = mark(el, BoxKind::Widget, probe_label, false);

        if enabled {
            let text_to_copy = self.text;
            let on_copy = self.on_copy;
            el = el.on_click(move |_, window, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text_to_copy.to_string()));
                if let Some(cb) = &on_copy {
                    cb(window, cx);
                }
            });
        }

        if let Some(t) = self.tooltip {
            el = el.tooltip(Tooltip::text(&self.theme, t));
        }

        press.finish(
            el,
            ButtonRoot {
                id: &id,
                focus,
                ring_radius,
                ring_color: self.theme.focus_ring(),
            },
            window,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{bounds_of, click_id, open_window, press};

    fn clipboard(vcx: &mut gpui::VisualTestContext) -> Option<String> {
        vcx.update(|_, cx| cx.read_from_clipboard().and_then(|i| i.text()))
    }

    #[test]
    fn copy_feedback_tracks_duration_and_clear() {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();

        let mut fb = CopyFeedback::default();
        assert!(!fb.is_copied());
        let t0 = fb.trigger();
        assert_eq!(fb.copied_at, Some(t0));
        assert!(fb.is_copied());
        assert!(fb.is_copied_at(t0 + Duration::from_millis(1499)));
        assert!(!fb.is_copied_at(t0 + COPY_REVERT_DURATION));

        advance(COPY_REVERT_DURATION);
        assert!(!fb.is_copied());

        fb.trigger();
        assert!(fb.is_copied());
        fb.clear();
        assert!(!fb.is_copied());
    }

    struct Host {
        theme: Theme,
        feedback: CopyFeedback,
        hits: Rc<Cell<u32>>,
        disabled: bool,
        static_copied: bool,
        labeled: bool,
        size: ButtonSize,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let this = cx.entity();
            let hits = self.hits.clone();
            let mut btn = CopyButton::new("cp-main", &self.theme, "cargo test -p mk_ui")
                .size(self.size)
                .disabled(self.disabled)
                .copied_at(self.feedback.copied_at)
                .on_copy(move |_, cx| {
                    hits.set(hits.get() + 1);
                    this.update(cx, |h, cx| {
                        h.feedback.schedule_revert(cx);
                    });
                });
            if self.static_copied {
                btn = btn.copied(true);
            }
            if self.labeled {
                btn = btn.label("Copiar").copied_label("Copiado");
            }
            mark(
                div()
                    .w(px(320.0))
                    .p(px(16.0))
                    .flex()
                    .flex_row()
                    .gap(px(8.0))
                    .child(btn),
                BoxKind::Region,
                "root",
                false,
            )
        }
    }

    #[gpui::test]
    fn idle_at_rest_and_after_300ms_and_reverts_via_timer(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let hits = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            feedback: CopyFeedback::default(),
            hits,
            disabled: false,
            static_copied: false,
            labeled: false,
            size: ButtonSize::Md,
        });
        assert_idle(vcx);

        let rest_size = bounds_of(vcx, "cp-main").unwrap().size;
        assert!((f32::from(rest_size.width) - 32.0).abs() < 0.5);
        assert!((f32::from(rest_size.height) - 32.0).abs() < 0.5);

        // Programmatic feedback pops the check in (400 ms) and the colours fade (200 ms).
        view.update(vcx, |h, cx| {
            h.feedback.schedule_revert(cx);
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);
        assert!(view.read_with(vcx, |h, _| h.feedback.is_copied()));

        advance(COPY_CHECK_POP);
        render_frame(vcx);
        assert_idle(vcx);
        assert!(view.read_with(vcx, |h, _| h.feedback.is_copied()));

        // Advancing past 2000 ms triggers the one-shot revert timer.
        advance(COPY_REVERT_DURATION - COPY_CHECK_POP);
        vcx.executor().advance_clock(COPY_REVERT_DURATION);
        vcx.run_until_parked();
        assert!(!view.read_with(vcx, |h, _| h.feedback.is_copied()));
        // The colours fade back (0.2 s), then nothing runs.
        crate::motion::testing::settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn click_and_keyboard_copy_to_clipboard_and_fire_on_copy(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let hits = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            feedback: CopyFeedback::default(),
            hits: hits.clone(),
            disabled: false,
            static_copied: false,
            labeled: true,
            size: ButtonSize::Md,
        });

        click_id(vcx, "cp-main");
        assert_eq!(hits.get(), 1);
        assert_eq!(clipboard(vcx).as_deref(), Some("cargo test -p mk_ui"));
        assert!(view.read_with(vcx, |h, _| h.feedback.is_copied()));
        settle(vcx);
        assert_idle(vcx);

        // Clear clipboard, then activate with Tab + Enter and Tab + Space.
        vcx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("other".into())));
        press(vcx, "tab enter");
        assert_eq!(hits.get(), 2);
        assert_eq!(clipboard(vcx).as_deref(), Some("cargo test -p mk_ui"));

        vcx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("other".into())));
        press(vcx, "space");
        assert_eq!(hits.get(), 3);
        assert_eq!(clipboard(vcx).as_deref(), Some("cargo test -p mk_ui"));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn disabled_copy_button_ignores_click_and_keyboard(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let hits = Rc::new(Cell::new(0));
        let (_view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            feedback: CopyFeedback::default(),
            hits: hits.clone(),
            disabled: true,
            static_copied: false,
            labeled: true,
            size: ButtonSize::Md,
        });
        vcx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("untouched".into())));

        click_id(vcx, "cp-main");
        press(vcx, "tab enter space");

        assert_eq!(hits.get(), 0);
        assert_eq!(clipboard(vcx).as_deref(), Some("untouched"));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_requests_zero_frames_even_on_copy(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let hits = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            feedback: CopyFeedback::default(),
            hits: hits.clone(),
            disabled: false,
            static_copied: false,
            labeled: false,
            size: ButtonSize::Md,
        });
        assert_idle(vcx);

        let probe = FrameProbe::start();
        click_id(vcx, "cp-main");
        probe.assert_none("CopyButton under reduced motion");
        assert_eq!(hits.get(), 1);
        assert!(view.read_with(vcx, |h, _| h.feedback.is_copied()));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn labeled_and_icon_only_variants_pass_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();

        for (labeled, static_copied, size) in [
            (false, false, ButtonSize::Sm),
            (false, true, ButtonSize::Md),
            (true, false, ButtonSize::Md),
            (true, true, ButtonSize::Lg),
        ] {
            let hits = Rc::new(Cell::new(0));
            let (_view, vcx) = open_window(cx, move |_, _| Host {
                theme: Theme::light(),
                feedback: CopyFeedback::default(),
                hits,
                disabled: false,
                static_copied,
                labeled,
                size,
            });
            let frame = measure(vcx, 400.0, 200.0);
            let mut bad = Vec::new();
            let at = |what: &str| what.to_string();
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "root", &["root"], &mut bad);
            assert!(
                bad.is_empty(),
                "layout_audit failed (labeled={labeled}, copied={static_copied}, size={size:?}): {bad:?}"
            );
        }
    }

    #[test]
    fn copied_colours_fade_in_and_back_within_the_2_s_feedback() {
        let _r = reduced_motion_override(false);
        let t0 = motion::now();
        assert_eq!(COPY_REVERT_DURATION, Duration::from_millis(2000));
        assert!(copied_mix_at(t0, t0).abs() < 1e-4);
        assert!((copied_mix_at(t0, t0 + Duration::from_millis(1000)) - 1.0).abs() < 1e-4);
        assert!(copied_mix_at(t0, t0 + COPY_REVERT_DURATION).abs() < 1e-4);
        let (s, a) = check_pop_at(Some(t0), t0);
        assert!((s - 0.4).abs() < 1e-4 && a.abs() < 1e-4);
        assert_eq!(check_pop_at(Some(t0), t0 + COPY_CHECK_POP), (1.0, 1.0));
    }
}
