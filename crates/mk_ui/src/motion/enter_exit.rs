//! Lote 1b: `enter` and `exit`, the web `blurIn` / `blurOut` (`src/motion/micro.ts`) without the
//! blur (gpui cannot blur an element; `docs/teoria-de-diseno.md` §8.3 compensates with an opacity
//! that enters on a squared curve).
//!
//! | Web | Here |
//! |---|---|
//! | `blurIn` `rise`: `y -20`, 500 ms `power2.out`, 50 ms apart | [`Enter::Rise`] |
//! | `blurIn` `pop`: `scale .7`, 300 ms `POP` | [`Enter::Pop`] |
//! | `blurIn` `soft`: `scale .96`, 500 ms `power2.out` | [`Enter::Soft`] |
//! | `blurOut` `up` / `left` / `down`: `y -20` / `x -64` / `y 24`, opacity 0, 500 ms `power2.out` | [`Exit::Up`] / [`Exit::Left`] / [`Exit::Down`] |
//!
//! Both are driven by one `Option<Instant>` that the **container** keeps (rule: one animation per
//! container; each item derives its own progress from its `index` with [`Stagger`]).
//! `None` means "no effect": an `enter` shows the item in its final place and an `exit` keeps it
//! visible.
//!
//! The scale of `Pop` and `Soft` is a size change (gpui has no transform), so it needs the item's
//! natural size: use [`enter_sized`]. Without a size they animate opacity only.

use std::time::{Duration, Instant};

use gpui::{AnyElement, Div, IntoElement, ParentElement, Pixels, Size, Styled, div, px};
use mk_theme::motion::ease;

use super::internal::{drive_frames, power2_out, scaled_box};
use super::{Stagger, now, progress};

/// Which entrance (`blurIn(from)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enter {
    /// A list item drops in: `y -20 -> 0`, 500 ms, `power2.out`.
    Rise,
    /// A surface pops: scale `.7 -> 1` with the `POP` overshoot, 300 ms.
    Pop,
    /// A quiet growth: scale `.96 -> 1`, 500 ms, `power2.out`.
    Soft,
}

impl Enter {
    /// Length of one item's entrance (the web default of each kind).
    pub const fn duration(self) -> Duration {
        match self {
            Enter::Rise | Enter::Soft => Duration::from_millis(500),
            Enter::Pop => Duration::from_millis(300),
        }
    }

    /// The default stagger of this kind: its [`Enter::duration`] per item, 50 ms apart
    /// (`blurIn`'s `stagger = 0.05`), no delay. Use another [`Stagger`] preset for menus
    /// (`Stagger::MENU`), forms and so on with [`enter_with`].
    pub const fn timing(self) -> Stagger {
        Stagger::new(self.duration(), Duration::from_millis(50), Duration::ZERO)
    }

    /// Eases linear progress `p`: `POP` for [`Enter::Pop`], `power2.out` for the others. May pass 1.
    pub fn ease(self, p: f32) -> f32 {
        match self {
            Enter::Pop => ease::POP.solve(p),
            Enter::Rise | Enter::Soft => power2_out(p),
        }
    }
}

/// Which exit (`blurOut(to)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// Floats up 20 px while fading.
    Up,
    /// Slides 64 px left while fading.
    Left,
    /// Sinks 24 px while fading.
    Down,
}

/// Length of an exit (500 ms, `power2.out`).
pub const EXIT_DURATION: Duration = Duration::from_millis(500);

/// Where an item is in its entrance or exit: opacity, offset from its place (px) and scale about
/// its centre. [`Pose::REST`] is "in its place, fully visible".
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub opacity: f32,
    pub x: f32,
    pub y: f32,
    pub scale: f32,
}

impl Pose {
    /// In place and fully visible.
    pub const REST: Self = Self {
        opacity: 1.0,
        x: 0.0,
        y: 0.0,
        scale: 1.0,
    };

    /// Whether this is the resting pose exactly.
    pub fn is_rest(self) -> bool {
        self == Self::REST
    }
}

/// The pose of item `index` of an entrance of `kind`, `elapsed` after the container's start, with
/// `timing` (see [`Enter::timing`], [`Stagger`]). Before the item's turn it is hidden at its start
/// pose; after it, and under reduced motion, [`Pose::REST`].
///
/// Opacity enters on `e^2` (not `e`) to stand in for the blur the web fades out of.
///
/// ```
/// use std::time::Duration;
/// use mk_ui::motion::{Enter, Pose, enter_pose};
/// let timing = Enter::Rise.timing(); // 500 ms, 50 ms apart
/// let start = enter_pose(Enter::Rise, 2, timing, Duration::ZERO);
/// let done = enter_pose(Enter::Rise, 2, timing, Duration::from_secs(2));
/// assert_eq!(done, Pose::REST);
/// // (the first item starts 20 px up and invisible, unless the system asks for reduced motion)
/// assert!(start == Pose::REST || (start.y == -20.0 && start.opacity == 0.0));
/// ```
pub fn enter_pose(kind: Enter, index: usize, timing: Stagger, elapsed: Duration) -> Pose {
    let p = timing.progress(elapsed, index);
    if p >= 1.0 {
        return Pose::REST;
    }
    let e = kind.ease(p);
    let opacity = e.clamp(0.0, 1.0).powi(2);
    match kind {
        Enter::Rise => Pose {
            opacity,
            y: -20.0 * (1.0 - e),
            ..Pose::REST
        },
        Enter::Pop => Pose {
            opacity,
            scale: 0.7 + 0.3 * e,
            ..Pose::REST
        },
        Enter::Soft => Pose {
            opacity,
            scale: 0.96 + 0.04 * e,
            ..Pose::REST
        },
    }
}

/// The pose of an exit of `kind`, `elapsed` after it started: it ends invisible and displaced
/// (it does not return to rest: remove the item when [`exit_done`] says so). Under reduced motion
/// it is the final pose at once.
///
/// ```
/// use std::time::Duration;
/// use mk_ui::motion::{Exit, exit_pose};
/// let end = exit_pose(Exit::Left, Duration::from_secs(1));
/// assert_eq!((end.opacity, end.x, end.y), (0.0, -64.0, 0.0));
/// ```
pub fn exit_pose(kind: Exit, elapsed: Duration) -> Pose {
    let p = progress_of(elapsed, EXIT_DURATION);
    let e = power2_out(p);
    let (x, y) = match kind {
        Exit::Up => (0.0, -20.0 * e),
        Exit::Left => (-64.0 * e, 0.0),
        Exit::Down => (0.0, 24.0 * e),
    };
    Pose {
        opacity: 1.0 - e,
        x,
        y,
        scale: 1.0,
    }
}

/// Linear progress of an effect of length `dur` after `elapsed` (`1.0` under reduced motion).
fn progress_of(elapsed: Duration, dur: Duration) -> f32 {
    let t0 = now();
    progress(t0, dur, t0 + elapsed)
}

/// Whether the exit that started at `started` has finished at `at` (or reduced motion is on): the
/// moment to remove the item and fire the "closed" callback. `false` for `None`.
///
/// ```
/// use std::time::{Duration, Instant};
/// use mk_ui::motion::exit_done_at;
/// let t0 = Instant::now();
/// assert!(!exit_done_at(None, t0));
/// assert!(exit_done_at(Some(t0), t0 + Duration::from_secs(1)));
/// ```
pub fn exit_done_at(started: Option<Instant>, at: Instant) -> bool {
    started.is_some_and(|s| progress(s, EXIT_DURATION, at) >= 1.0)
}

/// [`exit_done_at`] at the motion clock.
pub fn exit_done(started: Option<Instant>) -> bool {
    exit_done_at(started, now())
}

/// Puts `el` in `pose`: relative offset and opacity on a wrapper div; the scale (when `size` is
/// known) by shrinking a fixed-size box around it.
fn posed(el: impl IntoElement, pose: Pose, size: Option<Size<Pixels>>, running: bool) -> Div {
    let scales = size.filter(|_| (pose.scale - 1.0).abs() > f32::EPSILON);
    let content: AnyElement = match scales {
        Some(size) => scaled_box(el, size, pose.scale, pose.scale).into_any_element(),
        None => el.into_any_element(),
    };
    div()
        .relative()
        .left(px(pose.x))
        .top(px(pose.y))
        .opacity(pose.opacity)
        .child(content)
        .children(drive_frames(running))
}

/// Entrance of item `index` of a container that started at `started` (`None`: already in place),
/// with the default stagger of `kind` ([`Enter::timing`]). `Pop` / `Soft` animate opacity only
/// here; use [`enter_sized`] for their scale.
///
/// The container keeps one `Option<Instant>` (from [`now`](super::now)) and passes it to every
/// item with the item's index: that is the single animation, the items derive their own progress.
/// Items ask for frames only until their own turn ends, so a settled list asks for nothing; under
/// reduced motion everything is in place at once.
///
/// The result is a wrapper `div` (position `relative`, opacity, offset).
///
/// ```
/// use std::time::Instant;
/// use gpui::{div, ParentElement};
/// use mk_ui::motion::{Enter, enter, now};
///
/// let entered_at: Option<Instant> = Some(now()); // set when the list is created
/// let rows = (0..5).map(|i| enter(div().child(format!("Row {i}")), Enter::Rise, i, entered_at));
/// # let _ = rows.count();
/// ```
pub fn enter(el: impl IntoElement, kind: Enter, index: usize, started: Option<Instant>) -> Div {
    enter_with(el, kind, None, index, kind.timing(), started)
}

/// [`enter`] with the item's natural `size`, so `Pop` and `Soft` really scale (`el` must fill its
/// box, `size_full()`).
///
/// ```
/// use gpui::{div, px, size, ParentElement, Styled};
/// use mk_ui::motion::{Enter, enter_sized, now};
///
/// let card = enter_sized(
///     div().size_full().child("Hello"),
///     Enter::Pop,
///     size(px(240.), px(120.)),
///     0,
///     Some(now()),
/// );
/// # let _ = card;
/// ```
pub fn enter_sized(
    el: impl IntoElement,
    kind: Enter,
    size: Size<Pixels>,
    index: usize,
    started: Option<Instant>,
) -> Div {
    enter_with(el, kind, Some(size), index, kind.timing(), started)
}

/// The general form: optional natural `size` (for the scale) and an explicit [`Stagger`] such as
/// `Stagger::MENU` or `Stagger::FORM`.
pub fn enter_with(
    el: impl IntoElement,
    kind: Enter,
    size: Option<Size<Pixels>>,
    index: usize,
    timing: Stagger,
    started: Option<Instant>,
) -> Div {
    let elapsed = started.map(|s| now().saturating_duration_since(s));
    let (pose, running) = match elapsed {
        // One item's end: the container total for `index + 1` items minus the earlier gaps.
        Some(elapsed) => (
            enter_pose(kind, index, timing, elapsed),
            !timing.is_done(elapsed, index + 1),
        ),
        None => (Pose::REST, false),
    };
    posed(el, pose, size, running)
}

/// Exit of an item that started leaving at `started` (`None`: not leaving, fully visible). It
/// ends invisible, displaced 20 px up, 64 px left or 24 px down: remove the item when
/// [`exit_done`] is true (that is the web `onComplete`). Under reduced motion it is gone at once
/// (`exit_done` is true immediately), so the "closed" callback should not wait for the animation.
///
/// ```
/// use std::time::Instant;
/// use gpui::{div, ParentElement};
/// use mk_ui::motion::{Exit, exit, exit_done, now};
///
/// let leaving_since: Option<Instant> = Some(now());
/// let toast = exit(div().child("Saved"), Exit::Left, leaving_since);
/// // In `render`: `if exit_done(self.leaving_since) { /* drop the item, fire on_closed */ }`
/// assert!(!exit_done(None));
/// # let _ = toast;
/// ```
pub fn exit(el: impl IntoElement, kind: Exit, started: Option<Instant>) -> Div {
    let at = now();
    let (pose, running) = match started {
        Some(s) => {
            let elapsed = at.saturating_duration_since(s);
            (exit_pose(kind, elapsed), !exit_done_at(started, at))
        }
        None => (Pose::REST, false),
    };
    posed(el, pose, None, running)
}

#[cfg(test)]
mod tests {
    use gpui::{Context, IntoElement, ParentElement, Render, Styled, TestAppContext, Window};
    use gpui::{div, px, size};

    use super::super::testing::{self, FrameProbe, freeze_clock, reduced_motion_override};
    use super::*;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn web_durations_and_default_stagger() {
        assert_eq!(Enter::Rise.duration(), ms(500));
        assert_eq!(Enter::Soft.duration(), ms(500));
        assert_eq!(Enter::Pop.duration(), ms(300));
        assert_eq!(Enter::Rise.timing().gap, ms(50));
        assert_eq!(EXIT_DURATION, ms(500));
    }

    #[test]
    fn rise_starts_up_and_hidden_then_lands() {
        let _r = reduced_motion_override(false);
        let t = Enter::Rise.timing();
        let start = enter_pose(Enter::Rise, 0, t, Duration::ZERO);
        assert_eq!((start.y, start.opacity, start.scale), (-20.0, 0.0, 1.0));
        let mid = enter_pose(Enter::Rise, 0, t, ms(100));
        assert!(mid.y > -20.0 && mid.y < 0.0 && mid.opacity > 0.0 && mid.opacity < 1.0);
        // Opacity lags the position: e^2 <= e.
        assert!(mid.opacity < 1.0 - mid.y / -20.0 + 1e-6);
        assert_eq!(enter_pose(Enter::Rise, 0, t, ms(500)), Pose::REST);
    }

    #[test]
    fn pop_scales_from_70_percent_and_overshoots() {
        let _r = reduced_motion_override(false);
        let t = Enter::Pop.timing();
        let start = enter_pose(Enter::Pop, 0, t, Duration::ZERO);
        assert!(close(start.scale, 0.7) && start.opacity == 0.0);
        let peak = (0..300)
            .step_by(5)
            .map(|m| enter_pose(Enter::Pop, 0, t, ms(m)).scale)
            .fold(0.0, f32::max);
        assert!(peak > 1.0, "POP overshoots the final scale, peak {peak}");
        assert_eq!(enter_pose(Enter::Pop, 0, t, ms(300)), Pose::REST);
        let soft = enter_pose(Enter::Soft, 0, Enter::Soft.timing(), Duration::ZERO);
        assert!(close(soft.scale, 0.96));
    }

    #[test]
    fn items_start_one_gap_apart() {
        let _r = reduced_motion_override(false);
        let t = Enter::Rise.timing();
        // 60 ms in: item 0 has begun, item 1 (starts at 50 ms) barely, item 2 (100 ms) not yet.
        let p: Vec<Pose> = (0..3)
            .map(|i| enter_pose(Enter::Rise, i, t, ms(60)))
            .collect();
        assert!(p[0].opacity > p[1].opacity && p[1].opacity > 0.0);
        assert_eq!((p[2].opacity, p[2].y), (0.0, -20.0), "not started: hidden");
        // The last of 3 lands at 100 + 500.
        assert_ne!(enter_pose(Enter::Rise, 2, t, ms(550)), Pose::REST);
        assert_eq!(enter_pose(Enter::Rise, 2, t, ms(600)), Pose::REST);
        // A preset timing is honoured.
        let menu = enter_pose(Enter::Soft, 0, Stagger::MENU, ms(50));
        assert_eq!(menu.opacity, 0.0, "MENU waits 100 ms");
    }

    #[test]
    fn exits_end_displaced_and_invisible() {
        let _r = reduced_motion_override(false);
        let start = exit_pose(Exit::Up, Duration::ZERO);
        assert_eq!(start, Pose::REST);
        for (kind, x, y) in [
            (Exit::Up, 0.0, -20.0),
            (Exit::Left, -64.0, 0.0),
            (Exit::Down, 0.0, 24.0),
        ] {
            let end = exit_pose(kind, ms(500));
            assert!(close(end.x, x) && close(end.y, y) && end.opacity.abs() < 1e-6);
            let mid = exit_pose(kind, ms(100));
            assert!(mid.opacity > 0.0 && mid.opacity < 1.0, "{kind:?} {mid:?}");
        }
        let t0 = now();
        assert!(!exit_done_at(None, t0 + ms(9000)));
        assert!(!exit_done_at(Some(t0), t0 + ms(499)));
        assert!(exit_done_at(Some(t0), t0 + ms(500)));
    }

    #[test]
    fn reduced_motion_is_the_final_state_at_once() {
        let _r = reduced_motion_override(true);
        for kind in [Enter::Rise, Enter::Pop, Enter::Soft] {
            assert_eq!(
                enter_pose(kind, 3, kind.timing(), Duration::ZERO),
                Pose::REST,
                "{kind:?}"
            );
        }
        // An exit is over (hidden) at once, and the callback moment is immediate.
        let end = exit_pose(Exit::Down, Duration::ZERO);
        assert_eq!(end.opacity, 0.0);
        let t0 = now();
        assert!(exit_done_at(Some(t0), t0));
        assert!(!exit_done_at(None, t0));
    }

    struct List {
        entered_at: Option<Instant>,
        leaving_since: Option<Instant>,
    }

    impl Render for List {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let rows = (0..4).map(|i| {
                enter(
                    div().h(px(24.)).child(format!("Row {i}")),
                    Enter::Rise,
                    i,
                    self.entered_at,
                )
            });
            div()
                .size_full()
                .children(rows)
                .child(enter_sized(
                    div().size_full().child("Pop"),
                    Enter::Pop,
                    size(px(80.), px(30.)),
                    0,
                    self.entered_at,
                ))
                .child(exit(div().child("Bye"), Exit::Up, self.leaving_since))
        }
    }

    #[gpui::test]
    fn a_list_asks_for_frames_only_until_the_last_item_lands(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| List {
            entered_at: None,
            leaving_since: None,
        });
        testing::assert_idle(vcx);

        view.update(vcx, |v, _| v.entered_at = Some(now()));
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert!(probe.requested() > 0);
        testing::settle(vcx);
        testing::assert_idle(vcx);

        // An exit runs and then stays quiet (the item is hidden, the caller removes it).
        view.update(vcx, |v, _| v.leaving_since = Some(now()));
        let probe = FrameProbe::start();
        testing::render_frame(vcx);
        assert!(probe.requested() > 0);
        testing::settle(vcx);
        testing::assert_idle(vcx);
        assert!(view.read_with(vcx, |v, _| exit_done(v.leaving_since)));
    }

    #[gpui::test]
    fn reduced_motion_list_is_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = crate::testing::open_window(cx, |_, _| List {
            entered_at: None,
            leaving_since: None,
        });
        view.update(vcx, |v, _| {
            v.entered_at = Some(now());
            v.leaving_since = Some(now());
        });
        testing::assert_idle(vcx);
    }
}
