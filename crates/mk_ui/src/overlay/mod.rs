//! Pieces the overlay components share (menu, context menu, popover, select, tooltip, dialog,
//! drawer, toast, command palette): the options entrance, the per-component shadows, the window
//! `Esc` interceptor, the modal focus trap, focus restoration and the morph surface painting.
//! Everything here is `pub(crate)`: the public API stays the components'.

pub(crate) mod entrance;
pub(crate) mod esc_watch;
pub(crate) mod focus_restore;
pub(crate) mod focus_trap;
pub(crate) mod morph_surface;
pub(crate) mod shadow;
