//! The one press wiring every pressable control shares: the web `press()` squash
//! ([`motion::press_squash`]) on **pointer** presses only (the web runs it on mouse focus /
//! `pointerdown`, never on `Enter` / `Space`), an optional `:active` hold scale (the button's
//! `transform: scale(.97)` while held, `button.css:62`, eased 0.2 s `SIGNATURE`), the resting-size
//! measurement the squash needs, and [`focus::wire`].
//!
//! ```ignore
//! let press = Press::new(window, cx, &id, enabled).hold(BUTTON_HOLD_SCALE);
//! let el = div().id(id.clone()).when(press.squashing().is_some(), |d| d.size_full())...;
//! press.finish(el, ButtonRoot { id: &id, focus, ring_radius, ring_color }, window)
//! ```

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Div, ElementId, Entity, FocusHandle, IntoElement, MouseButton, Pixels, Rgba,
    Size, Stateful, Window, canvas, div, prelude::*,
};

use crate::focus;
use crate::motion::{self, Tween, ease};

/// The web button's `:active` scale (`button.css:62`, `transform: scale(.97)`).
pub(crate) const BUTTON_HOLD_SCALE: f32 = 0.97;
/// The `transform` transition of `.mk-button` (`button.css:31`, `0.2s var(--mk-ease-signature)`).
pub(crate) const HOLD_DURATION: Duration = Duration::from_millis(200);

/// Per-control press state, kept across frames with [`press_state`].
#[derive(Clone, Copy)]
pub(crate) struct PressState {
    /// Last pointer press (starts the squash).
    pub(crate) pressed_at: Option<Instant>,
    /// Resting size, measured while not squashing.
    pub(crate) last_size: Option<Size<Pixels>>,
    /// The `:active` hold scale (`1.0` at rest).
    pub(crate) hold: Tween<f32>,
}

impl Default for PressState {
    fn default() -> Self {
        Self {
            pressed_at: None,
            last_size: None,
            hold: Tween::new(1.0),
        }
    }
}

impl PressState {
    fn record_press(&mut self, hold: Option<f32>) {
        self.pressed_at = Some(motion::now());
        if let Some(scale) = hold
            && !motion::reduced_motion()
        {
            self.hold.to(scale, HOLD_DURATION, ease::SIGNATURE);
        }
    }

    fn release(&mut self) {
        if motion::reduced_motion() {
            self.hold.set(1.0);
        } else {
            self.hold.to(1.0, HOLD_DURATION, ease::SIGNATURE);
        }
    }
}

pub(crate) fn press_state(window: &mut Window, cx: &mut App, id: &ElementId) -> Entity<PressState> {
    window.use_keyed_state(
        ElementId::NamedChild(Box::new(id.clone()), "press-state".into()),
        cx,
        |_, _| PressState::default(),
    )
}

fn measured(state: PressState) -> Option<Size<Pixels>> {
    state
        .last_size
        .filter(|s| s.width > gpui::px(0.0) && s.height > gpui::px(0.0))
}

fn hold_active(state: PressState, at: Instant) -> bool {
    state.hold.target() != 1.0 || state.hold.is_running_at(at)
}

/// The resting size to lock while the press squash runs (`None`: not squashing, or not measured).
pub(crate) fn is_squashing(state: PressState, enabled: bool) -> Option<Size<Pixels>> {
    if !enabled
        || motion::reduced_motion()
        || !motion::squash_running(state.pressed_at, motion::now())
    {
        return None;
    }
    measured(state)
}

/// Focus wiring of a button-like root for [`Press::finish`].
pub(crate) struct ButtonRoot<'a> {
    pub(crate) id: &'a ElementId,
    pub(crate) focus: Option<FocusHandle>,
    /// Corner radius of the control (the ring follows it).
    pub(crate) ring_radius: f32,
    pub(crate) ring_color: Rgba,
}

/// The press of one control during one render: read once, then [`Press::attach`] /
/// [`Press::wrap`] (or [`Press::finish`] for button roots with a focus ring).
pub(crate) struct Press {
    entity: Entity<PressState>,
    state: PressState,
    enabled: bool,
    hold: Option<f32>,
}

impl Press {
    pub(crate) fn new(window: &mut Window, cx: &mut App, id: &ElementId, enabled: bool) -> Self {
        let entity = press_state(window, cx, id);
        let state = *entity.read(cx);
        Self {
            entity,
            state,
            enabled,
            hold: None,
        }
    }

    /// Wraps a state that was already read (the legacy [`finalize_button`] path).
    pub(crate) fn from_parts(entity: Entity<PressState>, state: PressState, enabled: bool) -> Self {
        Self {
            entity,
            state,
            enabled,
            hold: None,
        }
    }

    /// Also shrinks to `scale` while the pointer holds the control (the button's `:active`).
    pub(crate) fn hold(mut self, scale: f32) -> Self {
        self.hold = Some(scale);
        self
    }

    /// The resting size to lock while the control is squashed or held: the root should then fill
    /// that box (`size_full()`) instead of sizing itself.
    pub(crate) fn squashing(&self) -> Option<Size<Pixels>> {
        if !self.enabled || motion::reduced_motion() {
            return None;
        }
        let at = motion::now();
        let held = self.hold.is_some() && hold_active(self.state, at);
        if held || motion::squash_running(self.state.pressed_at, at) {
            measured(self.state)
        } else {
            None
        }
    }

    /// Records pointer presses (and releases, for the hold) and measures the resting size. Call it
    /// before [`focus::wire`] so its `prevent_default` still runs (gpui bubbles in reverse order).
    pub(crate) fn attach<E>(&self, mut el: E, window: &Window) -> E
    where
        E: InteractiveElement + ParentElement + Styled,
    {
        if self.enabled {
            let ps = self.entity.clone();
            let hold = self.hold;
            el = el.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                ps.update(cx, |s, _| s.record_press(hold));
                window.refresh();
            });
            if self.hold.is_some() {
                let up = self.entity.clone();
                let up_out = self.entity.clone();
                el = el
                    .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                        up.update(cx, |s, _| s.release());
                        window.refresh();
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                        up_out.update(cx, |s, _| s.release());
                        window.refresh();
                    });
            }
        }
        if self.squashing().is_none() {
            let ps = self.entity.clone();
            el = el.child(
                canvas(
                    move |bounds, _, cx| {
                        ps.update(cx, |s, _| {
                            if s.last_size != Some(bounds.size) {
                                s.last_size = Some(bounds.size);
                            }
                        });
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );
            // A press started before the first prepaint measured the control.
            if self.enabled
                && !motion::reduced_motion()
                && motion::squash_running(self.state.pressed_at, motion::now())
            {
                motion::request_frame(window);
            }
        }
        el
    }

    /// Wraps the (already attached and wired) root in the squash / hold box while it runs.
    pub(crate) fn wrap(&self, el: impl IntoElement, window: &Window) -> AnyElement {
        let Some(size) = self.squashing() else {
            return el.into_any_element();
        };
        let hold = if self.hold.is_some() {
            self.state.hold.tick(window)
        } else {
            1.0
        };
        if hold == 1.0 {
            return motion::press_squash(el, size, self.state.pressed_at).into_any_element();
        }
        // Squash (while it runs) times the hold scale, in one centred box.
        let at = motion::now();
        let squash = motion::squash_at(self.state.pressed_at, at);
        let (sx, sy) = (squash.x * hold, squash.y * hold);
        let dx = size.width * ((1.0 - sx) / 2.0);
        let dy = size.height * ((1.0 - sy) / 2.0);
        if motion::squash_running(self.state.pressed_at, at) {
            motion::request_frame(window);
        }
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
                    .child(el),
            )
            .into_any_element()
    }

    /// [`Press::attach`] + [`focus::wire`] + [`Press::wrap`] on a button-like root.
    pub(crate) fn finish(
        self,
        el: Stateful<Div>,
        root: ButtonRoot<'_>,
        window: &Window,
    ) -> AnyElement {
        let el = self.attach(el.relative(), window);
        let wired = focus::wire(el, root.focus, root.id, root.ring_radius, root.ring_color);
        self.wrap(wired, window)
    }
}

/// The pre-[`Press`] entry point, kept for the callers outside the controls batch (pagination,
/// notification bell, sidebar toggle...). New code uses [`Press::finish`].
#[expect(
    clippy::too_many_arguments,
    reason = "legacy signature kept for callers owned by other batches; Press::finish replaces it"
)]
pub(crate) fn finalize_button(
    el: Stateful<Div>,
    id: &ElementId,
    focus: Option<FocusHandle>,
    ring_radius: f32,
    ring_color: Rgba,
    enabled: bool,
    state_entity: Entity<PressState>,
    state: PressState,
    _squashing: Option<Size<Pixels>>,
    window: &Window,
) -> AnyElement {
    Press::from_parts(state_entity, state, enabled).finish(
        el,
        ButtonRoot {
            id,
            focus,
            ring_radius,
            ring_color,
        },
        window,
    )
}
