//! motion-kit-gpui UI kit: theme-driven gpui components.
//!
//! Design rules (motion-kit line): zones are separated by tone, never by lines; the only 1 px
//! border is `outline_soft` on floating surfaces; the accent (`#00AAFF`) is the signal color and
//! `accent_strong` (`#005EEB`) the action color (one `ActionButton` per view); pixel art is an
//! accent, not noise.
//!
//! Every component takes a `&Theme` (see [`mk_theme`]) and is stateless (the caller owns the value
//! and re-renders from callbacks). Register the icon assets once and call [`init`]:
//!
//! ```ignore
//! Application::new().with_assets(mk_icons::Assets).run(|cx| {
//!     mk_ui::init(cx);
//!     /* ... */
//! });
//! ```
//!
//! | Area | Components |
//! |---|---|
//! | Actions | [`Pill`] (`full_width` for nav lists), [`IconButton`], [`GhostButton`], [`Button`] ([`ButtonSize`], [`ButtonKind`] / [`ButtonVariant`]), [`ActionButton`] (`Button::action`), [`Chip`] ([`ChipKind`]) |
//! | Inputs | [`TextField`] / [`TextArea`] (entity, IME, clipboard, undo/redo, [`FieldSize`]), [`Field`], [`Select`], [`Checkbox`], [`RadioGroup`], [`RadioCards`] ([`RadioCard`]), [`UndoHistory`] / [`History`] |
//! | Icons | re-exported from [`mk_icons`]: [`Icon`] (+ [`Rotation`]), [`icon`] |
//! | Feedback | [`DitherMeter`], [`Spinner`], [`StatusGlyph`], [`Tooltip`] ([`TooltipWrap`], [`TooltipTimer`]), [`Toaster`] / [`Toast`], [`ToastManager`] |
//! | Settings | [`SettingRow`], [`SegmentedControl`], [`Tabs`] ([`TabItem`], [`TabsVariant`]), [`Toggle`], [`Slider`], [`RangeSlider`], [`SwatchRow`] |
//! | Overlays | [`Popover`], [`Positioned`] ([`positioner`]), [`Menu`], [`ContextMenu`], [`Dialog`], [`Drawer`] |
//! | Text | [`SelectableText`] + [`SelectionGroup`] (drag, word and paragraph selection, `Ctrl+C`, `Ctrl+A`, links) |
//! | Lists | [`VirtualList`], [`ListRow`], [`RadioRow`], [`FocusCard`], [`EmptyState`], [`DropZone`] |
//! | Layout | [`SectionLabel`], [`Card`], [`MeasuredWidth`] + [`WidthClass`] |
//! | Motion | [`motion`] (all of it; the main items are also at the crate root): values [`Tween`], [`SpringValue`], [`Stagger`]; element effects [`press_squash`], [`shake`], [`ring_pulse`], [`enter`] / [`exit`] ([`Enter`], [`Exit`]), [`collapse`]; text [`RollingText`], [`TweenNumber`], [`NumberFormat`]; origin [`SlideIndicator`] ([`IndicatorMotion`]), [`Morph`]; canvas [`Burst`], [`DrawPath`], [`Confetti`]; plus [`state_layer`], [`DISABLED_OPACITY`], [`elevation`], [`reduced_motion`] / [`set_motion_preference`] |
//! | Tests | [`testing`], [`layout_audit`] (feature `test-support`) |
//!
//! # Motion
//!
//! The motion layer ([`motion`]) follows the web kit's curves and durations and always lets the
//! control act first (the animation only decorates the change). Every primitive animates only
//! while something runs (0 frames asked at rest), reaches its final state at once under reduced
//! motion ([`set_motion_preference`] / the Windows "Show animations" setting) and takes its time
//! from [`motion::now`], so tests can freeze it (`motion::testing`, feature `test-support`).
//!
//! ```
//! use mk_ui::{Tween, motion::{duration, ease}};
//!
//! let mut thumb = Tween::new(0.0_f32);
//! thumb.to(16.0, duration::BASE, ease::SWATCH); // retargets from wherever it is painted now
//! # let _ = thumb.target();
//! ```
//!
//! # Keyboard
//!
//! Every clickable component is a tab stop with a keyboard-only focus ring and an opt-out
//! `.focusable(false)` (see [`focus`]). Call [`init`] once at startup (components also call it
//! lazily, so a missing call is harmless) to bind `Tab` / `Shift+Tab`, the text field keys, the
//! slider keys and the select keys.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

mod action_button;
mod button;
mod checkbox;
mod chip;
pub mod context_menu;
pub mod dialog;
pub mod drawer;
mod drop_zone;
mod empty_state;
mod field;
pub mod focus;
#[cfg(any(test, feature = "test-support"))]
pub mod layout_audit;
pub mod layout_probe;
mod list;
mod measure;
pub mod menu;
mod meter;
pub mod motion;
mod pill;
mod popover;
pub mod positioner;
mod rows;
mod segmented;
mod select;
pub mod selectable;
mod setting_row;
mod slider;
mod surface;
mod swatch;
mod tabs;
pub mod text_field;
pub mod toast;
pub mod toast_manager;
mod toggle;
pub mod tooltip;
pub mod undo_history;

/// Test-only log of which overlays were rendered visible in the last frame: gpui never clears the
/// `debug_bounds` of a frame, so "is this element gone" cannot be asked of `testing::bounds_of`.
#[cfg(test)]
pub(crate) mod render_log {
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static LOG: RefCell<HashMap<String, bool>> = RefCell::new(HashMap::new());
    }

    pub(crate) fn note(id: &str, visible: bool) {
        LOG.with(|l| l.borrow_mut().insert(id.to_string(), visible));
    }

    pub(crate) fn visible(id: &str) -> bool {
        LOG.with(|l| l.borrow().get(id).copied().unwrap_or(false))
    }
}

#[cfg(test)]
mod layout_audit_tests;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_layout_tests;

pub use action_button::{ActionButton, ActionSize};
pub use button::{Button, ButtonKind, ButtonSize, ButtonVariant, GhostButton, IconButton};
pub use checkbox::{Checkbox, RadioCard, RadioCards, RadioGroup};
pub use chip::{Chip, ChipKind};
pub use context_menu::ContextMenu;
pub use dialog::{Cancel as DialogCancel, Dialog, DialogSize, DialogVariant};
pub use drawer::{Cancel as DrawerCancel, Drawer, DrawerSide, DrawerSize};
pub use drop_zone::{DropZone, debug_forced as drop_debug_forced};
pub use empty_state::EmptyState;
pub use field::Field;
pub use focus::{FocusNext, FocusPrev, InputModality, debug_force_focus_ring, input_modality};
pub use list::{ListRow, RowStatus, Spinner, StatusGlyph, UniformListScrollHandle, VirtualList};
pub use measure::{MeasuredWidth, WidthClass, WindowClass, is_narrow};
pub use menu::{Menu, MenuAction, MenuDensity, MenuItem};
pub use meter::DitherMeter;
pub use mk_icons::{self, Icon, RotatedIcon, Rotation, icon, icon_at, icon_rotated};
pub use motion::{
    Burst, Confetti, DISABLED_OPACITY, DrawPath, Enter, Exit, IndicatorMotion, Interaction, Morph,
    MotionPreference, NumberFormat, RollingText, SlideIndicator, SpringValue, Stagger, Tween,
    TweenNumber, collapse, elevation, enter, exit, press_squash, reduced_motion, ring_pulse,
    set_motion_preference, set_reduced_motion, shake, state_layer,
};
pub use pill::{Pill, PillSize};
pub use popover::{Cancel as PopoverCancel, Placement, Popover, SHEET_BELOW_WIDTH};
pub use positioner::{
    Align, PositionRequest, Positioned, ResolvedPosition, Side, clamp_to_bounds,
    effective_viewport, resolve_position, resolve_side, side_origin,
};
pub use rows::{FocusCard, RADIO_CONTEXT, RADIO_ROLE, RadioNext, RadioPrev, RadioRow};
pub use segmented::{Segment, SegmentedControl};
pub use select::{Select, SelectEvent, SelectOption};
pub use selectable::{
    Gap, SegmentSource, Segments, SelPos, SelectableText, SelectionGroup, clamp_boundary,
    line_range, word_range,
};
pub use setting_row::{RowGeometry, SETTING_ROW_GAP, SettingRow};
pub use slider::{RangeSlider, Slider};
pub use surface::{Card, CardTone, SectionLabel, glass_hover, glass_selected, glass_tint};
pub use swatch::{SwatchRow, contrast};
pub use tabs::{TabItem, Tabs, TabsVariant};
pub use text_field::{
    EnterMode, FieldSize, Nav, TextArea, TextBuf, TextChange, TextField, TextFieldAlt,
    TextFieldEvent,
};
pub use toast::{Toast, ToastAction, ToastPlacement, ToastTone, Toaster};
pub use toast_manager::{ToastConfig, ToastEntry, ToastManager, ToastPhase};
pub use toggle::Toggle;
pub use tooltip::{Tooltip, TooltipTimer, TooltipWrap};
pub use undo_history::{EditIntent, History, UndoHistory};

/// Marker: [`init`] already ran for this app.
struct KitReady;

impl gpui::Global for KitReady {}

/// Registers the key bindings and input tracking of the kit: `Tab` / `Shift+Tab` focus movement,
/// the text field, slider and select keys, and the keyboard-modality tracker behind the focus
/// ring. Idempotent: call it once at startup; components also call it on first use, so a missing
/// call still works (an app binding of its own is only overridden where the contexts are the same).
pub fn init(cx: &mut gpui::App) {
    if cx.has_global::<KitReady>() {
        return;
    }
    cx.set_global(KitReady);
    focus::bind_keys(cx);
    focus::install_modality_tracking(cx);
    text_field::bind_keys(cx);
    slider::bind_slider_keys(cx);
    segmented::bind_keys(cx);
    tabs::bind_keys(cx);
    select::bind_keys(cx);
    popover::bind_keys(cx);
    menu::bind_keys(cx);
    dialog::bind_keys(cx);
    drawer::bind_keys(cx);
    rows::bind_keys(cx);
    selectable::bind_keys(cx);
}

pub(crate) fn ensure_init(cx: &mut gpui::App) {
    init(cx);
}
