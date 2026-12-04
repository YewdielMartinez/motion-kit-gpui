//! The window-level `Esc` interceptor of an open overlay. While the overlay is open it renders
//! [`watch_escape`] every frame; the keyed state (and the keystroke subscription with it) is
//! dropped by gpui the first frame it is not rendered, so a closed overlay intercepts nothing.
//!
//! `Esc` is caught wherever the focus is (a terminal behind a dialog must not receive it); the
//! overlay's own key context still handles it when the focus is inside. It also remembers the
//! direction of the last `Tab` for the modal focus trap ([`super::focus_trap`]).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{App, Context, ElementId, Entity, Modifiers, Subscription, Window};

/// What an `Esc` does (dismiss, close, restore focus first...).
pub(crate) type EscFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

pub(crate) struct EscWatch {
    on_escape: Rc<RefCell<Option<EscFn>>>,
    tab_forward: Rc<Cell<bool>>,
    _sub: Subscription,
}

impl EscWatch {
    fn new(cx: &mut Context<Self>) -> Self {
        let on_escape: Rc<RefCell<Option<EscFn>>> = Rc::new(RefCell::new(None));
        let tab_forward = Rc::new(Cell::new(true));
        let handler = on_escape.clone();
        let dir = tab_forward.clone();
        let sub = cx.intercept_keystrokes(move |ev, window, cx| {
            let k = &ev.keystroke;
            if k.key == "tab" && !(k.modifiers.control || k.modifiers.alt || k.modifiers.platform) {
                dir.set(!k.modifiers.shift);
            }
            if k.key == "escape" && k.modifiers == Modifiers::default() {
                let f = handler.borrow().clone();
                if let Some(f) = f {
                    f(window, cx);
                    // Whatever is behind the overlay must not also receive this Esc.
                    cx.stop_propagation();
                }
            }
        });
        Self {
            on_escape,
            tab_forward,
            _sub: sub,
        }
    }

    /// Direction of the last `Tab` seen while the watch was alive (`true`: forward).
    pub(crate) fn tab_forward(&self) -> Rc<Cell<bool>> {
        self.tab_forward.clone()
    }
}

/// Keeps the interceptor keyed by `id` alive for this frame and points it at `on_escape`
/// (`None`: it lets `Esc` through).
pub(crate) fn watch_escape(
    id: ElementId,
    on_escape: Option<EscFn>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<EscWatch> {
    let watch = window.use_keyed_state(id, cx, |_, cx| EscWatch::new(cx));
    watch.update(cx, |w, _| *w.on_escape.borrow_mut() = on_escape);
    watch
}
