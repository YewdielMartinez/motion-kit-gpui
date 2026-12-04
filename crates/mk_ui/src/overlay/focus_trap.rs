//! The modal focus trap of dialogs and drawers: while open, the focus cannot leave the surface.
//! `Tab` / `Shift+Tab` walk the window's focus order and stop at the first stop inside the
//! surface; a child that moves the focus out by itself (a field with its own `Tab` binding) is
//! pulled back in the same direction.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{App, Context, FocusHandle, Subscription, Window};

/// Most focus steps tried before giving up and focusing the surface itself.
const MAX_FOCUS_STEPS: usize = 512;

/// Moves the focus forward (or back) until it lands inside `container`; if no stop inside is
/// reachable, focuses `container` itself.
pub(crate) fn trap_focus(container: &FocusHandle, forward: bool, window: &mut Window, cx: &App) {
    let start = window.focused(cx);
    for _ in 0..MAX_FOCUS_STEPS {
        if forward {
            window.focus_next();
        } else {
            window.focus_prev();
        }
        if container.contains_focused(window, cx) {
            return;
        }
        if window.focused(cx) == start {
            break;
        }
    }
    window.focus(container);
}

/// Subscribes to focus leaving `container`: while `open` holds, the focus is pulled back inside
/// in the direction of the last `Tab` (`forward`).
pub(crate) fn pull_focus_back<T: 'static>(
    container: &FocusHandle,
    open: Rc<Cell<bool>>,
    forward: Rc<Cell<bool>>,
    window: &mut Window,
    cx: &mut Context<T>,
) -> Subscription {
    let handle = container.clone();
    window.on_focus_out(container, cx, move |_, window, cx| {
        if open.get() && window.focused(cx).is_some() && !handle.contains_focused(window, cx) {
            trap_focus(&handle, forward.get(), window, cx);
        }
    })
}
