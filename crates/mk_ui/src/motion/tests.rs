//! Tests of the motion layer core (lote 1a). Each test pins reduced motion on its own thread
//! (`reduced_motion_override`) so the machine's "Show animations" setting cannot change them.

use std::time::Duration;

use gpui::{
    Bounds, Context, Hsla, IntoElement, ParentElement, Render, Rgba, Styled, TestAppContext,
    Window, div, point, px, size,
};
use mk_theme::Theme;

use super::testing::{self, FrameProbe, freeze_clock, reduced_motion_override};
use super::*;

const MS: fn(u64) -> Duration = Duration::from_millis;

fn close(a: f32, b: f32, eps: f32) -> bool {
    (a - b).abs() <= eps
}

// --- Tween --------------------------------------------------------------------------------------

#[test]
fn tween_runs_from_start_to_target_and_stops() {
    let _r = reduced_motion_override(false);
    let t0 = now();
    let mut tw = Tween::new(0.0_f32);
    tw.to_at(100.0, MS(400), ease::WIPE, t0);
    assert!(tw.is_running_at(t0));
    assert_eq!(tw.value_at(t0), 0.0);
    let mid = tw.value_at(t0 + MS(200));
    assert!(mid > 0.0 && mid < 100.0, "{mid}");
    assert_eq!(tw.value_at(t0 + MS(400)), 100.0);
    assert!(!tw.is_running_at(t0 + MS(400)));
    assert_eq!(tw.value_at(t0 + MS(5000)), 100.0);
}

#[test]
fn tween_retarget_midway_does_not_jump() {
    let _r = reduced_motion_override(false);
    let t0 = now();
    let mut tw = Tween::new(0.0_f32);
    tw.to_at(100.0, duration::BASE, ease::SWATCH, t0);
    let at = t0 + MS(150);
    let before = tw.value_at(at);
    tw.to_at(-50.0, duration::BASE, ease::SWATCH, at);
    let after = tw.value_at(at);
    assert!(
        close(before, after, 1e-4),
        "jumped from {before} to {after}"
    );
    // ...and keeps moving continuously toward the new target.
    let next = tw.value_at(at + MS(16));
    assert!((next - after).abs() < 20.0, "{after} -> {next}");
    assert_eq!(tw.value_at(at + duration::BASE), -50.0);
}

#[test]
fn tween_same_target_is_a_noop_and_set_jumps() {
    let _r = reduced_motion_override(false);
    let t0 = now();
    let mut tw = Tween::new(0.0_f32);
    tw.to_at(10.0, MS(400), ease::WIPE, t0);
    let v = tw.value_at(t0 + MS(100));
    // Calling `to` again every render must not restart the run.
    tw.to_at(10.0, MS(400), ease::WIPE, t0 + MS(100));
    assert_eq!(tw.value_at(t0 + MS(100)), v);
    assert!(!tw.is_running_at(t0 + MS(400)));
    tw.set(3.0);
    assert_eq!(tw.value_at(t0), 3.0);
    assert!(!tw.is_running_at(t0));
}

#[test]
fn tween_overshoots_with_swatch() {
    let _r = reduced_motion_override(false);
    let t0 = now();
    let mut tw = Tween::new(0.0_f32);
    tw.to_at(100.0, duration::BASE, ease::SWATCH, t0);
    let max = (0..=45)
        .map(|i| tw.value_at(t0 + MS(i * 10)))
        .fold(f32::MIN, f32::max);
    assert!(max > 100.0, "SWATCH overshoots the target: {max}");
}

#[test]
fn tween_of_bounds_interpolates_every_edge() {
    let _r = reduced_motion_override(false);
    let a = Bounds::new(point(px(0.), px(0.)), size(px(40.), px(20.)));
    let b = Bounds::new(point(px(100.), px(10.)), size(px(80.), px(40.)));
    let t0 = now();
    let mut tw = Tween::new(a);
    tw.to_at(b, MS(100), ease::IN_OUT, t0);
    let m = tw.value_at(t0 + MS(50));
    assert!(close(f32::from(m.origin.x), 50.0, 0.5), "{m:?}");
    assert!(close(f32::from(m.size.width), 60.0, 0.5), "{m:?}");
    assert_eq!(tw.value_at(t0 + MS(100)), b);
}

#[test]
fn tween_under_reduced_motion_is_at_the_target_at_once() {
    let _r = reduced_motion_override(true);
    let t0 = now();
    let mut tw = Tween::new(0.0_f32);
    tw.to_at(100.0, duration::SLOW, ease::SWATCH, t0);
    assert_eq!(tw.value_at(t0), 100.0);
    assert!(!tw.is_running_at(t0));
}

// --- SpringValue --------------------------------------------------------------------------------

#[test]
fn spring_follows_the_analytic_solution() {
    let _r = reduced_motion_override(false);
    for s in [spring::PRESS, spring::DOCK_PILL, spring::UNDERLAY] {
        let mut v = SpringValue::new(0.0, s);
        v.set_target(1.0);
        let mut t = 0.0;
        for _ in 0..60 {
            v.step(1.0 / 120.0);
            t += 1.0 / 120.0;
            if v.is_settled() {
                break;
            }
            let want = s.position(t);
            assert!(
                close(v.value(), want, 0.01),
                "{s:?} at {t}: {} vs {want}",
                v.value()
            );
        }
    }
}

#[test]
fn spring_converges_and_stops() {
    let _r = reduced_motion_override(false);
    let mut v = SpringValue::new(0.0, spring::PRESS);
    v.set_target(240.0);
    assert!(!v.is_settled());
    let mut frames = 0;
    while !v.is_settled() {
        v.step(1.0 / 60.0);
        frames += 1;
        assert!(
            frames < 60 * 10,
            "never settled: x={} v={}",
            v.value(),
            v.velocity()
        );
    }
    assert_eq!(v.value(), 240.0);
    assert_eq!(v.velocity(), 0.0);
    // PRESS (400/10) is under-damped: it takes about its web settle time, not forever.
    let secs = frames as f32 / 60.0;
    assert!(secs < spring::PRESS.settle_secs() * 2.0, "{secs}s");
    // At rest, more steps change nothing.
    assert_eq!(v.step(1.0), 240.0);
    assert!(v.is_settled());
}

#[test]
fn spring_retarget_keeps_position_and_velocity() {
    let _r = reduced_motion_override(false);
    let mut v = SpringValue::new(0.0, spring::DOCK_PILL);
    v.set_target(100.0);
    for _ in 0..6 {
        v.step(1.0 / 60.0);
    }
    let (x, vel) = (v.value(), v.velocity());
    assert!(vel > 0.0);
    v.set_target(-100.0);
    assert_eq!(v.value(), x, "no jump on retarget");
    assert_eq!(v.velocity(), vel, "the momentum is kept");
    // Still moving forward for a moment (inertia), then it turns around and lands.
    v.step(1.0 / 240.0);
    assert!(v.value() > x);
    v.step(5.0);
    assert!(v.is_settled());
    assert_eq!(v.value(), -100.0);
}

#[test]
fn spring_under_reduced_motion_jumps() {
    let _r = reduced_motion_override(true);
    let mut v = SpringValue::new(0.0, spring::PRESS);
    v.set_target(50.0);
    assert!(v.is_settled());
    assert_eq!(v.value(), 50.0);
    v.kick(1000.0);
    assert!(v.is_settled());
}

#[test]
fn spring_kick_springs_back() {
    let _r = reduced_motion_override(false);
    let mut v = SpringValue::new(10.0, spring::UNDERLAY);
    v.kick(500.0);
    assert!(!v.is_settled());
    v.step(0.05);
    assert!(v.value() > 10.0);
    v.step(5.0);
    assert!(v.is_settled());
    assert_eq!(v.value(), 10.0);
}

// --- Lerp ---------------------------------------------------------------------------------------

#[test]
fn lerp_geometry_and_colours() {
    assert_eq!(lerp(px(10.), px(20.), 0.25), px(12.5));
    assert_eq!(lerp(2.0_f32, 4.0, 1.5), 5.0, "extrapolates for overshoot");
    let s = lerp(size(px(0.), px(10.)), size(px(10.), px(20.)), 0.5);
    assert_eq!(s, size(px(5.), px(15.)));

    let black = Rgba {
        r: 0.,
        g: 0.,
        b: 0.,
        a: 1.,
    };
    let white = Rgba {
        r: 1.,
        g: 1.,
        b: 1.,
        a: 1.,
    };
    let grey = lerp(black, white, 0.5);
    assert!(close(grey.r, 0.5, 1e-6) && grey.a == 1.0);
    assert_eq!(lerp(black, white, 1.4).r, 1.0, "colour channels clamp");

    // Hue takes the short way round: 0.9 -> 0.1 passes through 0.0, not 0.5.
    let a = Hsla {
        h: 0.9,
        s: 1.,
        l: 0.5,
        a: 1.,
    };
    let b = Hsla { h: 0.1, ..a };
    let m = lerp(a, b, 0.5);
    assert!(m.h < 0.01 || m.h > 0.99, "{}", m.h);
    // A grey end borrows the other hue (no rainbow through the wheel).
    let g = Hsla {
        h: 0.5,
        s: 0.,
        l: 0.5,
        a: 1.,
    };
    assert!(close(lerp(g, a, 0.5).h, 0.9, 1e-6));
}

// --- stagger ------------------------------------------------------------------------------------

#[test]
fn stagger_offsets_each_item() {
    let _r = reduced_motion_override(false);
    let (item, gap, delay) = (MS(350), MS(40), MS(100));
    assert_eq!(stagger(0.0, 0, item, gap, delay), 0.0);
    assert_eq!(
        stagger(0.1, 0, item, gap, delay),
        0.0,
        "waits for the delay"
    );
    assert!(close(stagger(0.275, 0, item, gap, delay), 0.5, 1e-4));
    assert!(close(stagger(0.315, 1, item, gap, delay), 0.5, 1e-4));
    assert_eq!(stagger(0.13, 1, item, gap, delay), 0.0);
    assert_eq!(stagger(10.0, 9, item, gap, delay), 1.0);
    // Monotonic per item and ordered across items.
    for i in 0..5 {
        let mut prev = 0.0;
        for k in 0..=100 {
            let p = stagger(k as f32 * 0.01, i, item, gap, delay);
            assert!(p >= prev);
            prev = p;
        }
    }
    let s = Stagger::MENU;
    assert_eq!(s.total(5), MS(100 + 4 * 40 + 350));
    assert_eq!(s.total(0), Duration::ZERO);
    assert!(!s.is_done(MS(400), 5));
    assert!(s.is_done(MS(610), 5));
    assert_eq!(s.progress(MS(275), 0), stagger(0.275, 0, item, gap, delay));
}

#[test]
fn stagger_under_reduced_motion_is_done() {
    let _r = reduced_motion_override(true);
    assert_eq!(stagger(0.0, 7, MS(350), MS(40), MS(100)), 1.0);
    assert!(Stagger::FLOW.is_done(Duration::ZERO, 20));
}

// --- reduced motion -----------------------------------------------------------------------------

#[test]
fn reduced_motion_sources() {
    {
        let _r = reduced_motion_override(true);
        assert!(reduced_motion());
        assert_eq!(progress(now(), MS(450), now()), 1.0);
        {
            let _inner = reduced_motion_override(false);
            assert!(!reduced_motion());
        }
        assert!(reduced_motion(), "guards nest and restore");
    }
    // The system reading is cached and stable (no panic, same answer twice).
    assert_eq!(system_prefers_reduced(), refresh_system_motion());
    assert_eq!(MotionPreference::default(), MotionPreference::System);
    let _r = reduced_motion_override(false);
    let start = now();
    assert_eq!(progress(start, MS(400), start + MS(100)), 0.25);
    assert_eq!(progress(start, Duration::ZERO, start), 1.0);
    assert_eq!(progress(start + MS(10), MS(400), start), 0.0);
}

// --- state layer, disabled, elevation, durations ----------------------------------------------

#[test]
fn state_layer_is_8_and_10_percent() {
    let fg = Rgba {
        r: 1.,
        g: 1.,
        b: 1.,
        a: 1.,
    };
    let bg = Rgba {
        r: 0.,
        g: 0.,
        b: 0.,
        a: 1.,
    };
    assert_eq!(state_layer(fg, bg, Interaction::Rest), bg);
    assert!(close(state_layer(fg, bg, Interaction::Hover).r, 0.08, 1e-6));
    assert!(close(state_layer(fg, bg, Interaction::Focus).r, 0.10, 1e-6));
    assert!(close(state_layer(fg, bg, Interaction::Press).r, 0.10, 1e-6));
    let clear = Rgba { a: 0.5, ..bg };
    assert_eq!(
        state_layer(fg, clear, Interaction::Hover).a,
        0.5,
        "keeps the fill alpha"
    );
    assert_eq!(DISABLED_OPACITY, 0.38);
}

#[test]
fn elevation_uses_the_web_shadow_tokens() {
    for theme in [Theme::dark(), Theme::light(), Theme::oled()] {
        let s = elevation::shadow(&theme);
        let soft = elevation::shadow_soft(&theme);
        assert_eq!(s.len(), 3);
        assert_eq!(soft.len(), 3);
        for (layer, (x, y, blur, alpha)) in s.iter().zip(mk_theme::tokens::shadow::SHADOW) {
            assert_eq!(layer.offset, point(px(x), px(y)));
            assert_eq!(layer.blur_radius, px(blur));
            assert!(close(layer.color.a, alpha, 1e-6));
            assert_eq!(layer.color.l, 0.0, "black shadow");
        }
        assert!(soft[0].color.a < s[0].color.a);
    }
}

#[test]
fn durations_are_the_web_scale() {
    assert_eq!(
        (
            duration::FAST.as_millis(),
            duration::BASE.as_millis(),
            duration::SLOW.as_millis()
        ),
        (250, 450, 700)
    );
}

// --- 0 frames at rest (gpui window) ------------------------------------------------------------

/// A view with one tween, driven like a component would be.
struct Slider {
    x: Tween<f32>,
    renders: usize,
}

impl Render for Slider {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        let x = self.x.tick(window);
        div()
            .size_full()
            .child(div().absolute().left(px(x)).w(px(10.)).h(px(10.)))
    }
}

#[gpui::test]
fn a_settled_view_requests_no_frames(cx: &mut TestAppContext) {
    let _r = reduced_motion_override(false);
    let _clock = freeze_clock();
    let (view, vcx) = crate::testing::open_window(cx, |_, _| Slider {
        x: Tween::new(0.0),
        renders: 0,
    });
    // At rest from the start.
    testing::assert_idle(vcx);

    // Start a 450 ms tween: rendering now asks for frames...
    view.update(vcx, |v, _| v.x.to(100.0, duration::BASE, ease::SWATCH));
    let probe = FrameProbe::start();
    testing::render_frame(vcx);
    assert!(
        probe.requested() > 0,
        "a running tween asks for the next frame"
    );

    // ...until it lands; then nothing.
    testing::settle(vcx);
    assert_eq!(view.read_with(vcx, |v, _| v.x.value()), 100.0);
    testing::assert_idle(vcx);
}

#[gpui::test]
fn reduced_motion_view_never_requests_frames(cx: &mut TestAppContext) {
    let _r = reduced_motion_override(true);
    let (view, vcx) = crate::testing::open_window(cx, |_, _| Slider {
        x: Tween::new(0.0),
        renders: 0,
    });
    view.update(vcx, |v, _| v.x.to(100.0, duration::SLOW, ease::SWATCH));
    testing::assert_idle(vcx);
    assert_eq!(view.read_with(vcx, |v, _| v.x.value()), 100.0);
    assert!(view.read_with(vcx, |v, _| v.renders) > 0);
}

#[test]
#[should_panic(expected = "requested at rest")]
fn the_probe_catches_a_frame_request() {
    let probe = FrameProbe::start();
    note_frame_request();
    probe.assert_none("test");
}
