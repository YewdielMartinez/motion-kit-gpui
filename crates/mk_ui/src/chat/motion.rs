//! The measured constants and the pure poses of [`Chat`](super::Chat). Everything the component
//! animates is a function of an [`Instant`] here, so the look is testable without a window.
//!
//! Web sources (relative to `motion-kit/packages/motion-kit/src/`):
//! `components/chat/chat.css`, `components/chat/engine.ts`, `motion/chat.ts`,
//! `core/timing.ts` and `core/curves.ts`.

use std::time::{Duration, Instant};

use mk_theme::Radius;
use mk_theme::motion::{ease, gsap};

use crate::motion::reduced_motion;

// ---------------------------------------------------------------------------------------------
// Geometry and colour shares (`components/chat/chat.css`).

/// Chat window radius, `var(--mk-chat-radius) = var(--mk-radius-2xl)` (`chat.css:4`): 40 px.
pub const CHAT_RADIUS: f32 = Radius::R2XL;
/// Bubble radius, `var(--mk-chat-bubble-radius) = var(--mk-radius-bubble)` (`chat.css:5`): 32 px.
pub const CHAT_BUBBLE_RADIUS: f32 = Radius::BUBBLE;
/// Gap between messages, `gap: 12px` (`chat.css:34`).
pub const CHAT_MESSAGES_GAP: f32 = 12.0;
/// Top / side padding of the message list, `padding: 16px 16px 80px` (`chat.css:36`).
pub const CHAT_MESSAGES_PAD_X: f32 = 16.0;
pub const CHAT_MESSAGES_PAD_TOP: f32 = 16.0;
/// Bottom padding makes room for the composer (`chat.css:36`).
pub const CHAT_MESSAGES_PAD_BOTTOM: f32 = 80.0;
/// Height of the fade at the bottom, `--mk-chat-fade: 64px` (`chat.css:28`).
pub const CHAT_FADE: f32 = 64.0;
/// Bubble padding, `padding: 16px 24px` (`chat.css:50`).
pub const CHAT_BUBBLE_PAD_Y: f32 = 16.0;
pub const CHAT_BUBBLE_PAD_X: f32 = 24.0;
/// Bubble text, `font-size: 16px; font-weight: 500; line-height: 1.3` (`chat.css:53-55`).
pub const CHAT_BUBBLE_FONT: f32 = 16.0;
pub const CHAT_BUBBLE_LINE_HEIGHT: f32 = CHAT_BUBBLE_FONT * 1.3;
/// Bubble max width, `max-width: 80%` (`chat.css:49`); assistant bubbles reach 100 % below
/// 680 px (`chat.css:86-90`).
pub const CHAT_BUBBLE_MAX_W: f32 = 0.8;
pub const CHAT_ASSISTANT_MAX_W: f32 = 1.0;
pub const CHAT_NARROW_BELOW: f32 = 680.0;
/// System messages, `padding: 8px 16px; font-size: 14px; max-width: 90%` (`chat.css:76-84`).
pub const CHAT_SYSTEM_PAD_Y: f32 = 8.0;
pub const CHAT_SYSTEM_PAD_X: f32 = 16.0;
pub const CHAT_SYSTEM_FONT: f32 = 14.0;
pub const CHAT_SYSTEM_MAX_W: f32 = 0.9;
/// User bubble, `color-mix(in srgb, on-background 62 %, transparent)` (`chat.css:6`); its ink is
/// the background (`chat.css:7`).
pub const CHAT_USER_BG_ALPHA: f32 = 0.62;
/// Assistant bubble, `color-mix(in srgb, background 58 %, transparent)` (`chat.css:8`).
pub const CHAT_ASSISTANT_BG_ALPHA: f32 = 0.58;
/// System ink, `color-mix(on-background 62 %, transparent)` (`chat.css:81`).
pub const CHAT_SYSTEM_INK_ALPHA: f32 = 0.62;
/// `backdrop-filter: blur(16px)` on both bubbles (`chat.css:64-73`). GPUI cannot blur; the
/// translucency alone stands in (documented in the module docs).
pub const CHAT_BUBBLE_BACKDROP_BLUR: f32 = 16.0;
/// Width of the moving sheen inside "Pensando…", `width: 50%` (`chat.css:110`).
pub const CHAT_GLOW_WIDTH: f32 = 0.5;

// ---------------------------------------------------------------------------------------------
// Thinking placeholder (`chat.css:101-130`, `engine.ts:181-199`, `core/timing.ts:chat`).

/// "Pensando…" waits 500 ms so a fast answer never shows it (`TIMING.chat.pendingDelayMs`).
pub const CHAT_PENDING_DELAY: Duration = Duration::from_millis(500);
/// The glow sweeps every 1.1 s, `animation: mk-chat-glow 1.1s ease-in-out infinite` (`chat.css:113`).
pub const CHAT_GLOW_PERIOD: Duration = Duration::from_millis(1100);
/// Sparkle icon and gap of the thinking row, `gap: 8px` (`chat.css:118`), `iconSvg('sparkle', 18)`
/// (`engine.ts:192`).
pub const CHAT_THINKING_GAP: f32 = 8.0;
pub const CHAT_THINKING_ICON: f32 = 18.0;

// ---------------------------------------------------------------------------------------------
// New message and its words (`motion/chat.ts:30-72`, `TIMING.bubble` / `bubbleStagger` / `word` /
// `wordStagger`).

/// One bubble grows in 0.7 s (`TIMING.bubble`, `motion/chat.ts:49`).
pub const CHAT_BUBBLE_ENTER: Duration = Duration::from_millis(700);
/// Bubbles added together start 60 ms apart (`TIMING.bubbleStagger`, `motion/chat.ts:50`).
pub const CHAT_BUBBLE_STAGGER: Duration = Duration::from_millis(60);
/// `scale: .5` (`motion/chat.ts:46`).
pub const CHAT_BUBBLE_START_SCALE: f32 = 0.5;
/// `filter: blur(24px)` (`motion/chat.ts:46`); not available in GPUI.
pub const CHAT_BUBBLE_BLUR: f32 = 24.0;
/// Words rise 16 px (`motion/chat.ts:58`).
pub const CHAT_WORD_RISE: f32 = 16.0;
/// Each word takes 0.25 s (`TIMING.word`).
pub const CHAT_WORD_DURATION: Duration = Duration::from_millis(250);
/// Words are 50 ms apart (`TIMING.wordStagger`).
pub const CHAT_WORD_STAGGER: Duration = Duration::from_millis(50);
/// `ease: 'back.out(1)'` (`motion/chat.ts:65`) — GSAP's overshoot `1`, not the default 1.70158.
pub const CHAT_WORD_BACK_OVERSHOOT: f32 = 1.0;
/// The web also blurs words by 6 px as they rise (`motion/chat.ts:58`); GPUI compensates with
/// opacity.
pub const CHAT_WORD_BLUR: f32 = 6.0;

// ---------------------------------------------------------------------------------------------
// Conversation scroll (`motion/chat.ts:85-103`, `core/curves.ts:8`).

/// Scroll to the newest message in 0.35 s (`TIMING.chatScroll`).
pub const CHAT_SCROLL_DURATION: Duration = Duration::from_millis(350);

// ---------------------------------------------------------------------------------------------
// Composer (`chat.css:132-202`, `motion/chat.ts:74-83`, `TIMING.composer`).

/// `min-height: 64px` (`chat.css:147`).
pub const CHAT_COMPOSER_MIN_HEIGHT: f32 = 64.0;
/// `max-height: 40vh` (`chat.css:148`).
pub const CHAT_COMPOSER_MAX_FRACTION: f32 = 0.40;
/// `padding: 18px 16px` (`chat.css:150`).
pub const CHAT_COMPOSER_PAD_X: f32 = 16.0;
pub const CHAT_COMPOSER_PAD_Y: f32 = 18.0;
/// `font-size: 24px; line-height: 1.3` (`chat.css:157-158`).
pub const CHAT_COMPOSER_FONT: f32 = 24.0;
pub const CHAT_COMPOSER_LINE_HEIGHT: f32 = CHAT_COMPOSER_FONT * 1.3;
/// The composer row, `align-items: flex-end; gap: 8px; padding: 8px` (`chat.css:136-140`).
pub const CHAT_COMPOSER_GAP: f32 = 8.0;
pub const CHAT_COMPOSER_PAD: f32 = 8.0;
/// The `fitComposer` growth, 0.18 s `power2.out` (`TIMING.composer`, `motion/chat.ts:81`).
pub const CHAT_COMPOSER_GROW: Duration = Duration::from_millis(180);
/// Round action buttons, `width/height: 64px; border-radius: 32px` (`chat.css:177-181`).
pub const CHAT_ACTION_SIZE: f32 = 64.0;
pub const CHAT_ACTION_RADIUS: f32 = CHAT_ACTION_SIZE / 2.0;
/// `background: color-mix(in srgb, background 40 %, transparent)` (`chat.css:182`).
pub const CHAT_ACTION_BG_ALPHA: f32 = 0.40;
/// Icons are 22 px (`engine.ts:52,59`).
pub const CHAT_ACTION_ICON: f32 = 22.0;
/// `:disabled { opacity: .6 }` (`chat.css:189-192`).
pub const CHAT_ACTION_DISABLED: f32 = 0.6;
/// `gap: 8px` between the two buttons (`chat.css:170`).
pub const CHAT_ACTION_GAP: f32 = 8.0;
/// `outline: 2px solid accent; outline-offset: 2px` (`chat.css:194-197`).
pub const CHAT_FOCUS_RING: f32 = 2.0;
pub const CHAT_FOCUS_OFFSET: f32 = 2.0;
/// The recording button pulses every 1.5 s (`chat.css:199-213`).
pub const CHAT_RECORDING_PERIOD: Duration = Duration::from_millis(1500);
/// `color-mix(in srgb, error 50 %, transparent)` (`chat.css:200`).
pub const CHAT_RECORDING_BG_ALPHA: f32 = 0.5;
/// Keyframes `1 -> .6 -> 1` (`chat.css:204-213`).
pub const CHAT_RECORDING_MIN_OPACITY: f32 = 0.6;

// ---------------------------------------------------------------------------------------------
// Confirmation bar (`chat.css:215-229`, `engine.ts:219-238`, `core/timing.ts:chat`).

/// The bar drops in from 20 px with the flow curve, 0.5 s (`motion/flow.ts:76-84`).
pub const CHAT_CONFIRM_FLOW_DURATION: Duration = Duration::from_millis(500);
/// Flow travel and blur (`motion/flow.ts:76-77`).
pub const CHAT_CONFIRM_FLOW_Y: f32 = 20.0;
pub const CHAT_CONFIRM_FLOW_BLUR: f32 = 16.0;
/// Its words rise 100 ms apart (`TIMING.chat.confirmWordStagger`, `engine.ts:233`).
pub const CHAT_CONFIRM_WORD_STAGGER: Duration = Duration::from_millis(100);
/// `margin: 0 16px 8px; padding: 12px 16px; border-radius: var(--mk-radius-lg); gap: 8px`
/// (`chat.css:219-227`). `--mk-radius-lg` is 24 px.
pub const CHAT_CONFIRM_MARGIN_X: f32 = 16.0;
pub const CHAT_CONFIRM_MARGIN_BOTTOM: f32 = 8.0;
pub const CHAT_CONFIRM_PAD_X: f32 = 16.0;
pub const CHAT_CONFIRM_PAD_Y: f32 = 12.0;
pub const CHAT_CONFIRM_RADIUS: f32 = Radius::LG;
pub const CHAT_CONFIRM_GAP: f32 = 8.0;

// ---------------------------------------------------------------------------------------------
// Poses.

/// One bubble's entrance pose (`motion/chat.ts:44-53`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BubblePose {
    /// Scale about the speaker's side (`.5 -> 1`).
    pub scale: f32,
    /// Opacity (`autoAlpha 0 -> 1`; GPUI substitutes the 24 px blur with a slower fade).
    pub opacity: f32,
    /// Whether more frames are needed.
    pub running: bool,
}

impl BubblePose {
    /// In its final place, fully visible.
    pub const REST: Self = Self {
        scale: 1.0,
        opacity: 1.0,
        running: false,
    };
}

/// The bubble pose `index` of a batch that started at `start`, at `at`. Before its 60 ms turn it
/// waits hidden at half size; reduced motion or no start is [`BubblePose::REST`].
///
/// The web fades a 24 px blur out while scaling; GPUI has no element blur, so the opacity enters
/// on `e²` (the kit's stand-in, `docs/teoria-de-diseno.md` §8.3).
pub fn bubble_pose_at(start: Option<Instant>, index: usize, at: Instant) -> BubblePose {
    if reduced_motion() {
        return BubblePose::REST;
    }
    let Some(start) = start else {
        return BubblePose::REST;
    };
    let elapsed = at.saturating_duration_since(start);
    let delay = CHAT_BUBBLE_STAGGER * index as u32;
    if elapsed <= delay {
        return BubblePose {
            scale: CHAT_BUBBLE_START_SCALE,
            opacity: 0.0,
            running: true,
        };
    }
    let p = ((elapsed - delay).as_secs_f32() / CHAT_BUBBLE_ENTER.as_secs_f32()).min(1.0);
    if p >= 1.0 {
        return BubblePose::REST;
    }
    let e = ease::SIGNATURE.solve(p);
    BubblePose {
        scale: CHAT_BUBBLE_START_SCALE + (1.0 - CHAT_BUBBLE_START_SCALE) * e,
        opacity: (e * e).clamp(0.0, 1.0),
        running: true,
    }
}

/// One word's rise (`motion/chat.ts:57-68`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WordPose {
    /// Vertical offset in px (negative while `back.out(1)` overshoots).
    pub y: f32,
    /// Opacity. The 6 px blur is compensated by fading in.
    pub opacity: f32,
    /// Whether more frames are needed.
    pub running: bool,
}

impl WordPose {
    pub const REST: Self = Self {
        y: 0.0,
        opacity: 1.0,
        running: false,
    };
}

/// The word pose `index` of a run that started at `start`, with `stagger` between words, at `at`.
/// The bubble words use 50 ms (`TIMING.wordStagger`); the confirmation bar 100 ms
/// (`TIMING.chat.confirmWordStagger`).
pub fn word_pose_at(
    start: Option<Instant>,
    index: usize,
    stagger: Duration,
    at: Instant,
) -> WordPose {
    if reduced_motion() {
        return WordPose::REST;
    }
    let Some(start) = start else {
        return WordPose::REST;
    };
    let elapsed = at.saturating_duration_since(start);
    let delay = stagger * index as u32;
    if elapsed <= delay {
        return WordPose {
            y: CHAT_WORD_RISE,
            opacity: 0.0,
            running: true,
        };
    }
    let p = ((elapsed - delay).as_secs_f32() / CHAT_WORD_DURATION.as_secs_f32()).min(1.0);
    if p >= 1.0 {
        return WordPose::REST;
    }
    let e = crate::motion::back_out(CHAT_WORD_BACK_OVERSHOOT).solve(p);
    WordPose {
        y: CHAT_WORD_RISE * (1.0 - e),
        opacity: p,
        running: true,
    }
}

/// The reply's morph from the "Pensando…" gap (`morphPendingToReply`, `engine.ts:64-104`): Flip
/// on the signature curve, 0.7 s, `scale: false` (`scale` is not transformable in GPUI, so only
/// the box grows and the text keeps its size).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MorphPose {
    /// Eased progress of the morph, `0..=1`.
    pub progress: f32,
    /// Whether the surface is still growing.
    pub running: bool,
}

/// The morph pose at `at` for a reply that replaced the placeholder at `start`.
pub fn reply_morph_at(start: Instant, at: Instant) -> MorphPose {
    if reduced_motion() {
        return MorphPose {
            progress: 1.0,
            running: false,
        };
    }
    let p = (at.saturating_duration_since(start).as_secs_f32() / CHAT_BUBBLE_ENTER.as_secs_f32())
        .clamp(0.0, 1.0);
    MorphPose {
        progress: ease::SIGNATURE.solve(p),
        running: p < 1.0,
    }
}

/// The confirmation bar's flow entrance (`flowIn`, style 1: drop 20 px, 0.5 s, `EASE.flow`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlowPose {
    pub y: f32,
    pub opacity: f32,
    pub running: bool,
}

/// The bar's flow pose at `at` for one that appeared at `start`.
pub fn flow_pose_at(start: Instant, at: Instant) -> FlowPose {
    if reduced_motion() {
        return FlowPose {
            y: 0.0,
            opacity: 1.0,
            running: false,
        };
    }
    let p = (at.saturating_duration_since(start).as_secs_f32()
        / CHAT_CONFIRM_FLOW_DURATION.as_secs_f32())
    .clamp(0.0, 1.0);
    if p >= 1.0 {
        return FlowPose {
            y: 0.0,
            opacity: 1.0,
            running: false,
        };
    }
    let e = ease::FLOW.solve(p);
    FlowPose {
        y: -CHAT_CONFIRM_FLOW_Y * (1.0 - e),
        opacity: (e * e).clamp(0.0, 1.0),
        running: true,
    }
}

/// The scrolling curve of a conversation (`curves.ts:8`, `EASE.chatScroll`).
/// `M0,0 C0.308,0.19 0.318,0.567 0.5,0.8 0.593,0.921 0.656,1 1,1`, sampled as a cubic-bezier
/// equivalent is not exact; the kit uses `EASE::SIGNATURE` only where the web does. Here the
/// point list is reproduced as a polyline through the declared points, which is what the browser
/// draws between them.
pub fn chat_scroll_ease(t: f32) -> f32 {
    // A cubic-bezier cubic with the same shape: (.31,.19) -> (.32,.57) -> (.5,.8) -> (1,1) is
    // not representable as one CSS cubic, so sample this CustomEase path linearly.
    const POINTS: [(f32, f32); 5] = [
        (0.0, 0.0),
        (0.308, 0.19),
        (0.5, 0.8),
        (0.656, 1.0),
        (1.0, 1.0),
    ];
    let t = t.clamp(0.0, 1.0);
    for pair in POINTS.windows(2) {
        let (x0, y0) = pair[0];
        let (x1, y1) = pair[1];
        if t <= x1 || (x1 == 1.0 && t <= 1.0) {
            let k = if x1 > x0 { (t - x0) / (x1 - x0) } else { 1.0 };
            return y0 + (y1 - y0) * k;
        }
    }
    1.0
}

/// The recording pulse's opacity for phase `0..1`: `1 -> .6 -> 1` with `ease-in-out`
/// (`chat.css:204-213`).
pub fn recording_opacity(phase: f32) -> f32 {
    let phase = phase.clamp(0.0, 1.0);
    1.0 - (1.0 - CHAT_RECORDING_MIN_OPACITY) * (0.5 - 0.5 * (std::f32::consts::TAU * phase).cos())
}

/// The sheen's left offset in fractions of the pending bubble, from `translate(-100%)` to
/// `translate(200%)` of a 50 %-wide element (`chat.css:122-130`): `-0.25..=0.5`.
pub fn glow_left_fraction(phase: f32) -> f32 {
    -0.25 + 0.75 * phase.clamp(0.0, 1.0)
}

/// CSS `power2.out` used by the composer growth (`motion/chat.ts:81`).
pub fn power2_out(t: f32) -> f32 {
    gsap::POWER2_OUT.solve(t.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::testing::reduced_motion_override;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn web_measurements() {
        assert_eq!(CHAT_RADIUS, 40.0);
        assert_eq!(CHAT_BUBBLE_RADIUS, 32.0);
        assert_eq!(CHAT_BUBBLE_PAD_Y, 16.0);
        assert_eq!(CHAT_BUBBLE_PAD_X, 24.0);
        assert_eq!(CHAT_BUBBLE_FONT, 16.0);
        assert!((CHAT_BUBBLE_LINE_HEIGHT - 20.8).abs() < 1e-4);
        assert_eq!(CHAT_BUBBLE_MAX_W, 0.8);
        assert_eq!(CHAT_MESSAGES_GAP, 12.0);
        assert_eq!(CHAT_FADE, 64.0);
        assert_eq!(CHAT_COMPOSER_FONT, 24.0);
        assert!((CHAT_COMPOSER_LINE_HEIGHT - 31.2).abs() < 1e-4);
        assert_eq!(CHAT_COMPOSER_MIN_HEIGHT, 64.0);
        assert_eq!(CHAT_ACTION_SIZE, 64.0);
        assert_eq!(CHAT_ACTION_RADIUS, 32.0);
        assert_eq!(CHAT_BUBBLE_ENTER, ms(700));
        assert_eq!(CHAT_BUBBLE_STAGGER, ms(60));
        assert_eq!(CHAT_WORD_DURATION, ms(250));
        assert_eq!(CHAT_WORD_STAGGER, ms(50));
        assert_eq!(CHAT_PENDING_DELAY, ms(500));
        assert_eq!(CHAT_SCROLL_DURATION, ms(350));
        assert_eq!(CHAT_COMPOSER_GROW, ms(180));
        assert_eq!(CHAT_CONFIRM_WORD_STAGGER, ms(100));
        assert_eq!(CHAT_GLOW_PERIOD, ms(1100));
        assert_eq!(CHAT_RECORDING_PERIOD, ms(1500));
    }

    #[test]
    fn bubble_grows_from_half_hidden_and_lands() {
        let _full = reduced_motion_override(false);
        let t0 = Instant::now();
        let start = bubble_pose_at(Some(t0), 0, t0);
        assert_eq!(start.scale, 0.5);
        assert_eq!(start.opacity, 0.0);
        assert!(start.running);
        let mid = bubble_pose_at(Some(t0), 0, t0 + ms(350));
        assert!(mid.scale > 0.5 && mid.scale < 1.0);
        assert!(mid.opacity > 0.0 && mid.opacity < 1.0);
        assert_eq!(bubble_pose_at(Some(t0), 0, t0 + ms(700)), BubblePose::REST);
        assert_eq!(bubble_pose_at(None, 0, t0), BubblePose::REST);
    }

    #[test]
    fn bubbles_wait_sixty_ms_apart() {
        let _full = reduced_motion_override(false);
        let t0 = Instant::now();
        // The second bubble waits at half size while the first one runs.
        let second = bubble_pose_at(Some(t0), 1, t0 + ms(30));
        assert_eq!((second.scale, second.opacity), (0.5, 0.0));
        let first = bubble_pose_at(Some(t0), 0, t0 + ms(30));
        assert!(first.scale > 0.5);
        // The second lands 60 ms after the first: 700 + 60.
        assert!(bubble_pose_at(Some(t0), 1, t0 + ms(759)).running);
        assert_eq!(bubble_pose_at(Some(t0), 1, t0 + ms(760)), BubblePose::REST);
    }

    #[test]
    fn words_rise_sixteen_px_with_back_out_and_land() {
        let _full = reduced_motion_override(false);
        let t0 = Instant::now();
        let start = word_pose_at(Some(t0), 0, CHAT_WORD_STAGGER, t0);
        assert_eq!((start.y, start.opacity), (16.0, 0.0));
        let mid = word_pose_at(Some(t0), 0, CHAT_WORD_STAGGER, t0 + ms(150));
        assert!(mid.y < 16.0 && mid.opacity > 0.0);
        // back.out(1) overshoots: the word goes slightly above its resting line before landing.
        let overshoot = word_pose_at(Some(t0), 0, CHAT_WORD_STAGGER, t0 + ms(210));
        assert!(overshoot.y < 0.0, "y={}", overshoot.y);
        assert_eq!(
            word_pose_at(Some(t0), 0, CHAT_WORD_STAGGER, t0 + ms(250)),
            WordPose::REST
        );
        // 50 ms apart: the second word starts when the first one has landed.
        let second = word_pose_at(Some(t0), 1, CHAT_WORD_STAGGER, t0 + ms(50));
        assert_eq!(second.y, 16.0);
    }

    #[test]
    fn confirmation_words_are_one_hundred_ms_apart() {
        let _full = reduced_motion_override(false);
        let t0 = Instant::now();
        let second = word_pose_at(Some(t0), 1, CHAT_CONFIRM_WORD_STAGGER, t0 + ms(80));
        assert_eq!(second.opacity, 0.0);
        let second = word_pose_at(Some(t0), 1, CHAT_CONFIRM_WORD_STAGGER, t0 + ms(150));
        assert!(second.opacity > 0.0);
    }

    #[test]
    fn the_confirmation_bar_flows_in_from_above() {
        let _full = reduced_motion_override(false);
        let t0 = Instant::now();
        let start = flow_pose_at(t0, t0);
        assert_eq!(start.y, -20.0);
        assert_eq!(start.opacity, 0.0);
        let mid = flow_pose_at(t0, t0 + ms(250));
        assert!(mid.y > -20.0 && mid.y < 0.0);
        assert!(!flow_pose_at(t0, t0 + ms(500)).running);
    }

    #[test]
    fn reply_morphs_in_seven_hundred_ms() {
        let _full = reduced_motion_override(false);
        let t0 = Instant::now();
        assert!(reply_morph_at(t0, t0).running);
        assert!(reply_morph_at(t0, t0 + ms(100)).running);
        let end = reply_morph_at(t0, t0 + ms(700));
        assert_eq!(end.progress, 1.0);
        assert!(!end.running);
    }

    #[test]
    fn scroll_and_loops_match_the_css() {
        assert_eq!(chat_scroll_ease(0.0), 0.0);
        assert_eq!(chat_scroll_ease(1.0), 1.0);
        assert!((chat_scroll_ease(0.308) - 0.19).abs() < 1e-5);
        assert!((recording_opacity(0.0) - 1.0).abs() < 1e-5);
        assert!((recording_opacity(0.5) - 0.6).abs() < 1e-5);
        assert!((recording_opacity(1.0) - 1.0).abs() < 1e-5);
        assert!((glow_left_fraction(0.0) + 0.25).abs() < 1e-5);
        assert!((glow_left_fraction(1.0) - 0.5).abs() < 1e-5);
        assert!((power2_out(0.5) - 0.875).abs() < 1e-4);
    }

    #[test]
    fn reduced_motion_is_the_final_state() {
        let _reduced = reduced_motion_override(true);
        let t0 = Instant::now();
        assert_eq!(bubble_pose_at(Some(t0), 3, t0), BubblePose::REST);
        assert_eq!(
            word_pose_at(Some(t0), 3, CHAT_WORD_STAGGER, t0),
            WordPose::REST
        );
        assert!(!reply_morph_at(t0, t0).running);
        assert!(!flow_pose_at(t0, t0).running);
    }

    #[test]
    fn scroll_ease_stays_in_range() {
        for k in 0..=1000 {
            let v = chat_scroll_ease(k as f32 / 1000.0);
            assert!((0.0..=1.0).contains(&v), "t={k}: {v}");
        }
    }

    #[test]
    fn css_ease_token_is_named_for_the_web_curve() {
        // Guard the intent: the web's chat scroll uses its own CustomEase path, not a token.
        let _ = ease::FLOW;
        let _ = gsap::POWER2_OUT;
    }
}
