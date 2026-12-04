//! Skeleton loading placeholders: [`Skeleton`] (desktop parity for web `.mk-skeleton`).
//!
//! Soft bones on the surface tone (`--mk-skeleton-bone: surface-3`, `skeleton.css:4`): stacked
//! text lines (`0.875rem` tall, fully rounded, `0.625rem` apart, the last one at 62 %), blocks
//! (`--mk-radius-md`) and circular avatars.
//!
//! # Motion & idle guarantees
//!
//! - [`SkeletonAnimation::Pulse`] (the web default, `engine.ts:46`) breathes the bone opacity
//!   `1 -> 0.45 -> 1` with CSS `ease-in-out` over a 1 s cycle (`skeleton.css:8,72`).
//! - [`SkeletonAnimation::Shimmer`] passes a `transparent -> surface-1 80 % -> transparent` sheen,
//!   as wide as the bone, from `-100 %` to `100 %` linearly in the same 1 s (`skeleton.css:76-81`).
//! - Both are activity loops ([`motion::loop_frame`]): they ask for frames only while painted.
//!   [`SkeletonAnimation::None`] or [`motion::reduced_motion()`] paints a still bone and asks for
//!   **0 frames** (`assert_idle`).
//! - When loading ends, wrap each piece of the real content in [`Skeleton::reveal`]: the web
//!   `blurIn` (`skeleton/engine.ts:96`, `y -20 -> 0`, 500 ms `power2.out`, 50 ms apart) with the
//!   blur replaced by an opacity on `e^2` ([`motion::enter`] with [`Enter::Rise`]).
//!
//! ```
//! use gpui::px;
//! use mk_theme::Theme;
//! use mk_ui::skeleton::{Skeleton, SkeletonAnimation};
//!
//! let theme = Theme::dark();
//! let text = Skeleton::text(&theme, 3);
//! let card = Skeleton::block(&theme, None, px(96.0));
//! let avatar = Skeleton::circle(&theme, px(56.0)).animation(SkeletonAnimation::Shimmer);
//! # let _ = (text, card, avatar);
//! ```

use std::time::{Duration, Instant};

use gpui::{
    App, BorderStyle, Bounds, IntoElement, Pixels, RenderOnce, Rgba, Window, canvas, div, point,
    prelude::*, px, quad, relative, size, transparent_black,
};
use mk_theme::{Radius, Theme, motion::ease};

use crate::motion::{self, Enter};

/// One pulse or shimmer cycle (`--mk-skeleton-duration: 1s`, `skeleton.css:8`).
pub const SKELETON_PERIOD: Duration = Duration::from_millis(1000);

/// Line height of a text bone (`0.875rem`, `skeleton.css:33`).
const DEFAULT_LINE_HEIGHT: f32 = 14.0;
/// Gap between bones (`0.625rem`, `skeleton.css:14`).
const DEFAULT_LINE_GAP: f32 = 10.0;
/// Block radius (`--mk-radius-md`, `skeleton.css:5`).
const DEFAULT_BLOCK_RADIUS: f32 = 16.0;
/// Width of the last text line (`skeleton.css:39`).
const SHORT_LINE_RATIO: f32 = 0.62;
/// Opacity at the middle of a pulse (`skeleton.css:85`).
const PULSE_LOW: f32 = 0.45;
/// Sheen alpha (`color-mix(surface-1 80 %, transparent)`, `skeleton.css:5`).
const SHEEN_ALPHA: f32 = 0.8;
const SHIMMER_STRIPS: usize = 12;

/// Animation style for [`Skeleton`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkeletonAnimation {
    /// Opacity breathing `1 -> 0.45 -> 1` (default, as on the web).
    #[default]
    Pulse,
    /// A sheen crossing the bone.
    Shimmer,
    /// Static placeholder requesting zero animation frames.
    None,
}

/// Geometry variant of [`Skeleton`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkeletonKind {
    /// Stack of `lines` horizontal bars (last line shortened to 62 % when `lines > 1`).
    Text { lines: usize },
    /// Rectangular block with optional fixed width (or `w_full()` when `None`).
    Block,
    /// Circular avatar placeholder (`rounded_full`).
    Circle,
}

/// Position `0..=1` of the shimmer sheen at `phase` (`0..1`) of its cycle: linear, as the CSS
/// `mk-skeleton-shimmer ... linear` (`skeleton.css:81`).
///
/// ```
/// use mk_ui::skeleton::skeleton_shimmer_at;
///
/// assert_eq!(skeleton_shimmer_at(0.0), 0.0);
/// assert!((skeleton_shimmer_at(0.5) - 0.5).abs() < 1e-6);
/// ```
pub fn skeleton_shimmer_at(phase: f32) -> f32 {
    if phase.is_finite() {
        phase.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Bone opacity at `phase` (`0..1`) of a pulse: `@keyframes mk-skeleton-pulse { 50% { opacity:
/// .45 } }` with `ease-in-out` on each half (`skeleton.css:72,84`).
///
/// ```
/// use mk_ui::skeleton::skeleton_pulse_at;
///
/// assert_eq!(skeleton_pulse_at(0.0), 1.0);
/// assert!((skeleton_pulse_at(0.5) - 0.45).abs() < 1e-4);
/// ```
pub fn skeleton_pulse_at(phase: f32) -> f32 {
    let phase = if phase.is_finite() {
        phase.rem_euclid(1.0)
    } else {
        0.0
    };
    let (from, to, local) = if phase < 0.5 {
        (1.0, PULSE_LOW, phase * 2.0)
    } else {
        (PULSE_LOW, 1.0, (phase - 0.5) * 2.0)
    };
    from + (to - from) * ease::IN_OUT.solve(local)
}

fn corner_inset_at(x: f32, width: f32, radius: f32) -> f32 {
    if radius <= 0.0 {
        return 0.0;
    }
    let dx = if x < radius {
        radius - x
    } else if x > width - radius {
        x - (width - radius)
    } else {
        return 0.0;
    };
    let inside = (radius * radius - dx * dx).max(0.0).sqrt();
    (radius - inside).max(0.0)
}

/// Paints the sheen: a band as wide as the bone (`inset: 0` + `translateX`), its alpha a
/// triangle `transparent -> sheen -> transparent` (the CSS `linear-gradient(90deg, ...)`), clipped
/// to the rounded bone by insetting each strip at the corners.
fn paint_shimmer_band(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    corner_radius: Pixels,
    sheen: Rgba,
    progress: f32,
) {
    let bw = f32::from(bounds.size.width);
    let bh = f32::from(bounds.size.height);
    if bw <= 0.0 || bh <= 0.0 {
        return;
    }
    let r = f32::from(corner_radius)
        .max(0.0)
        .min(bw * 0.5)
        .min(bh * 0.5);
    let band_w = bw;
    let band_left = -band_w + progress * 2.0 * band_w;
    let band_right = band_left + band_w;

    let vis_l = band_left.max(0.0);
    let vis_r = band_right.min(bw);
    if vis_r <= vis_l {
        return;
    }

    let step = (vis_r - vis_l) / SHIMMER_STRIPS as f32;
    for i in 0..SHIMMER_STRIPS {
        let x0 = vis_l + step * i as f32;
        let x1 = if i + 1 == SHIMMER_STRIPS {
            vis_r
        } else {
            vis_l + step * (i + 1) as f32
        };
        let xm = 0.5 * (x0 + x1);
        let u = ((xm - band_left) / band_w).clamp(0.0, 1.0);
        let tri = 1.0 - (2.0 * u - 1.0).abs();
        if tri <= 0.005 {
            continue;
        }
        let inset_y = corner_inset_at(x0, bw, r).max(corner_inset_at(x1, bw, r));
        let strip_h = (bh - 2.0 * inset_y).max(0.0);
        if strip_h <= 0.0 {
            continue;
        }
        // Slight overlap (0.25 px) avoids subpixel hairline seams without leaving `vis_r`.
        let strip_w = (x1 - x0 + 0.25).min(bw - x0);
        let color = Rgba {
            a: sheen.a * tri,
            ..sheen
        };
        window.paint_quad(quad(
            Bounds::new(
                point(bounds.origin.x + px(x0), bounds.origin.y + px(inset_y)),
                size(px(strip_w), px(strip_h)),
            ),
            px(0.0),
            color,
            px(0.0),
            transparent_black(),
            BorderStyle::default(),
        ));
    }
}

/// Structural loading placeholder (`Text`, `Block`, or `Circle`) with `Shimmer`, `Pulse`, or
/// static (`None`) presentation.
#[derive(IntoElement)]
pub struct Skeleton {
    theme: Theme,
    kind: SkeletonKind,
    width: Option<Pixels>,
    height: Pixels,
    radius: Pixels,
    gap: Pixels,
    line_height: Pixels,
    animation: SkeletonAnimation,
}

impl Skeleton {
    /// Creates a multi-line text skeleton (`14 px` lines, `10 px` gap, fully rounded; when
    /// `lines > 1`, the final line is 62 % wide).
    pub fn text(theme: &Theme, lines: usize) -> Self {
        Self {
            theme: *theme,
            kind: SkeletonKind::Text { lines },
            width: None,
            height: px(DEFAULT_LINE_HEIGHT),
            radius: px(Radius::FULL),
            gap: px(DEFAULT_LINE_GAP),
            line_height: px(DEFAULT_LINE_HEIGHT),
            animation: SkeletonAnimation::default(),
        }
    }

    /// Creates a rectangular block skeleton (`w_full()` when `width` is `None`).
    pub fn block(theme: &Theme, width: Option<Pixels>, height: Pixels) -> Self {
        Self {
            theme: *theme,
            kind: SkeletonKind::Block,
            width,
            height,
            radius: px(DEFAULT_BLOCK_RADIUS),
            gap: px(DEFAULT_LINE_GAP),
            line_height: px(DEFAULT_LINE_HEIGHT),
            animation: SkeletonAnimation::default(),
        }
    }

    /// Creates a circular avatar skeleton (`rounded_full`).
    pub fn circle(theme: &Theme, size: Pixels) -> Self {
        Self {
            theme: *theme,
            kind: SkeletonKind::Circle,
            width: Some(size),
            height: size,
            radius: px(Radius::FULL),
            gap: px(DEFAULT_LINE_GAP),
            line_height: px(DEFAULT_LINE_HEIGHT),
            animation: SkeletonAnimation::default(),
        }
    }

    /// Overrides the corner radius of each placeholder bone.
    #[must_use]
    pub fn radius(mut self, radius: Pixels) -> Self {
        self.radius = radius;
        self
    }

    /// Sets the vertical spacing between lines in [`SkeletonKind::Text`] (default `10 px`).
    #[must_use]
    pub fn gap(mut self, gap: Pixels) -> Self {
        self.gap = gap;
        self
    }

    /// Sets the height of each line in [`SkeletonKind::Text`] (default `14 px`).
    #[must_use]
    pub fn line_height(mut self, line_height: Pixels) -> Self {
        self.line_height = line_height;
        self
    }

    /// Sets the animation style (default [`SkeletonAnimation::Pulse`]).
    #[must_use]
    pub fn animation(mut self, animation: SkeletonAnimation) -> Self {
        self.animation = animation;
        self
    }

    /// The web `blurIn` reveal of the content that replaces the skeleton (`skeleton/engine.ts:96`):
    /// item `index` drops `20 px` into place in 500 ms (`power2.out`), 50 ms after the previous
    /// one, fading in on `e^2` where the web fades out of a blur. `loaded_at` is the instant the
    /// loading ended (`None` shows the content at rest); reduced motion shows it at once.
    pub fn reveal(
        content: impl IntoElement,
        index: usize,
        loaded_at: Option<Instant>,
    ) -> gpui::Div {
        motion::enter(content, Enter::Rise, index, loaded_at)
    }

    fn bone(
        &self,
        base_color: Rgba,
        sheen_color: Rgba,
        radius: Pixels,
        animate: bool,
    ) -> gpui::Div {
        match (animate, self.animation) {
            (false, _) | (_, SkeletonAnimation::None) => div().rounded(radius).bg(base_color),
            (true, SkeletonAnimation::Shimmer) => div()
                .rounded(radius)
                .bg(base_color)
                .overflow_hidden()
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            let phase = motion::loop_frame(window, SKELETON_PERIOD);
                            let progress = skeleton_shimmer_at(phase);
                            paint_shimmer_band(window, bounds, radius, sheen_color, progress);
                        },
                    )
                    .size_full(),
                ),
            (true, SkeletonAnimation::Pulse) => div().rounded(radius).child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let bw = f32::from(bounds.size.width);
                        let bh = f32::from(bounds.size.height);
                        let r = f32::from(radius).max(0.0).min(bw * 0.5).min(bh * 0.5);
                        let alpha = skeleton_pulse_at(motion::loop_frame(window, SKELETON_PERIOD));
                        let color = Rgba {
                            a: base_color.a * alpha,
                            ..base_color
                        };
                        window.paint_quad(quad(
                            bounds,
                            px(r),
                            color,
                            px(0.0),
                            transparent_black(),
                            BorderStyle::default(),
                        ));
                    },
                )
                .size_full(),
            ),
        }
    }
}

impl RenderOnce for Skeleton {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let base_color = c.surface_3;
        let sheen_color = Rgba {
            a: c.surface_1.a * SHEEN_ALPHA,
            ..c.surface_1
        };
        let animate = self.animation != SkeletonAnimation::None && !motion::reduced_motion();

        match self.kind {
            SkeletonKind::Text { lines } => {
                let line_h = self.line_height.max(px(1.0));
                let radius = self.radius;
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(self.gap)
                    .children((0..lines).map(|ix| {
                        let is_short = lines > 1 && ix + 1 == lines;
                        let line = self
                            .bone(base_color, sheen_color, radius, animate)
                            .h(line_h);
                        if is_short {
                            line.w(relative(SHORT_LINE_RATIO))
                        } else {
                            line.w_full()
                        }
                    }))
                    .into_any_element()
            }
            SkeletonKind::Block => {
                let block = self
                    .bone(base_color, sheen_color, self.radius, animate)
                    .h(self.height.max(px(1.0)));
                match self.width {
                    Some(w) => block.flex_none().w(w).into_any_element(),
                    None => block.w_full().into_any_element(),
                }
            }
            SkeletonKind::Circle => {
                let side = self.height.max(px(1.0));
                self.bone(base_color, sheen_color, self.radius, animate)
                    .flex_none()
                    .size(side)
                    .into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame,
    };
    use crate::testing::{bounds_of, open_window};

    #[test]
    fn loop_curves_match_the_web_keyframes() {
        // skeleton.css:8 (1 s), :72 (pulse ease-in-out, 50 % at .45), :81 (shimmer linear).
        assert_eq!(SKELETON_PERIOD.as_millis(), 1000);
        for step in 0..=20 {
            let phase = step as f32 / 20.0;
            assert!((skeleton_shimmer_at(phase) - phase).abs() < 1e-6);
            let a = skeleton_pulse_at(phase);
            assert!(
                (PULSE_LOW - 1e-4..=1.0 + 1e-4).contains(&a),
                "phase={phase} a={a}"
            );
        }
        assert!((skeleton_pulse_at(0.5) - 0.45).abs() < 1e-4);
        assert!((skeleton_pulse_at(0.25) - skeleton_pulse_at(0.75)).abs() < 1e-4);
        assert!((skeleton_pulse_at(1.0) - 1.0).abs() < 1e-4);
        assert_eq!(skeleton_shimmer_at(f32::NAN), 0.0);
    }

    #[test]
    fn constructors_set_expected_defaults() {
        let t = Theme::dark();
        let text = Skeleton::text(&t, 3);
        assert_eq!(text.kind, SkeletonKind::Text { lines: 3 });
        assert_eq!(text.line_height, px(14.0));
        assert_eq!(text.gap, px(10.0));
        assert_eq!(text.radius, px(Radius::FULL));
        assert_eq!(text.animation, SkeletonAnimation::Pulse);

        let block = Skeleton::block(&t, None, px(80.0));
        assert_eq!(block.kind, SkeletonKind::Block);
        assert_eq!(block.width, None);
        assert_eq!(block.height, px(80.0));

        let circle = Skeleton::circle(&t, px(44.0));
        assert_eq!(circle.kind, SkeletonKind::Circle);
        assert_eq!(circle.height, px(44.0));
        assert_eq!(circle.radius, px(Radius::FULL));
    }

    struct SkeletonHost {
        animation: SkeletonAnimation,
    }

    impl Render for SkeletonHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let root = div()
                .w(px(340.0))
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .id("sk-avatar-row")
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .id("sk-circle")
                                .debug_selector(|| "sk-circle".to_string())
                                .child(Skeleton::circle(&t, px(40.0)).animation(self.animation)),
                        )
                        .child(
                            div()
                                .id("sk-text")
                                .debug_selector(|| "sk-text".to_string())
                                .flex_1()
                                .min_w_0()
                                .child(Skeleton::text(&t, 3).animation(self.animation)),
                        ),
                )
                .child(
                    div()
                        .id("sk-block")
                        .debug_selector(|| "sk-block".to_string())
                        .child(Skeleton::block(&t, None, px(72.0)).animation(self.animation)),
                );
            mark(root, BoxKind::Region, "skeleton-root", false)
        }
    }

    #[gpui::test]
    fn none_and_reduced_motion_request_zero_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_v, vcx) = open_window(cx, |_, _| SkeletonHost {
            animation: SkeletonAnimation::None,
        });
        assert_idle(vcx);

        let _r = reduced_motion_override(true);
        for animation in [SkeletonAnimation::Shimmer, SkeletonAnimation::Pulse] {
            let (_v, vcx) = open_window(cx, move |_, _| SkeletonHost { animation });
            assert_idle(vcx);
        }
    }

    #[gpui::test]
    fn shimmer_and_pulse_request_frames_when_painted(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        for animation in [SkeletonAnimation::Shimmer, SkeletonAnimation::Pulse] {
            let (_v, vcx) = open_window(cx, move |_, _| SkeletonHost { animation });
            let probe = FrameProbe::start();
            render_frame(vcx);
            assert!(
                probe.requested() > 0,
                "{animation:?} must request frames while painted"
            );
        }
    }

    #[gpui::test]
    fn variants_render_with_expected_geometry_and_pass_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (_v, vcx) = open_window(cx, |_, _| SkeletonHost {
            animation: SkeletonAnimation::Shimmer,
        });
        let circle = bounds_of(vcx, "sk-circle").expect("circle bounds");
        assert!((f32::from(circle.size.width) - 40.0).abs() < 0.5);
        assert!((f32::from(circle.size.height) - 40.0).abs() < 0.5);

        let text = bounds_of(vcx, "sk-text").expect("text bounds");
        // 3 lines * 14 px + 2 gaps * 10 px = 62 px
        assert!((f32::from(text.size.height) - 62.0).abs() < 1.0);

        let block = bounds_of(vcx, "sk-block").expect("block bounds");
        assert!((f32::from(block.size.height) - 72.0).abs() < 0.5);
        assert!(f32::from(block.size.width) > 200.0);

        for width in [340.0, 600.0] {
            let frame = measure(vcx, width, 300.0);
            let mut bad = Vec::new();
            let at = |what: &str| format!("w={width}: {what}");
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "skeleton-root", &["skeleton-root"], &mut bad);
            assert!(bad.is_empty(), "{bad:?}");
        }
    }
}
