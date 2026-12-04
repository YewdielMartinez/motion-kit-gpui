//! Focus restoration when an overlay closes: the focus goes back to what held it before the
//! overlay opened, but only when it is still inside the overlay (a click elsewhere that closed
//! it already moved the focus where the user wanted it).

use std::cell::RefCell;

use gpui::{App, FocusHandle, Window};

/// Whether the focus is inside any of `handles`.
pub(crate) fn focus_inside(handles: &[Option<&FocusHandle>], window: &Window, cx: &App) -> bool {
    handles
        .iter()
        .flatten()
        .any(|h| h.contains_focused(window, cx))
}

/// Focuses `prev`, or blurs the window when there was nothing focused before.
pub(crate) fn restore_focus(prev: Option<FocusHandle>, window: &mut Window) {
    match prev {
        Some(p) => window.focus(&p),
        None => window.blur(),
    }
}

/// Takes the remembered focus out of `prev` and gives it back when the focus is still inside
/// `handles` (the overlay).
pub(crate) fn restore_focus_if_inside(
    handles: &[Option<&FocusHandle>],
    prev: &RefCell<Option<FocusHandle>>,
    window: &mut Window,
    cx: &App,
) {
    let prev = prev.borrow_mut().take();
    if focus_inside(handles, window, cx) {
        restore_focus(prev, window);
    }
}
