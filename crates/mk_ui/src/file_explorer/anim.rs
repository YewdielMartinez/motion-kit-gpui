//! Timings and pure `*_at` curves of [`FileExplorer`](super::FileExplorer), each citing the web
//! `components/file-explorer/engine.ts`. They take the instant explicitly so they can be tested
//! without a window, and return the resting value under reduced motion.

use std::time::{Duration, Instant};

use mk_theme::motion::{ease, gsap};

use super::model::FileViewMode;
use crate::motion::{self, progress, squash_at};

/// Delay before the entering folder slides in (`delay: 0.07`, engine.ts:592).
pub(crate) const NAV_ENTER_DELAY: Duration = Duration::from_millis(70);
/// Entering folder slide + fade (`duration: 0.34`, `EASE.signature`, engine.ts:592).
pub(crate) const NAV_TRANSITION_DURATION: Duration = Duration::from_millis(340);
/// Leaving folder slide (`x: ±32`, `0.26 s`, `power2.in`, engine.ts:589).
pub(crate) const NAV_LEAVE_SLIDE_DURATION: Duration = Duration::from_millis(260);
/// Leaving folder fade (`opacity: 0`, `0.16 s`, `power1.out`, engine.ts:590).
pub(crate) const NAV_LEAVE_FADE_DURATION: Duration = Duration::from_millis(160);
/// Horizontal travel of both folder layers (`x: forward ? 32 : -32`).
pub(crate) const NAV_SLIDE_DISTANCE: f32 = 32.0;
/// Whole entering transition (70 ms delay + 340 ms slide).
pub(crate) const NAV_TOTAL: Duration = Duration::from_millis(70 + 340);

/// List <-> Grid icon flight (`Flip.from(..., { duration: 0.5, ease: EASE.layoutReflow })`,
/// engine.ts:1208).
pub(crate) const ICON_FLIP_DURATION: Duration = Duration::from_millis(500);
/// Text fade-in after a view switch (`delay: 0.12`, engine.ts:1209).
pub(crate) const VIEW_TEXT_FADE_DELAY: Duration = Duration::from_millis(120);
/// Text fade-in duration (`duration: 0.3`, `power1.out`, engine.ts:1209).
pub(crate) const VIEW_TEXT_FADE_DURATION: Duration = Duration::from_millis(300);
/// Longest part of a view switch (the icon flight).
pub(crate) const VIEW_SWITCH_TOTAL: Duration = Duration::from_millis(500);
/// The web skips the icon Flip above 160 icons (engine.ts:1204).
pub(crate) const ICON_FLIP_MAX_ITEMS: usize = 160;

/// Glyph size in a list row. The web icon box is `1.5rem` (24 px, css:307); the pixel-art set is
/// drawn at an integer scale of its 16 px grid, so the glyph is 16 px centred in a 24 px slot.
pub(crate) const LIST_ICON_PX: f32 = 16.0;
/// Icon slot width of a list row (`--mk-fx-columns: 1.5rem ...`, css:10).
pub(crate) const LIST_ICON_SLOT: f32 = 24.0;
/// Glyph size in a grid tile: the web box is `3rem` (48 px, css:462); 32 px keeps the 2x grid.
pub(crate) const GRID_ICON_PX: f32 = 32.0;
/// Icon box of a grid tile (`3rem`, css:462).
pub(crate) const GRID_ICON_SLOT: f32 = 48.0;

/// Arriving items pop in a beat late (`scale: 0.8`, `0.42 s`, `delay: 0.1`, `stagger: 0.04`,
/// `EASE.pop`, engine.ts:497).
pub(crate) const REFLOW_POP_DURATION: Duration = Duration::from_millis(420);
pub(crate) const REFLOW_POP_DELAY: Duration = Duration::from_millis(100);
pub(crate) const REFLOW_POP_STAGGER: Duration = Duration::from_millis(40);
pub(crate) const REFLOW_POP_SCALE: f32 = 0.8;
/// The web skips the reflow above 240 items (engine.ts:482).
pub(crate) const REFLOW_MAX_ITEMS: usize = 240;

/// Deleted items shrink out (`opacity: 0, scale: 0.85`, `0.22 s`, `power2.in`, engine.ts:630).
pub(crate) const DELETE_SHRINK_DURATION: Duration = Duration::from_millis(220);
pub(crate) const DELETE_SHRINK_SCALE: f32 = 0.85;

/// A fresh single click scales the item `0.97 -> 1` in `0.35 s` with `EASE.click` (engine.ts:838).
pub(crate) const ITEM_PRESS_DURATION: Duration = Duration::from_millis(350);
pub(crate) const ITEM_PRESS_FROM: f32 = 0.97;

/// A renamed item's name blurs in (`blurIn(name, { from: 'soft', duration: 0.35 })`, engine.ts:678).
pub(crate) const RENAME_REVEAL_DURATION: Duration = Duration::from_millis(350);

/// The folder a card was dropped into pops its icon (`scale: 1.2 -> 1`, `0.45 s`, `delay: 0.2`,
/// `EASE.pop`, engine.ts:967).
pub(crate) const DROP_ICON_DELAY: Duration = Duration::from_millis(200);
pub(crate) const DROP_ICON_DURATION: Duration = Duration::from_millis(450);
pub(crate) const DROP_ICON_FROM: f32 = 1.2;
/// A folder under the dragged card opens its lid (`[data-mk-fx-drop] svg { scale(1.1) }`, css:330).
pub(crate) const DROP_HOVER_ICON_SCALE: f32 = 1.1;

/// Pointer travel before a press becomes a drag (`Math.hypot(dx, dy) < 6`, engine.ts:987).
pub(crate) const DRAG_THRESHOLD_PX: f32 = 6.0;
/// The card appears (`opacity 0 -> 1, scale 0.85 -> 1`, `0.18 s`, `power2.out`, engine.ts:901).
pub(crate) const GHOST_APPEAR_DURATION: Duration = Duration::from_millis(180);
/// The card follows the pointer (`quickTo(x|y, { duration: 0.28, ease: 'power3.out' })`, engine.ts:903).
pub(crate) const GHOST_FOLLOW_DURATION: Duration = Duration::from_millis(280);
/// The card tilts with the speed (`quickTo(rotation, { duration: 0.4, ease: 'power2.out' })`, engine.ts:905).
pub(crate) const GHOST_TILT_DURATION: Duration = Duration::from_millis(400);
/// Dropped: the card flies into the folder (`scale: 0.2`, `0.3 s`, `power2.in`, engine.ts:963).
pub(crate) const GHOST_DROP_DURATION: Duration = Duration::from_millis(300);
pub(crate) const GHOST_DROP_SCALE: f32 = 0.2;
/// Cancelled: the card goes home (`scale: 0.9`, `0.35 s`, `EASE.swatch`, engine.ts:975).
pub(crate) const GHOST_CANCEL_DURATION: Duration = Duration::from_millis(350);
pub(crate) const GHOST_CANCEL_SCALE: f32 = 0.9;
/// Offset of the card from the pointer (`x + 14, y + 12`, engine.ts:898).
pub(crate) const GHOST_OFFSET_X: f32 = 14.0;
pub(crate) const GHOST_OFFSET_Y: f32 = 12.0;
/// Tilt limit in degrees (`Math.max(-12, Math.min(12, speed * 0.8))`, engine.ts:995).
pub(crate) const DRAG_TILT_MAX_DEG: f32 = 12.0;

/// A paste that cannot happen shakes the list with a 3 px amplitude (`shake(list, 3)`, engine.ts:1167).
pub(crate) const PASTE_SHAKE_AMPLITUDE: f32 = 3.0;
/// Type-ahead keeps the typed prefix for 600 ms (engine.ts:1174).
pub(crate) const TYPE_AHEAD_WINDOW: Duration = Duration::from_millis(600);

/// `(offset_x_px, opacity)` of the entering folder: `±32 px -> 0` and `0 -> 1` with
/// `EASE.signature` over 340 ms after a 70 ms delay (engine.ts:592). The web also clears a 6 px
/// blur; gpui has no blur, so only the opacity fades.
pub(crate) fn folder_transition_at(
    nav_at: Option<Instant>,
    forward: bool,
    at: Instant,
) -> (f32, f32) {
    let Some(started) = nav_at else {
        return (0.0, 1.0);
    };
    if motion::reduced_motion() {
        return (0.0, 1.0);
    }
    let elapsed = at.saturating_duration_since(started);
    if elapsed >= NAV_TOTAL {
        return (0.0, 1.0);
    }
    let dir_sign = if forward { 1.0 } else { -1.0 };
    if elapsed < NAV_ENTER_DELAY {
        return (NAV_SLIDE_DISTANCE * dir_sign, 0.0);
    }
    let raw = ((elapsed - NAV_ENTER_DELAY).as_secs_f32() / NAV_TRANSITION_DURATION.as_secs_f32())
        .clamp(0.0, 1.0);
    let eased = ease::SIGNATURE.solve(raw);
    (
        NAV_SLIDE_DISTANCE * dir_sign * (1.0 - eased),
        eased.clamp(0.0, 1.0),
    )
}

/// `(offset_x_px, opacity)` of the leaving folder copy: slide `0 -> ∓32 px` in 260 ms
/// (`power2.in`) while it fades `1 -> 0` in 160 ms (`power1.out`) (engine.ts:589-590). `None` once
/// finished or under reduced motion (no copy is drawn then).
pub(crate) fn folder_leaving_at(
    started_at: Option<Instant>,
    forward: bool,
    at: Instant,
) -> Option<(f32, f32)> {
    let started = started_at?;
    if motion::reduced_motion() {
        return None;
    }
    let slide_p = progress(started, NAV_LEAVE_SLIDE_DURATION, at);
    if slide_p >= 1.0 {
        return None;
    }
    let fade_p = progress(started, NAV_LEAVE_FADE_DURATION, at);
    let dir_sign = if forward { -1.0 } else { 1.0 };
    let slide_e = gsap::POWER2_IN.solve(slide_p);
    let opacity = (1.0 - gsap::POWER1_OUT.solve(fade_p)).clamp(0.0, 1.0);
    Some((NAV_SLIDE_DISTANCE * dir_sign * slide_e, opacity))
}

/// Opacity of the names, sizes and dates after a List <-> Grid switch: `0` for 120 ms, then
/// `0 -> 1` in 300 ms with `power1.out` (engine.ts:1209).
pub(crate) fn view_switch_label_opacity_at(view_changed_at: Option<Instant>, at: Instant) -> f32 {
    let Some(started) = view_changed_at else {
        return 1.0;
    };
    if motion::reduced_motion() {
        return 1.0;
    }
    let elapsed = at.saturating_duration_since(started);
    if elapsed < VIEW_TEXT_FADE_DELAY {
        return 0.0;
    }
    let p = ((elapsed - VIEW_TEXT_FADE_DELAY).as_secs_f32()
        / VIEW_TEXT_FADE_DURATION.as_secs_f32())
    .clamp(0.0, 1.0);
    gsap::POWER1_OUT.solve(p)
}

/// Icon scale during the List <-> Grid flight (`Flip ... scale: true`, 500 ms
/// `EASE.layoutReflow`, engine.ts:1208): it starts at the size it had in the other view.
pub(crate) fn view_switch_icon_scale_at(
    view_changed_at: Option<Instant>,
    to_mode: FileViewMode,
    at: Instant,
) -> f32 {
    let Some(started) = view_changed_at else {
        return 1.0;
    };
    if motion::reduced_motion() {
        return 1.0;
    }
    let p = progress(started, ICON_FLIP_DURATION, at);
    if p >= 1.0 {
        return 1.0;
    }
    let e = motion::REFLOW_EASE.solve(p);
    let start_scale = match to_mode {
        FileViewMode::Grid => LIST_ICON_PX / GRID_ICON_PX,
        FileViewMode::List => GRID_ICON_PX / LIST_ICON_PX,
    };
    start_scale + (1.0 - start_scale) * e
}

/// `(scale, opacity)` of an item shrinking out before removal: `1 -> 0.85` and `1 -> 0` over
/// 220 ms with `power2.in` (engine.ts:630). `None` once finished or under reduced motion.
pub(crate) fn delete_shrink_at(started_at: Option<Instant>, at: Instant) -> Option<(f32, f32)> {
    let started = started_at?;
    if motion::reduced_motion() {
        return None;
    }
    let p = progress(started, DELETE_SHRINK_DURATION, at);
    if p >= 1.0 {
        return None;
    }
    let e = gsap::POWER2_IN.solve(p);
    Some((
        1.0 - (1.0 - DELETE_SHRINK_SCALE) * e,
        (1.0 - e).clamp(0.0, 1.0),
    ))
}

/// Tilt in degrees for a horizontal pointer speed (`clamp(speed * 0.8, -12, 12)`, engine.ts:995).
pub(crate) fn drag_tilt_for_speed(dx_speed: f32) -> f32 {
    (dx_speed * 0.8).clamp(-DRAG_TILT_MAX_DEG, DRAG_TILT_MAX_DEG)
}

/// Scale of an item after a fresh single click: `0.97 -> 1` in 350 ms with `EASE.click`, which
/// overshoots a hair past 1 before settling (engine.ts:838). `1.0` at rest and under reduced motion.
pub(crate) fn item_press_at(pressed_at: Option<Instant>, at: Instant) -> f32 {
    let Some(started) = pressed_at else {
        return 1.0;
    };
    if motion::reduced_motion() {
        return 1.0;
    }
    let t = progress(started, ITEM_PRESS_DURATION, at);
    if t >= 1.0 {
        return 1.0;
    }
    ITEM_PRESS_FROM + (1.0 - ITEM_PRESS_FROM) * ease::CLICK.solve(t)
}

/// Scale of a dropped-into folder's icon: holds `1.2` for 200 ms, then `1.2 -> 1` in 450 ms with
/// `EASE.pop` (engine.ts:967). `1.0` at rest and under reduced motion.
pub(crate) fn drop_icon_scale_at(started: Option<Instant>, at: Instant) -> f32 {
    let Some(started) = started else {
        return 1.0;
    };
    if motion::reduced_motion() {
        return 1.0;
    }
    let elapsed = at.saturating_duration_since(started);
    if elapsed >= DROP_ICON_DELAY + DROP_ICON_DURATION {
        return 1.0;
    }
    if elapsed < DROP_ICON_DELAY {
        return DROP_ICON_FROM;
    }
    let p = (elapsed - DROP_ICON_DELAY).as_secs_f32() / DROP_ICON_DURATION.as_secs_f32();
    DROP_ICON_FROM + (1.0 - DROP_ICON_FROM) * ease::POP.solve(p)
}

/// `(squash_x, squash_y)` of a file's icon when it opens: the web `press()` on the icon
/// (engine.ts:613), i.e. [`squash_at`].
pub(crate) fn open_press_at(started: Option<Instant>, at: Instant) -> (f32, f32) {
    let s = squash_at(started, at);
    (s.x, s.y)
}
