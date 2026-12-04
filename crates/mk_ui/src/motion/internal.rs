//! Private helpers shared by the motion primitives: the GSAP easings the web uses by name, the
//! event-started effect progress, the frame driver and the scaled box. Not part of the public API
//! (this module is private and is not glob re-exported).

use std::time::{Duration, Instant};

use gpui::{Div, IntoElement, ParentElement, Pixels, Size, Styled, canvas, div, px};

use mk_theme::motion::gsap;

use super::{progress, request_frame};

/// GSAP `power2.out` (a cubic ease-out): `1 - (1 - t)^3`.
pub(super) fn power2_out(t: f32) -> f32 {
    gsap::POWER2_OUT.solve(t)
}

/// GSAP `power2.in` (a cubic ease-in): `t^3`.
pub(super) fn power2_in(t: f32) -> f32 {
    gsap::POWER2_IN.solve(t)
}

/// GSAP `power3.out` (a quartic ease-out): `1 - (1 - t)^4`.
pub(super) fn power3_out(t: f32) -> f32 {
    gsap::POWER3_OUT.solve(t)
}

/// GSAP `power1.inOut` (a quadratic ease-in-out).
pub(super) fn power1_in_out(t: f32) -> f32 {
    gsap::POWER1_IN_OUT.solve(t)
}

/// Linear progress of an event-started effect that is **still running** at `at`: `None` when it
/// was never started, has finished, or reduced motion is on (final state at once).
pub(super) fn run_progress(start: Option<Instant>, total: Duration, at: Instant) -> Option<f32> {
    let p = progress(start?, total, at);
    (p < 1.0).then_some(p)
}

/// A zero-size child that asks for the next frame while it is painted: add it to an element only
/// while its effect runs, so a view at rest asks for nothing.
pub(super) fn drive_frames(running: bool) -> Option<impl IntoElement> {
    running.then(|| {
        canvas(|_, _, _| (), |_, (), window, _| request_frame(window))
            .absolute()
            .w(px(0.0))
            .h(px(0.0))
    })
}

/// A box of fixed `size` whose content is shrunk (or grown, for an overshoot) to `sx` / `sy` of it,
/// centred: the inner box is inset by `size * (1 - s) / 2`. `el` must fill its box
/// (`size_full()`), or it keeps its own size and only the box around it changes.
pub(super) fn scaled_box(el: impl IntoElement, size: Size<Pixels>, sx: f32, sy: f32) -> Div {
    let dx = size.width * ((1.0 - sx) / 2.0);
    let dy = size.height * ((1.0 - sy) / 2.0);
    div()
        .relative()
        .flex_none()
        .w(size.width)
        .h(size.height)
        .child(
            div()
                .absolute()
                .left(dx)
                .right(dx)
                .top(dy)
                .bottom(dy)
                .flex()
                .child(el),
        )
}

/// GSAP `keyframes: [v0, v1, ..]` at overall progress `p` (`0..=1`): the values are evenly spaced
/// in time and each leg eases with `power1.inOut`.
pub(super) fn keyframes(values: &[f32], p: f32) -> f32 {
    let legs = values.len().saturating_sub(1);
    let Some(&last) = values.last() else {
        return 0.0;
    };
    if legs == 0 || p >= 1.0 {
        return last;
    }
    let pos = p.clamp(0.0, 1.0) * legs as f32;
    let i = (pos.floor() as usize).min(legs - 1);
    let local = power1_in_out(pos - i as f32);
    values[i] + (values[i + 1] - values[i]) * local
}
