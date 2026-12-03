//! `Toggle`: stateless on/off switch with animated thumb, track and press expansion.
//!
//! Desktop proportions are `40 × 24` px with a `12 → 16 → 20` px thumb (web is `52 × 32` px with a
//! `16 → 24 → 28` px thumb; see `docs/teoria-de-diseno.md` §4 and §12).

use std::time::Duration;

use gpui::{
    App, ElementId, IntoElement, MouseButton, RenderOnce, Rgba, SharedString, Window, div,
    prelude::*, px,
};
use mk_theme::Theme;

use crate::{
    DISABLED_OPACITY, focus,
    motion::{self, Interaction, Tween, ease, state_layer},
};

type BoolFn = dyn Fn(bool, &mut Window, &mut App) + 'static;

/// Track width in logical pixels (desktop `40 × 24` vs web `52 × 32`).
const TRACK_W: f32 = 40.0;
/// Track height in logical pixels.
const TRACK_H: f32 = 24.0;
/// Focus ring corner radius (`TRACK_H / 2.0`).
const RING_RADIUS: f32 = 12.0;
/// Inner outline border thickness in the off state.
const BORDER_W: f32 = 2.0;
/// Thumb diameter when off.
const THUMB_OFF: f32 = 12.0;
/// Thumb diameter when on.
const THUMB_ON: f32 = 16.0;
/// Thumb diameter while pressed.
const THUMB_PRESS: f32 = 20.0;
/// Horizontal center of the thumb when off (4 px inner padding inside the 24 px track).
const THUMB_OFF_CX: f32 = 12.0;
/// Horizontal center of the thumb when on.
const THUMB_ON_CX: f32 = 28.0;
/// Vertical center of the thumb.
const THUMB_CY: f32 = TRACK_H * 0.5;
/// Minimum margin from the track edges while the thumb expands on press.
const PRESS_MARGIN: f32 = 2.0;
/// Duration of the on/off transition (matches web `switch.css`: `0.3s var(--mk-ease-signature)`).
const TOGGLE_DURATION: Duration = Duration::from_millis(300);
/// Duration of the press thumb expansion/retraction.
const PRESS_DURATION: Duration = Duration::from_millis(150);

fn anim_key(id: &ElementId) -> ElementId {
    ElementId::NamedChild(
        Box::new(id.clone()),
        SharedString::new_static("mk-toggle-anim"),
    )
}

/// Computes `(left, top, diameter)` of the thumb inside the `40 × 24` px track.
pub(crate) fn thumb_geometry(progress: f32, press: f32) -> (f32, f32, f32) {
    let t = progress.clamp(0.0, 1.0);
    let p = press.clamp(0.0, 1.0);
    let base_d = motion::lerp(THUMB_OFF, THUMB_ON, t);
    let diameter = motion::lerp(base_d, THUMB_PRESS, p);
    let radius = diameter * 0.5;
    let raw_cx = motion::lerp(THUMB_OFF_CX, THUMB_ON_CX, t);
    let min_cx = PRESS_MARGIN + radius;
    let max_cx = TRACK_W - PRESS_MARGIN - radius;
    let cx = raw_cx.clamp(min_cx, max_cx);
    (cx - radius, THUMB_CY - radius, diameter)
}

struct ToggleAnimState {
    progress: Tween<f32>,
    press: Tween<f32>,
    initialized: bool,
}

impl ToggleAnimState {
    fn new(on: bool) -> Self {
        Self {
            progress: Tween::new(if on { 1.0 } else { 0.0 }),
            press: Tween::new(0.0),
            initialized: false,
        }
    }

    fn sync(&mut self, on: bool, interactive: bool, window: &Window) -> (f32, f32) {
        let target = if on { 1.0 } else { 0.0 };
        if !self.initialized {
            self.progress.set(target);
            self.press.set(0.0);
            self.initialized = true;
        } else {
            self.progress.to(target, TOGGLE_DURATION, ease::SIGNATURE);
            if !interactive {
                self.press.set(0.0);
            }
        }
        (self.progress.tick(window), self.press.tick(window))
    }

    fn set_press(&mut self, pressed: bool) -> bool {
        let target = if pressed { 1.0 } else { 0.0 };
        if self.press.target() == target {
            return false;
        }
        self.press.to(target, PRESS_DURATION, ease::SIGNATURE);
        true
    }
}

/// Stateless on/off switch (`40 × 24` px capsule).
///
/// Off paints a `surface_4` track with a 2 px `outline` inner border and a `12` px `outline`
/// thumb centered at `x = 12`. On paints an `accent` track and a `16` px `on_accent` thumb
/// centered at `x = 28`. While pressed with the pointer, the thumb expands to `20` px.
///
/// Transitions run with [`ease::SIGNATURE`](crate::motion::ease::SIGNATURE) (`300` ms on/off,
/// `150` ms press), retarget smoothly mid-flight, request zero frames at rest, and snap
/// immediately on mount or under [`reduced_motion`](crate::motion::reduced_motion).
///
/// Parity note: desktop scales the web `52 × 32` px switch (`16 → 24 → 28` px thumb) to
/// `40 × 24` px (`12 → 16 → 20` px thumb) to fit desktop density (`docs/teoria-de-diseno.md` §4).
///
/// ```ignore
/// Toggle::new("reduce-motion", &theme)
///     .on(true)
///     .on_change(|on, _, cx| { /* store */ })
/// ```
#[derive(IntoElement)]
pub struct Toggle {
    id: SharedString,
    theme: Theme,
    on: bool,
    disabled: bool,
    focusable: bool,
    on_change: Option<Box<BoolFn>>,
}

impl Toggle {
    /// Creates a new switch in the off state.
    ///
    /// ```ignore
    /// Toggle::new("dark-mode", &theme).on(true)
    /// ```
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            on: false,
            disabled: false,
            focusable: true,
            on_change: None,
        }
    }

    /// Keyboard focus (tab stop + ring; `Space` / `Enter` flip it). On by default; a disabled
    /// toggle or one without `on_change` is never focusable.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Sets whether the switch is on (`true`) or off (`false`).
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }

    /// Dimmed (`DISABLED_OPACITY`), inert and not focusable.
    ///
    /// ```ignore
    /// Toggle::new("locked", &theme).on(true).disabled(true)
    /// ```
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Called with the *new* value when clicked or activated via `Space` / `Enter`.
    pub fn on_change(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Box::new(f));
        self
    }
}

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let on = self.on;
        let disabled = self.disabled;
        let interactive = !disabled && self.on_change.is_some();
        let id = ElementId::from(self.id.clone());
        let focus = (interactive && self.focusable).then(|| focus::handle(window, cx, &id));

        let anim = window.use_keyed_state(anim_key(&id), cx, |_, _| ToggleAnimState::new(on));
        let (t, p) = anim.update(cx, |s, _| s.sync(on, interactive, window));

        let t_clamped = t.clamp(0.0, 1.0);
        let track_bg = motion::lerp(c.surface_4, c.accent, t_clamped);
        let track_fg = motion::lerp(c.text, c.on_accent, t_clamped);
        let track_hover = state_layer(track_fg, track_bg, Interaction::Hover);

        let border_color = motion::lerp(
            c.outline,
            Rgba {
                a: 0.0,
                ..c.outline
            },
            t_clamped,
        );

        let thumb_bg = motion::lerp(c.outline, c.on_accent, t_clamped);
        let thumb_hover = state_layer(track_fg, thumb_bg, Interaction::Hover);
        let (thumb_left, thumb_top, thumb_size) = thumb_geometry(t_clamped, p);

        let group = SharedString::from(format!("mk-toggle-{}", anim.entity_id().as_u64()));
        let thumb_selector = format!("{}-thumb", self.id);

        let thumb = div()
            .debug_selector(move || thumb_selector)
            .absolute()
            .left(px(thumb_left))
            .top(px(thumb_top))
            .size(px(thumb_size))
            .rounded_full()
            .bg(thumb_bg)
            .when(interactive, |d| {
                d.group_hover(group.clone(), move |s| s.bg(thumb_hover))
            });

        let mut el = div()
            .id(id.clone())
            .relative()
            .occlude()
            .w(px(TRACK_W))
            .h(px(TRACK_H))
            .flex_none()
            .rounded_full()
            .bg(track_bg)
            .when(disabled, |d| d.opacity(DISABLED_OPACITY))
            .when(interactive, |d| {
                d.group(group)
                    .cursor_pointer()
                    .hover(move |s| s.bg(track_hover))
            })
            .when(border_color.a > 0.001, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(0.0))
                        .left(px(0.0))
                        .size_full()
                        .rounded_full()
                        .border(px(BORDER_W))
                        .border_color(border_color),
                )
            })
            .child(thumb);

        if interactive {
            let anim_down = anim.clone();
            let anim_up = anim.clone();
            let anim_up_out = anim;
            el = el
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    let changed = anim_down.update(cx, |s, cx| {
                        let changed = s.set_press(true);
                        if changed {
                            cx.notify();
                        }
                        changed
                    });
                    if changed {
                        window.refresh();
                    }
                })
                .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                    let changed = anim_up.update(cx, |s, cx| {
                        let changed = s.set_press(false);
                        if changed {
                            cx.notify();
                        }
                        changed
                    });
                    if changed {
                        window.refresh();
                    }
                })
                .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                    let changed = anim_up_out.update(cx, |s, cx| {
                        let changed = s.set_press(false);
                        if changed {
                            cx.notify();
                        }
                        changed
                    });
                    if changed {
                        window.refresh();
                    }
                });
            if let Some(f) = self.on_change {
                el = el.on_click(move |_, w, cx| f(!on, w, cx));
            }
        }

        focus::wire(el, focus, &id, RING_RADIUS, self.theme.focus_ring())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{
        Bounds, Context, Modifiers, MouseDownEvent, MouseUpEvent, Pixels, Point, Render,
        TestAppContext, VisualTestContext, point,
    };

    use super::*;
    use crate::motion::testing::{
        self, FrameProbe, advance, freeze_clock, reduced_motion_override, render_frame,
    };

    fn approx(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn thumb_geometry_matches_off_on_and_pressed_specs() {
        let (l, t, d) = thumb_geometry(0.0, 0.0);
        assert!(approx(l, 6.0) && approx(t, 6.0) && approx(d, 12.0));

        let (l, t, d) = thumb_geometry(1.0, 0.0);
        assert!(approx(l, 20.0) && approx(t, 4.0) && approx(d, 16.0));

        let (l, t, d) = thumb_geometry(0.0, 1.0);
        assert!(approx(l, 2.0) && approx(t, 2.0) && approx(d, 20.0));

        let (l, t, d) = thumb_geometry(1.0, 1.0);
        assert!(approx(l, 18.0) && approx(t, 2.0) && approx(d, 20.0));

        for step in 0..=100 {
            let p = step as f32 / 100.0;
            for press in [0.0, 0.5, 1.0] {
                let (l, t, d) = thumb_geometry(p, press);
                assert!(l >= PRESS_MARGIN - 1e-4, "left {l} < margin");
                assert!(
                    l + d <= TRACK_W - PRESS_MARGIN + 1e-4,
                    "right {} > track",
                    l + d
                );
                assert!(t >= PRESS_MARGIN - 1e-4, "top {t} < margin");
                assert!(
                    t + d <= TRACK_H - PRESS_MARGIN + 1e-4,
                    "bottom {} > track",
                    t + d
                );
            }
        }
    }

    #[test]
    fn anim_state_retargeting_mid_flight_does_not_jump() {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();

        let mut state = ToggleAnimState::new(false);
        assert!(!state.progress.is_running());
        assert!(approx(state.progress.value(), 0.0));

        state.progress.to(1.0, TOGGLE_DURATION, ease::SIGNATURE);
        assert!(state.progress.is_running());

        advance(Duration::from_millis(120));
        let before = state.progress.value();
        assert!(before > 0.0 && before < 1.0, "mid-flight: {before}");

        state.progress.to(0.0, TOGGLE_DURATION, ease::SIGNATURE);
        let after = state.progress.value();
        assert!(approx(before, after), "jumped {before} -> {after}");

        advance(TOGGLE_DURATION);
        assert!(!state.progress.is_running());
        assert!(approx(state.progress.value(), 0.0));
    }

    struct ToggleHarness {
        theme: Theme,
        on: bool,
        disabled: bool,
        focusable: bool,
        changes: Rc<Cell<u32>>,
        last: Rc<Cell<Option<bool>>>,
    }

    impl ToggleHarness {
        fn new(on: bool) -> Self {
            Self {
                theme: Theme::dark(),
                on,
                disabled: false,
                focusable: true,
                changes: Rc::new(Cell::new(0)),
                last: Rc::new(Cell::new(None)),
            }
        }
    }

    impl Render for ToggleHarness {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let changes = self.changes.clone();
            let last = self.last.clone();
            let entity = cx.entity();
            div().size_full().p(px(16.0)).child(
                Toggle::new("tg", &self.theme)
                    .on(self.on)
                    .disabled(self.disabled)
                    .focusable(self.focusable)
                    .on_change(move |next, _, cx| {
                        changes.set(changes.get() + 1);
                        last.set(Some(next));
                        entity.update(cx, |h, cx| {
                            h.on = next;
                            cx.notify();
                        });
                    }),
            )
        }
    }

    fn bounds(vcx: &mut VisualTestContext, id: &str) -> Bounds<Pixels> {
        crate::testing::bounds_of(vcx, id).unwrap_or_else(|| panic!("missing `{id}`"))
    }

    fn mouse_down(vcx: &mut VisualTestContext, position: Point<Pixels>) {
        vcx.simulate_event(MouseDownEvent {
            position,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count: 1,
            first_mouse: false,
        });
        vcx.run_until_parked();
    }

    fn mouse_up(vcx: &mut VisualTestContext, position: Point<Pixels>) {
        vcx.simulate_event(MouseUpEvent {
            position,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count: 1,
        });
        vcx.run_until_parked();
    }

    #[gpui::test]
    fn mount_snaps_to_initial_state_with_zero_frames_at_rest(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();

        for initial in [false, true] {
            let probe = FrameProbe::start();
            let (_view, vcx) = crate::testing::open_window(cx, |_, _| ToggleHarness::new(initial));
            probe.assert_none("initial mount must snap without animating");
            testing::assert_idle(vcx);

            let track = bounds(vcx, "tg");
            assert!(approx(f32::from(track.size.width), TRACK_W));
            assert!(approx(f32::from(track.size.height), TRACK_H));

            let thumb = bounds(vcx, "tg-thumb");
            let (exp_l, exp_t, exp_d) = thumb_geometry(if initial { 1.0 } else { 0.0 }, 0.0);
            assert!(approx(f32::from(thumb.origin.x - track.origin.x), exp_l));
            assert!(approx(f32::from(thumb.origin.y - track.origin.y), exp_t));
            assert!(approx(f32::from(thumb.size.width), exp_d));
            assert!(approx(f32::from(thumb.size.height), exp_d));
        }
    }

    #[gpui::test]
    fn click_flips_on_and_off_and_animates_to_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| ToggleHarness::new(false));
        testing::assert_idle(vcx);

        let probe = FrameProbe::start();
        crate::testing::click_id(vcx, "tg");
        assert!(probe.requested() > 0, "flipping asks for animation frames");
        view.read_with(vcx, |v, _| {
            assert!(v.on);
            assert_eq!(v.changes.get(), 1);
            assert_eq!(v.last.get(), Some(true));
        });

        testing::settle(vcx);
        testing::assert_idle(vcx);

        let track = bounds(vcx, "tg");
        let thumb = bounds(vcx, "tg-thumb");
        assert!(approx(f32::from(thumb.origin.x - track.origin.x), 20.0));
        assert!(approx(f32::from(thumb.size.width), 16.0));

        crate::testing::click_id(vcx, "tg");
        view.read_with(vcx, |v, _| {
            assert!(!v.on);
            assert_eq!(v.changes.get(), 2);
            assert_eq!(v.last.get(), Some(false));
        });
        testing::settle(vcx);
        testing::assert_idle(vcx);

        let thumb = bounds(vcx, "tg-thumb");
        assert!(approx(f32::from(thumb.origin.x - track.origin.x), 6.0));
        assert!(approx(f32::from(thumb.size.width), 12.0));
    }

    #[gpui::test]
    fn keyboard_space_and_enter_flip_toggle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| ToggleHarness::new(false));

        crate::testing::press(vcx, "tab space");
        view.read_with(vcx, |v, _| {
            assert!(v.on);
            assert_eq!(v.changes.get(), 1);
        });
        testing::settle(vcx);
        testing::assert_idle(vcx);

        crate::testing::press(vcx, "enter");
        view.read_with(vcx, |v, _| {
            assert!(!v.on);
            assert_eq!(v.changes.get(), 2);
        });
        testing::settle(vcx);
        testing::assert_idle(vcx);
    }

    struct DisabledRow {
        theme: Theme,
        dis_on: bool,
        ok_on: bool,
        dis_changes: Rc<Cell<u32>>,
    }

    impl Render for DisabledRow {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let dis_changes = self.dis_changes.clone();
            let entity = cx.entity();
            let entity_dis = entity.clone();
            div()
                .flex()
                .flex_row()
                .gap(px(12.0))
                .p(px(16.0))
                .child(
                    Toggle::new("tg-dis", &self.theme)
                        .on(self.dis_on)
                        .disabled(true)
                        .on_change(move |next, _, cx| {
                            dis_changes.set(dis_changes.get() + 1);
                            entity_dis.update(cx, |r, cx| {
                                r.dis_on = next;
                                cx.notify();
                            });
                        }),
                )
                .child(Toggle::new("tg-ok", &self.theme).on(self.ok_on).on_change(
                    move |next, _, cx| {
                        entity.update(cx, |r, cx| {
                            r.ok_on = next;
                            cx.notify();
                        });
                    },
                ))
        }
    }

    #[gpui::test]
    fn disabled_ignores_click_and_is_skipped_by_focus(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let dis_changes = Rc::new(Cell::new(0));
        let dc = dis_changes.clone();
        let (view, vcx) = crate::testing::open_window(cx, move |_, _| DisabledRow {
            theme: Theme::dark(),
            dis_on: false,
            ok_on: false,
            dis_changes: dc,
        });
        testing::assert_idle(vcx);

        crate::testing::click_id(vcx, "tg-dis");
        assert_eq!(dis_changes.get(), 0, "disabled toggle ignores clicks");
        view.read_with(vcx, |r, _| assert!(!r.dis_on));
        testing::assert_idle(vcx);

        crate::testing::press(vcx, "tab space");
        assert_eq!(dis_changes.get(), 0, "Tab skips disabled toggle");
        view.read_with(vcx, |r, _| {
            assert!(!r.dis_on);
            assert!(r.ok_on, "Tab reached tg-ok directly");
        });
        testing::settle(vcx);
        testing::assert_idle(vcx);
    }

    #[gpui::test]
    fn press_expands_thumb_to_20px_and_mouse_up_out_retracts(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| ToggleHarness::new(false));

        let track = bounds(vcx, "tg");
        mouse_down(vcx, track.center());
        advance(PRESS_DURATION);
        render_frame(vcx);

        let thumb = bounds(vcx, "tg-thumb");
        assert!(
            approx(f32::from(thumb.size.width), 20.0) && approx(f32::from(thumb.size.height), 20.0),
            "pressed thumb must expand to 20 px: {thumb:?}"
        );
        assert!(
            approx(f32::from(thumb.origin.x - track.origin.x), 2.0),
            "pressed off thumb stays 2 px inside left edge: {thumb:?}"
        );

        // Release outside the toggle: retracts without flipping.
        mouse_up(vcx, point(px(1.0), px(1.0)));
        view.read_with(vcx, |v, _| assert!(!v.on));
        testing::settle(vcx);
        testing::assert_idle(vcx);

        let thumb = bounds(vcx, "tg-thumb");
        assert!(approx(f32::from(thumb.size.width), 12.0));
        assert!(approx(f32::from(thumb.origin.x - track.origin.x), 6.0));
    }

    #[gpui::test]
    fn retargeting_mid_flight_continues_smoothly_without_jumping(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| ToggleHarness::new(false));
        let track = bounds(vcx, "tg");

        view.update(vcx, |v, cx| {
            v.on = true;
            cx.notify();
        });
        render_frame(vcx);

        advance(Duration::from_millis(60));
        render_frame(vcx);
        let before = bounds(vcx, "tg-thumb");
        assert!(
            before.size.width > px(12.5) && before.size.width < px(15.5),
            "thumb is mid-flight: {before:?}"
        );
        assert!(before.origin.x > track.origin.x + px(6.0));

        // Retarget back to off at the same instant.
        view.update(vcx, |v, cx| {
            v.on = false;
            cx.notify();
        });
        render_frame(vcx);
        let after = bounds(vcx, "tg-thumb");
        assert!(
            approx(f32::from(before.origin.x), f32::from(after.origin.x))
                && approx(f32::from(before.size.width), f32::from(after.size.width)),
            "retarget jumped: {before:?} -> {after:?}"
        );

        testing::settle(vcx);
        testing::assert_idle(vcx);
        let end = bounds(vcx, "tg-thumb");
        assert!(approx(f32::from(end.origin.x - track.origin.x), 6.0));
        assert!(approx(f32::from(end.size.width), 12.0));
    }

    #[gpui::test]
    fn reduced_motion_jumps_immediately_and_stays_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (view, vcx) = crate::testing::open_window(cx, |_, _| ToggleHarness::new(false));
        testing::assert_idle(vcx);

        let probe = FrameProbe::start();
        crate::testing::click_id(vcx, "tg");
        probe.assert_none("reduced motion must not request animation frames");
        testing::assert_idle(vcx);
        view.read_with(vcx, |v, _| assert!(v.on));

        let track = bounds(vcx, "tg");
        let thumb = bounds(vcx, "tg-thumb");
        assert!(approx(f32::from(thumb.origin.x - track.origin.x), 20.0));
        assert!(approx(f32::from(thumb.size.width), 16.0));

        let probe = FrameProbe::start();
        crate::testing::press(vcx, "tab space");
        probe.assert_none("reduced motion keyboard flip must not request frames");
        testing::assert_idle(vcx);
        view.read_with(vcx, |v, _| assert!(!v.on));

        let thumb = bounds(vcx, "tg-thumb");
        assert!(approx(f32::from(thumb.origin.x - track.origin.x), 6.0));
        assert!(approx(f32::from(thumb.size.width), 12.0));
    }
}
