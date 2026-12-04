//! Lote 1d: physical-origin open / close (web `morphOpen` / `morphClose`, a FLIP from the opener):
//! [`morph_rect`] is the geometry and [`Morph`] the interruptible open / close driver.
//!
//! A popover or dialog does not just appear: it **grows out of the box that opened it** and folds
//! back into it when it closes. The surface's rect is interpolated from the trigger's bounds to its
//! own final bounds (both known, measured in prepaint or at click time), the content fades in
//! while the shape travels, and closing is the same path back with the `CLOSE` curve.
//!
//! Without a trigger on screen the web falls back to a scale-and-fade; [`Morph`] does the same
//! ([`FALLBACK_SCALE`] around the final rect).

use std::time::{Duration, Instant};

use gpui::{Bounds, Pixels, Point, Window};

use mk_theme::motion::gsap;

use super::{Lerp, Tween, duration, ease, now, request_frame};

/// The rect `t` of the way from `from` to `to` (`t = 0` is `from`, `t = 1` is `to`). `t` is not
/// clamped, so an overshooting curve (`POP`) can grow the surface a little past its final size.
///
/// ```
/// use gpui::{Bounds, point, px, size};
/// use mk_ui::motion::morph_rect;
///
/// let trigger = Bounds::new(point(px(100.), px(20.)), size(px(80.), px(32.)));
/// let popover = Bounds::new(point(px(60.), px(60.)), size(px(200.), px(120.)));
/// assert_eq!(morph_rect(trigger, popover, 0.0), trigger);
/// assert_eq!(morph_rect(trigger, popover, 1.0), popover);
/// let half = morph_rect(trigger, popover, 0.5);
/// assert_eq!(half.size, size(px(140.), px(76.)));
/// ```
pub fn morph_rect(from: Bounds<Pixels>, to: Bounds<Pixels>, t: f32) -> Bounds<Pixels> {
    Bounds::lerp(from, to, t)
}

/// Scale of the final rect (around its centre) a surface opens from when it has no trigger on
/// screen (the web fallback, `0.92 -> 1`).
pub const FALLBACK_SCALE: f32 = 0.92;

/// Dialog morph open duration (`700 ms`, web `TIMING.dialog.open`).
pub const DIALOG_OPEN_DURATION: Duration = Duration::from_millis(700);
/// Dialog morph close duration (`500 ms`, web `TIMING.dialog.close`).
pub const DIALOG_CLOSE_DURATION: Duration = Duration::from_millis(500);
/// Menu / select morph open duration (`450 ms`, desktop `duration::BASE`).
pub const MENU_OPEN_DURATION: Duration = Duration::from_millis(450);
/// Menu / select morph close duration (`320 ms`).
pub const MENU_CLOSE_DURATION: Duration = Duration::from_millis(320);
/// Opener color handover duration while morphing open (`300 ms`, web `TIMING.dialog.surfaceColor`).
pub const SURFACE_COLOR_DURATION: Duration = Duration::from_millis(300);

// The web fades the content over the whole open (`SIGNATURE`) and the whole close (`fadeAway`,
// the `CLOSE` curve) together with the shape (`morph.ts` `morphOpen` / `morphClose`).

/// Extended frame for painting full web-parity morph surfaces (rect + content + color handover).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MorphSurfaceFrame {
    pub rect: Bounds<Pixels>,
    pub progress: f32,
    pub content_opacity: f32,
    /// Opacity of the opener-colored overlay (`face` handover): dissolves over `300 ms` on open and
    /// returns toward `1.0` on close.
    pub face_opacity: f32,
    /// Overall surface opacity (`1.0` when opening with origin, `power3.in` fade when closing back
    /// into origin, `progress` fade when opening without origin).
    pub surface_opacity: f32,
    pub is_closing: bool,
}

/// One frame of a [`Morph`]: where to paint the surface and how visible its content is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MorphFrame {
    /// The surface's rect now: between the trigger and the final bounds.
    pub rect: Bounds<Pixels>,
    /// Shape progress, `0.0` at the trigger and `1.0` fully open. Use it to interpolate anything
    /// else (corner radius, fill colour, veil opacity) with [`lerp`](super::lerp).
    pub progress: f32,
    /// Opacity of the content inside the surface (`0..=1`).
    pub content_opacity: f32,
}

/// The open / close state of a surface that morphs out of its trigger (a popover, a dialog, a
/// menu). Keep it next to the model (`open: bool`) in the entity that renders the surface.
///
/// - [`open`](Self::open) / [`close`](Self::close) flip the **model** at once (`is_open`) and
///   start the animation; calling them again with the same state is a no-op.
/// - **Interruptible**: reversing mid-flight continues from the rect painted now (no jump), both
///   for the shape and for the content fade.
/// - Open uses `SIGNATURE` over [`duration::BASE`] (450 ms), close uses `CLOSE`; both durations
///   can be changed with [`with_durations`](Self::with_durations).
/// - [`is_visible`](Self::is_visible) stays `true` until the close has landed: render the surface
///   while it is, then drop it. After that it asks for no frames.
/// - Under reduced motion it snaps: open is final at once, close hides at once, and the model and
///   callbacks are unaffected.
///
/// ```
/// use gpui::{
///     Bounds, Context, InteractiveElement, IntoElement, ParentElement, Render, Styled, Window,
///     div, point, px, size,
/// };
/// use mk_ui::motion::Morph;
/// # use gpui::StatefulInteractiveElement;
///
/// struct Menu {
///     morph: Morph,
///     /// Measured when the trigger is clicked (window coordinates).
///     trigger: Option<Bounds<gpui::Pixels>>,
/// }
///
/// impl Render for Menu {
///     fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
///         let final_bounds = Bounds::new(point(px(40.), px(60.)), size(px(220.), px(140.)));
///         // `tick` asks for the next frame only while the surface is moving.
///         let surface = self.morph.tick(window, self.trigger, final_bounds).map(|f| {
///             div()
///                 .absolute()
///                 .left(f.rect.origin.x)
///                 .top(f.rect.origin.y)
///                 .w(f.rect.size.width)
///                 .h(f.rect.size.height)
///                 .overflow_hidden()
///                 .child(div().opacity(f.content_opacity).child("Contents"))
///         });
///         div()
///             .id("trigger")
///             .child("Open")
///             .on_click(cx.listener(|this, _, _, cx| {
///                 this.morph.open();
///                 cx.notify();
///             }))
///             .children(surface)
///     }
/// }
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Morph {
    open: bool,
    shape: Tween<f32>,
    content: Tween<f32>,
    face: Tween<f32>,
    /// Surface opacity while folding back into the opener (`1 -> 0` on `power3.in`, timed on the
    /// clock rather than on the shape's progress, as the web's separate `opacity` tween).
    surface: Tween<f32>,
    open_dur: Duration,
    close_dur: Duration,
}

impl Default for Morph {
    fn default() -> Self {
        Self::new()
    }
}

impl Morph {
    /// Closed, with 450 ms in both directions.
    pub fn new() -> Self {
        Self {
            open: false,
            shape: Tween::new(0.0),
            content: Tween::new(0.0),
            face: Tween::new(1.0),
            surface: Tween::new(1.0),
            open_dur: duration::BASE,
            close_dur: duration::BASE,
        }
    }

    /// Different open / close durations (a dialog may open in [`duration::SLOW`] and close faster).
    pub fn with_durations(mut self, open: Duration, close: Duration) -> Self {
        self.open_dur = open;
        self.close_dur = close;
        self
    }

    /// Already open, at rest (a surface that starts open).
    pub fn opened(mut self) -> Self {
        self.open = true;
        self.shape.set(1.0);
        self.content.set(1.0);
        self.face.set(0.0);
        self
    }

    /// Opens (grows from the trigger). No-op when already open.
    pub fn open(&mut self) {
        self.open_at(now());
    }

    /// [`Morph::open`] at an explicit instant.
    pub fn open_at(&mut self, at: Instant) {
        self.open = true;
        self.shape.to_at(1.0, self.open_dur, ease::SIGNATURE, at);
        self.content.to_at(1.0, self.open_dur, ease::SIGNATURE, at);
        self.surface.set(1.0);
        self.face
            .to_at(0.0, SURFACE_COLOR_DURATION, ease::SIGNATURE, at);
    }

    /// Closes (folds back into the trigger). No-op when already closed.
    pub fn close(&mut self) {
        self.close_at(now());
    }

    /// [`Morph::close`] at an explicit instant.
    pub fn close_at(&mut self, at: Instant) {
        self.open = false;
        self.shape.to_at(0.0, self.close_dur, ease::SIGNATURE, at);
        self.content.to_at(0.0, self.close_dur, ease::CLOSE, at);
        self.face.to_at(1.0, self.close_dur, ease::SIGNATURE, at);
        self.surface.to_at(0.0, self.close_dur, gsap::POWER3_IN, at);
    }

    /// Opens or closes according to `open`.
    pub fn set_open(&mut self, open: bool) {
        if open {
            self.open();
        } else {
            self.close();
        }
    }

    /// The model: open or closing / closed. Changes the instant [`Morph::open`] / [`Morph::close`]
    /// is called, not when the animation ends.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Whether the surface must still be rendered at `at`: open, or closing and not landed yet.
    pub fn is_visible_at(&self, at: Instant) -> bool {
        self.open || self.shape.is_running_at(at)
    }

    /// [`Morph::is_visible_at`] now.
    pub fn is_visible(&self) -> bool {
        self.is_visible_at(now())
    }

    /// Whether the shape or the content is still moving at `at` (a frame is needed).
    pub fn is_running_at(&self, at: Instant) -> bool {
        self.shape.is_running_at(at)
            || self.content.is_running_at(at)
            || self.face.is_running_at(at)
            || self.surface.is_running_at(at)
    }

    /// Shape progress at `at`: `0.0` at the trigger, `1.0` fully open.
    pub fn progress_at(&self, at: Instant) -> f32 {
        self.shape.value_at(at).clamp(0.0, 1.0)
    }

    /// Content opacity at `at` (`0..=1`).
    pub fn content_opacity_at(&self, at: Instant) -> f32 {
        self.content.value_at(at).clamp(0.0, 1.0)
    }

    /// Opener-color overlay opacity at `at` (`1 -> 0` on open, `0 -> 1` on close).
    pub fn face_opacity_at(&self, at: Instant) -> f32 {
        self.face.value_at(at).clamp(0.0, 1.0)
    }

    /// Full surface morph frame at `at`, or `None` once closed and landed.
    pub fn surface_frame_at(
        &self,
        origin: Option<Bounds<Pixels>>,
        final_bounds: Bounds<Pixels>,
        at: Instant,
    ) -> Option<MorphSurfaceFrame> {
        self.is_visible_at(at).then(|| {
            let progress = self.progress_at(at);
            let is_closing = !self.open;
            let surface_opacity = if origin.is_some() {
                if is_closing {
                    // Closing surface fades on power3.in (over time) as it folds into the opener.
                    self.surface.value_at(at).clamp(0.0, 1.0)
                } else {
                    1.0
                }
            } else {
                progress.clamp(0.0, 1.0)
            };
            MorphSurfaceFrame {
                rect: self.rect_at(origin, final_bounds, at),
                progress,
                content_opacity: self.content_opacity_at(at),
                face_opacity: if origin.is_some() {
                    self.face_opacity_at(at)
                } else {
                    0.0
                },
                surface_opacity,
                is_closing,
            }
        })
    }

    /// For `render`: extended morph frame plus automatic frame request while moving.
    pub fn surface_tick(
        &self,
        window: &Window,
        origin: Option<Bounds<Pixels>>,
        final_bounds: Bounds<Pixels>,
    ) -> Option<MorphSurfaceFrame> {
        let at = now();
        if self.is_running_at(at) {
            request_frame(window);
        }
        self.surface_frame_at(origin, final_bounds, at)
    }

    /// The surface's rect at `at`: from `origin` (the trigger's bounds) to `final_bounds`. With no
    /// `origin` it scales [`FALLBACK_SCALE`] -> `1` around the centre of `final_bounds`.
    pub fn rect_at(
        &self,
        origin: Option<Bounds<Pixels>>,
        final_bounds: Bounds<Pixels>,
        at: Instant,
    ) -> Bounds<Pixels> {
        let from = origin.unwrap_or_else(|| scaled(final_bounds, FALLBACK_SCALE));
        morph_rect(from, final_bounds, self.progress_at(at))
    }

    /// Everything needed to paint the surface at `at`, or `None` once it is closed and landed.
    pub fn frame_at(
        &self,
        origin: Option<Bounds<Pixels>>,
        final_bounds: Bounds<Pixels>,
        at: Instant,
    ) -> Option<MorphFrame> {
        self.is_visible_at(at).then(|| MorphFrame {
            rect: self.rect_at(origin, final_bounds, at),
            progress: self.progress_at(at),
            content_opacity: self.content_opacity_at(at),
        })
    }

    /// For `render`: the frame now (`None` when the surface is gone), plus a frame request while
    /// it moves. Closed and settled it asks for nothing.
    pub fn tick(
        &self,
        window: &Window,
        origin: Option<Bounds<Pixels>>,
        final_bounds: Bounds<Pixels>,
    ) -> Option<MorphFrame> {
        let at = now();
        if self.is_running_at(at) {
            request_frame(window);
        }
        self.frame_at(origin, final_bounds, at)
    }
}

/// `b` scaled by `s` around its centre.
fn scaled(b: Bounds<Pixels>, s: f32) -> Bounds<Pixels> {
    let (w, h) = (b.size.width * s, b.size.height * s);
    let c = b.center();
    Bounds::new(Point::new(c.x - w / 2.0, c.y - h / 2.0), gpui::size(w, h))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use gpui::{
        Context, InteractiveElement, IntoElement, ParentElement, Render,
        StatefulInteractiveElement, Styled, TestAppContext, div, point, px, size,
    };

    use super::*;
    use crate::motion::testing::{self, FrameProbe, freeze_clock, reduced_motion_override};

    const MS: fn(u64) -> Duration = Duration::from_millis;

    fn b(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    fn trigger() -> Bounds<Pixels> {
        b(100.0, 20.0, 80.0, 32.0)
    }

    fn target() -> Bounds<Pixels> {
        b(60.0, 60.0, 200.0, 120.0)
    }

    fn near(a: Bounds<Pixels>, c: Bounds<Pixels>) -> bool {
        let e = |x: Bounds<Pixels>| {
            [x.origin.x, x.origin.y, x.size.width, x.size.height].map(f32::from)
        };
        e(a).iter().zip(e(c)).all(|(p, q)| (p - q).abs() < 1e-3)
    }

    #[test]
    fn morph_rect_interpolates_origin_and_size() {
        assert_eq!(morph_rect(trigger(), target(), 0.0), trigger());
        assert_eq!(morph_rect(trigger(), target(), 1.0), target());
        assert_eq!(
            morph_rect(trigger(), target(), 0.5),
            b(80.0, 40.0, 140.0, 76.0)
        );
    }

    #[test]
    fn opening_grows_from_the_trigger_and_lands_on_the_final_bounds() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        let mut m = Morph::new();
        assert!(!m.is_visible_at(t0) && !m.is_open());
        m.open_at(t0);
        assert!(m.is_open(), "the model flips at once");
        assert!(m.is_visible_at(t0) && m.is_running_at(t0));
        assert!(near(m.rect_at(Some(trigger()), target(), t0), trigger()));
        let mid = m.rect_at(Some(trigger()), target(), t0 + MS(120));
        assert!(mid.size.width > trigger().size.width && mid.size.width < target().size.width);
        let end = t0 + duration::BASE;
        assert!(near(m.rect_at(Some(trigger()), target(), end), target()));
        assert!(!m.is_running_at(end));
        assert!(m.is_visible_at(end), "open stays visible");
        // Content fades in with the shape, over the whole open (web `morphOpen`).
        assert!(m.content_opacity_at(t0) < 0.01);
        let content_mid = m.content_opacity_at(t0 + MS(280));
        assert!(content_mid > 0.5 && content_mid < 1.0, "{content_mid}");
        assert!((m.content_opacity_at(end) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn closing_folds_back_into_the_trigger_then_disappears() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        let mut m = Morph::new().opened();
        assert!(m.is_visible_at(t0) && !m.is_running_at(t0));
        m.close_at(t0);
        assert!(!m.is_open(), "the model flips at once");
        assert!(m.is_visible_at(t0 + MS(200)), "still shown while folding");
        // The content fades with `CLOSE` over the whole close, together with the shape.
        let content_mid = m.content_opacity_at(t0 + MS(190));
        assert!(content_mid > 0.0 && content_mid < 1.0, "{content_mid}");
        assert!(m.progress_at(t0 + MS(190)) > 0.0);
        // The surface fades on power3.in over time: at 30 % of the close it is still ~0.99 opaque.
        let frame = m
            .surface_frame_at(Some(trigger()), target(), t0 + MS(135))
            .unwrap();
        assert!((frame.surface_opacity - (1.0 - 0.3_f32.powi(4))).abs() < 0.01);
        let end = t0 + duration::BASE;
        assert!(near(m.rect_at(Some(trigger()), target(), end), trigger()));
        assert!(!m.is_visible_at(end));
        assert_eq!(m.frame_at(Some(trigger()), target(), end), None);
    }

    #[test]
    fn reversing_mid_flight_does_not_jump() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        let mut m = Morph::new();
        m.open_at(t0);
        let at = t0 + MS(150);
        let (rect, shown) = (
            m.rect_at(Some(trigger()), target(), at),
            m.content_opacity_at(at),
        );
        m.close_at(at);
        assert!(near(m.rect_at(Some(trigger()), target(), at), rect));
        assert!((m.content_opacity_at(at) - shown).abs() < 1e-4);
        // Re-open before it lands: continuous again.
        let later = at + MS(60);
        let rect2 = m.rect_at(Some(trigger()), target(), later);
        m.open_at(later);
        assert!(near(m.rect_at(Some(trigger()), target(), later), rect2));
        assert!(near(
            m.rect_at(Some(trigger()), target(), later + duration::BASE),
            target()
        ));
    }

    #[test]
    fn repeating_the_same_call_does_not_restart_it() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        let mut m = Morph::new();
        m.open_at(t0);
        let before = m.rect_at(Some(trigger()), target(), t0 + MS(100));
        m.open_at(t0 + MS(100));
        assert!(near(
            m.rect_at(Some(trigger()), target(), t0 + MS(100)),
            before
        ));
        assert!(m.is_running_at(t0 + MS(400)), "same run, not restarted");
        assert!(!m.is_running_at(t0 + duration::BASE));
    }

    #[test]
    fn without_a_trigger_it_scales_around_the_centre() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        let mut m = Morph::new();
        m.open_at(t0);
        let start = m.rect_at(None, target(), t0);
        assert_eq!(start.center(), target().center());
        assert!((f32::from(start.size.width) - 200.0 * FALLBACK_SCALE).abs() < 1e-3);
        assert!(near(
            m.rect_at(None, target(), t0 + duration::BASE),
            target()
        ));
    }

    #[test]
    fn reduced_motion_snaps_both_ways_and_the_model_still_flips() {
        let _r = reduced_motion_override(true);
        let t0 = now();
        let mut m = Morph::new();
        m.open_at(t0);
        assert!(m.is_open() && !m.is_running_at(t0));
        assert!(near(m.rect_at(Some(trigger()), target(), t0), target()));
        assert_eq!(m.content_opacity_at(t0), 1.0);
        m.close_at(t0);
        assert!(!m.is_open() && !m.is_visible_at(t0), "gone at once");
        assert!(!m.is_running_at(t0));
    }

    #[test]
    fn custom_durations_apply_per_direction() {
        let _r = reduced_motion_override(false);
        let t0 = now();
        let mut m = Morph::new().with_durations(duration::SLOW, duration::FAST);
        m.open_at(t0);
        assert!(m.is_running_at(t0 + duration::BASE));
        assert!(!m.is_running_at(t0 + duration::SLOW));
        m.close_at(t0 + duration::SLOW);
        assert!(!m.is_running_at(t0 + duration::SLOW + duration::FAST));
    }

    /// A popover growing out of a button, in a real window.
    struct Pop {
        morph: Morph,
    }

    impl Render for Pop {
        fn render(
            &mut self,
            window: &mut gpui::Window,
            cx: &mut Context<Self>,
        ) -> impl IntoElement {
            let surface = self.morph.tick(window, Some(trigger()), target()).map(|f| {
                div()
                    .absolute()
                    .left(f.rect.origin.x)
                    .top(f.rect.origin.y)
                    .w(f.rect.size.width)
                    .h(f.rect.size.height)
                    .child(div().opacity(f.content_opacity).child("x"))
            });
            div()
                .size_full()
                .id("trigger")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.morph.set_open(!this.morph.is_open());
                    cx.notify();
                }))
                .children(surface)
        }
    }

    #[gpui::test]
    fn window_open_close_requests_frames_only_while_moving(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| Pop {
            morph: Morph::new(),
        });
        testing::assert_idle(vcx); // closed: nothing asked

        view.update(vcx, |v, cx| {
            v.morph.open();
            cx.notify();
        });
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert!(probe.requested() > 0, "opening asks for frames");
        testing::settle(vcx);
        testing::assert_idle(vcx); // open and landed

        view.update(vcx, |v, cx| {
            v.morph.close();
            cx.notify();
        });
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert!(probe.requested() > 0, "closing asks for frames");
        testing::settle(vcx);
        assert!(!view.read_with(vcx, |v, _| v.morph.is_visible()));
        testing::assert_idle(vcx);
    }
}
