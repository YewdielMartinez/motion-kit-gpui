//! `Menu`: anchored floating option list with keyboard navigation, type-ahead and the web
//! `flowInMenu` entrance.
//!
//! Opens relative to its `trigger` via [`resolve_position`] (automatic viewport flipping and
//! clamping with an 8 px margin), supports [`MenuDensity::Default`] (32 px) and
//! [`MenuDensity::Compact`] (28 px), section labels, separators, icons, shortcuts, checkmarks,
//! danger styling, and disabled rows.
//!
//! # Keyboard & Dismissal
//!
//! While open, the panel takes focus with key context [`CONTEXT`] (`"MkMenu"`):
//!
//! | Key | Action |
//! |---|---|
//! | `Down` / `Up` | Move highlight to next / previous enabled action (wraps; skips labels, separators, disabled) |
//! | `Home` / `End` | Jump to first / last enabled action |
//! | letters | Type-ahead: jump to the next action whose label starts with what was typed |
//! | `Enter` / `Space` | Execute highlighted action and dismiss |
//! | `Esc` | Dismiss even if focus is elsewhere; restores focus to trigger when focus was inside the menu |
//!
//! # Parity vs web (`components/menu`)
//!
//! * Surface (`menu.css`): `surface_3` at 78 %, 28 px corners, no border, shadow
//!   `0 16 48 -12 / .35`, 8 px padding, 2 px between rows, 220–320 px wide, 8 px from the trigger
//!   (`motion/anchor.ts` `GAP`). It grows out of the trigger like the web's anchored dialog
//!   (`morphOpen` / `morphClose`, 700 / 500 ms). The web's `backdrop-filter: blur(24px)` has no
//!   GPUI equivalent (the 78 % fill stays translucent).
//! * Rows: the highlight (hover or keyboard) fades in 150 ms linear (`transition:
//!   background-color 0.15s linear`) as `text` at 8 %; the keyboard row adds a 2 px inner ring.
//!   Desktop rows stay 32 px (28 px compact) instead of the web's 48 / 36 px touch targets
//!   (`docs/teoria-de-diseno.md` §4 and §12).
//! * Entrance: `flowInMenu` (`motion/entrances.ts`): every row grows from 90 % on `EASE.flow`,
//!   350 ms, 40 ms apart, after 100 ms, last row first. GPUI has no per-element blur, so the
//!   opacity follows `e²`.
//!
//! ```ignore
//! Menu::new("file-menu", &theme)
//!     .open(self.menu_open)
//!     .on_dismiss({
//!         let this = cx.entity();
//!         move |_, cx| this.update(cx, |s, cx| { s.menu_open = false; cx.notify(); })
//!     })
//!     .trigger(
//!         Pill::new("file-menu-trigger", &theme)
//!             .label("Archivo")
//!             .on_click(/* toggle */),
//!     )
//!     .items([
//!         MenuItem::action("new", "Nuevo archivo").icon(Icon::Plus).shortcut("Ctrl+N"),
//!         MenuItem::separator(),
//!         MenuItem::action("delete", "Eliminar").icon(Icon::Trash).danger(true),
//!     ])
//! ```

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, BorderStyle, Bounds, Context, Corners, DispatchPhase, Edges, ElementId,
    FocusHandle, FontWeight, Global, IntoElement, MouseButton, MouseDownEvent, ParentElement,
    Pixels, RenderOnce, Rgba, ScrollHandle, SharedString, Size, Window, actions, canvas, deferred,
    div, prelude::*, px, quad, transparent_black,
};
use mk_icons::{Icon, icon};
use mk_theme::{Radius, Theme};

use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::motion::{self, DISABLED_OPACITY, Interaction, Morph, Pose, elevation, state_layer};
use crate::overlay::entrance;
use crate::overlay::esc_watch::{EscFn, watch_escape};
use crate::overlay::focus_restore::restore_focus;
use crate::overlay::morph_surface::{AnchoredMorph, SurfaceLook};
use crate::overlay::shadow;
#[cfg(doc)]
use crate::positioner::resolve_position;
use crate::positioner::{Align, Side};

actions!(
    mk_menu,
    [
        /// Move highlight to the next enabled menu action (`Down`).
        MenuNext,
        /// Move highlight to the previous enabled menu action (`Up`).
        MenuPrev,
        /// Jump to the first enabled menu action (`Home`).
        MenuFirst,
        /// Jump to the last enabled menu action (`End`).
        MenuLast,
        /// Execute the highlighted menu action (`Enter` / `Space`).
        MenuConfirm,
        /// Dismiss the open menu (`Esc`).
        MenuCancel,
    ]
);

/// Key context of an open menu panel.
pub const CONTEXT: &str = "MkMenu";

/// Type-ahead resets after this much silence.
const TYPEAHEAD_RESET: Duration = Duration::from_millis(800);
/// Gap (px) between the trigger and the menu panel (`motion/anchor.ts` `GAP = 8`).
const MENU_OFFSET: f32 = 8.0;
/// Panel padding (`menu.css` `--mk-menu-padding: 8px`).
const MENU_PADDING: f32 = 8.0;
/// Space between rows of an open menu (`menu.css` `gap: 2px`).
const ROW_GAP: f32 = 2.0;
/// Default panel width bounds (`menu.css` `min-width: 220px`, `max-width: 320px`).
const MENU_MIN_WIDTH: f32 = 220.0;
const MENU_MAX_WIDTH: f32 = 320.0;
/// Panel corner radius (`menu.css` `--mk-menu-radius: 28px`).
const MENU_RADIUS: f32 = 28.0;
/// Share of `surface_3` in the panel fill (`color-mix(surface-3 78%, transparent)`).
const MENU_FILL_ALPHA: f32 = 0.78;
/// Row highlight fade (`menu.css` `transition: background-color 0.15s linear`).
const HIGHLIGHT_FADE: Duration = Duration::from_millis(150);
/// Row highlight: `text` at 8 % (`--mk-menu-hover`).
const HIGHLIGHT_ALPHA: f32 = 0.08;
/// Row press: `text` at 10 % (the Material press layer).
const PRESS_ALPHA: f32 = 0.10;
/// Viewport clearance (px) passed to [`resolve_position`].
const VIEWPORT_MARGIN: f32 = 8.0;
/// Maximum panel height (px) before vertical scrolling engages.
const MENU_MAX_HEIGHT: f32 = 360.0;

struct MenuKeysReady;
impl Global for MenuKeysReady {}

/// Registers the [`CONTEXT`] (`"MkMenu"`) key bindings. Idempotent.
pub(crate) fn bind_keys(cx: &mut App) {
    if cx.has_global::<MenuKeysReady>() {
        return;
    }
    cx.set_global(MenuKeysReady);
    use gpui::KeyBinding;
    let c = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("down", MenuNext, c),
        KeyBinding::new("up", MenuPrev, c),
        KeyBinding::new("home", MenuFirst, c),
        KeyBinding::new("end", MenuLast, c),
        KeyBinding::new("enter", MenuConfirm, c),
        KeyBinding::new("space", MenuConfirm, c),
        KeyBinding::new("escape", MenuCancel, c),
    ]);
}

pub(crate) fn ensure_menu_keys(cx: &mut App) {
    crate::ensure_init(cx);
    bind_keys(cx);
}

/// Callback invoked when an enabled [`MenuAction`] is activated.
pub type MenuSelectFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;
/// Callback invoked when the menu is dismissed (Esc, click outside, or after selection).
pub type MenuDismissFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// Row sizing preset for [`Menu`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MenuDensity {
    /// Standard desktop menu density: 32 px row height, `Radius::SM` (12 px), 12 px horizontal padding.
    #[default]
    Default,
    /// Compact desktop menu density: 28 px row height, `Radius::PILL` (10 px), 10 px horizontal padding.
    Compact,
}

impl MenuDensity {
    /// Row height in logical px.
    pub const fn row_height(self) -> f32 {
        match self {
            Self::Default => 32.0,
            Self::Compact => 28.0,
        }
    }

    /// Row corner radius in logical px.
    pub const fn row_radius(self) -> f32 {
        match self {
            Self::Default => Radius::SM,
            Self::Compact => Radius::PILL,
        }
    }

    /// Horizontal row padding in logical px.
    pub const fn row_px(self) -> f32 {
        match self {
            Self::Default => 12.0,
            Self::Compact => 10.0,
        }
    }
}

/// An interactive action row inside a [`Menu`].
///
/// ```
/// use mk_ui::Icon;
/// use mk_ui::menu::MenuAction;
///
/// let action = MenuAction::new("copy", "Copiar")
///     .icon(Icon::Copy)
///     .shortcut("Ctrl+C");
/// assert_eq!(action.id.as_ref(), "copy");
/// ```
#[derive(Clone)]
pub struct MenuAction {
    pub id: SharedString,
    pub label: SharedString,
    pub icon: Option<Icon>,
    pub shortcut: Option<SharedString>,
    pub checked: bool,
    pub danger: bool,
    pub disabled: bool,
    pub on_select: Option<MenuSelectFn>,
}

impl fmt::Debug for MenuAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MenuAction")
            .field("id", &self.id)
            .field("label", &self.label)
            .field("icon", &self.icon)
            .field("shortcut", &self.shortcut)
            .field("checked", &self.checked)
            .field("danger", &self.danger)
            .field("disabled", &self.disabled)
            .field("on_select", &self.on_select.is_some())
            .finish()
    }
}

impl MenuAction {
    /// Creates an enabled action with `id` and `label`.
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            shortcut: None,
            checked: false,
            danger: false,
            disabled: false,
            on_select: None,
        }
    }

    /// Sets the leading 16 px icon.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Sets the right-aligned keyboard shortcut hint.
    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// Shows a trailing accent checkmark when `true`.
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// Colors the row with `c.error` for destructive actions.
    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }

    /// Disables interaction and dims the row to [`DISABLED_OPACITY`].
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Callback invoked when the user clicks or activates this action.
    pub fn on_select(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

/// One entry in a [`Menu`]: an interactive [`Action`](MenuItem::Action), a [`Separator`](MenuItem::Separator),
/// or a non-interactive section [`Label`](MenuItem::Label).
///
/// ```
/// use mk_ui::Icon;
/// use mk_ui::menu::MenuItem;
///
/// let item = MenuItem::action("rename", "Renombrar")
///     .icon(Icon::Edit)
///     .shortcut("F2");
/// assert!(item.is_selectable());
/// assert!(!MenuItem::separator().is_selectable());
/// ```
#[derive(Clone, Debug)]
pub enum MenuItem {
    Action(MenuAction),
    Separator,
    Label(SharedString),
}

impl From<MenuAction> for MenuItem {
    fn from(action: MenuAction) -> Self {
        Self::Action(action)
    }
}

impl MenuItem {
    /// Constructs an interactive action item with builder methods directly on [`MenuItem`].
    pub fn action(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self::Action(MenuAction::new(id, label))
    }

    /// Constructs a 1 px horizontal divider (`c.outline_soft`).
    pub const fn separator() -> Self {
        Self::Separator
    }

    /// Constructs a non-interactive section heading.
    pub fn label(text: impl Into<SharedString>) -> Self {
        Self::Label(text.into())
    }

    /// Sets the leading 16 px icon (no-op on separators and labels).
    pub fn icon(mut self, icon: Icon) -> Self {
        if let Self::Action(a) = &mut self {
            a.icon = Some(icon);
        }
        self
    }

    /// Sets the right-aligned keyboard shortcut hint (no-op on separators and labels).
    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        if let Self::Action(a) = &mut self {
            a.shortcut = Some(shortcut.into());
        }
        self
    }

    /// Shows a trailing accent checkmark when `true` (no-op on separators and labels).
    pub fn checked(mut self, checked: bool) -> Self {
        if let Self::Action(a) = &mut self {
            a.checked = checked;
        }
        self
    }

    /// Colors the row with `c.error` for destructive actions (no-op on separators and labels).
    pub fn danger(mut self, danger: bool) -> Self {
        if let Self::Action(a) = &mut self {
            a.danger = danger;
        }
        self
    }

    /// Disables interaction and dims the row to [`DISABLED_OPACITY`] (no-op on separators and labels).
    pub fn disabled(mut self, disabled: bool) -> Self {
        if let Self::Action(a) = &mut self {
            a.disabled = disabled;
        }
        self
    }

    /// Callback invoked when the user activates this action (no-op on separators and labels).
    pub fn on_select(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        if let Self::Action(a) = &mut self {
            a.on_select = Some(Rc::new(f));
        }
        self
    }

    /// Whether keyboard navigation and pointer clicks can select this entry.
    pub fn is_selectable(&self) -> bool {
        matches!(self, Self::Action(a) if !a.disabled)
    }
}

/// Moves `from` to the next selectable index in `items` along `dir` (`+1` or `-1`), skipping
/// [`MenuItem::Separator`], [`MenuItem::Label`], and disabled actions.
///
/// When `wrap` is `true`, navigation wraps around the ends (`Menu` / `ContextMenu`); when `false`,
/// it clamps at the first / last selectable item (`Select`).
pub(crate) fn step_menu_index(
    items: &[MenuItem],
    from: Option<usize>,
    dir: i32,
    wrap: bool,
) -> Option<usize> {
    let n = items.len();
    if n == 0 {
        return None;
    }
    if dir == 0 {
        return from.filter(|&i| items.get(i).is_some_and(MenuItem::is_selectable));
    }
    let step = if dir > 0 { 1_isize } else { -1_isize };
    let valid_from = from.filter(|&i| i < n);

    match valid_from {
        None => {
            let start = if step > 0 { 0_isize } else { n as isize - 1 };
            let mut i = start;
            while (0..n as isize).contains(&i) {
                if items[i as usize].is_selectable() {
                    return Some(i as usize);
                }
                i += step;
            }
            None
        }
        Some(f) if wrap => (1..=n).find_map(|k| {
            let idx = (f as isize + step * k as isize).rem_euclid(n as isize) as usize;
            items[idx].is_selectable().then_some(idx)
        }),
        Some(f) => {
            let mut i = f as isize + step;
            while (0..n as isize).contains(&i) {
                if items[i as usize].is_selectable() {
                    return Some(i as usize);
                }
                i += step;
            }
            items[f].is_selectable().then_some(f)
        }
    }
}

/// The menu surface at rest (`menu.css`): `surface_3` at 78 %, 28 px corners, no border, shadow
/// `0 16 48 -12 / .35`.
pub(crate) fn menu_surface_look(theme: &Theme) -> SurfaceLook {
    let fill = theme.colors.surface_3;
    SurfaceLook {
        fill: Rgba {
            a: fill.a * MENU_FILL_ALPHA,
            ..fill
        },
        border: None,
        shadows: shadow::MENU.layers(1.0),
        radius: MENU_RADIUS,
    }
}

/// The highlight fade between two rows: the row highlighted before (`prev`) fades out while the
/// new one fades in, `HIGHLIGHT_FADE` from `at`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HighlightFade {
    pub(crate) prev: Option<usize>,
    pub(crate) at: Instant,
}

impl HighlightFade {
    /// Linear progress of the fade at `now` (`1.0` under reduced motion).
    fn progress(self, now: Instant) -> f32 {
        motion::progress(self.at, HIGHLIGHT_FADE, now)
    }

    /// Whether the fade still needs frames at `now`.
    pub(crate) fn running(self, now: Instant) -> bool {
        self.progress(now) < 1.0
    }

    /// Highlight strength (`0..=1`) of row `ix` at `now`, given the highlighted row.
    pub(crate) fn strength(self, ix: usize, highlighted: Option<usize>, now: Instant) -> f32 {
        let t = self.progress(now);
        if highlighted == Some(ix) {
            t
        } else if self.prev == Some(ix) {
            1.0 - t
        } else {
            0.0
        }
    }
}

pub(crate) type HighlightFn = Rc<dyn Fn(Option<usize>, bool, &mut Window, &mut App) + 'static>;
pub(crate) type SelectIndexFn = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;
pub(crate) type TabFn = Rc<dyn Fn(bool, &mut Window, &mut App) + 'static>;

/// Reusable menu item list with keyboard context [`CONTEXT`], staggered `POP` entrance
/// (`flowInMenu`, see [`entrance`]), the fading highlight and the 2 px inner keyboard focus ring.
#[derive(IntoElement)]
pub(crate) struct MenuList {
    id: ElementId,
    item_id_prefix: ElementId,
    theme: Theme,
    items: Vec<MenuItem>,
    density: MenuDensity,
    min_width: f32,
    max_width: f32,
    max_height: f32,
    highlighted: Option<usize>,
    keyboard_nav: bool,
    opened_at: Option<Instant>,
    highlight_fade: Option<HighlightFade>,
    content_opacity: f32,
    animate_items: bool,
    occlude: bool,
    focus: Option<FocusHandle>,
    scroll: Option<ScrollHandle>,
    on_highlight: Option<HighlightFn>,
    on_select: Option<SelectIndexFn>,
    on_dismiss: Option<MenuDismissFn>,
    on_tab: Option<TabFn>,
    extra_overlay: Option<AnyElement>,
}

impl MenuList {
    pub(crate) fn new(id: impl Into<ElementId>, theme: &Theme, items: Vec<MenuItem>) -> Self {
        let id = id.into();
        Self {
            item_id_prefix: id.clone(),
            id,
            theme: *theme,
            items,
            density: MenuDensity::Default,
            min_width: MENU_MIN_WIDTH,
            max_width: MENU_MAX_WIDTH,
            max_height: MENU_MAX_HEIGHT,
            highlighted: None,
            keyboard_nav: false,
            opened_at: None,
            highlight_fade: None,
            content_opacity: 1.0,
            animate_items: true,
            occlude: true,
            focus: None,
            scroll: None,
            on_highlight: None,
            on_select: None,
            on_dismiss: None,
            on_tab: None,
            extra_overlay: None,
        }
    }

    pub(crate) fn item_id_prefix(mut self, prefix: impl Into<ElementId>) -> Self {
        self.item_id_prefix = prefix.into();
        self
    }

    pub(crate) fn density(mut self, density: MenuDensity) -> Self {
        self.density = density;
        self
    }

    pub(crate) fn min_width(mut self, width: f32) -> Self {
        self.min_width = width.max(0.0);
        self
    }

    pub(crate) fn max_width(mut self, width: f32) -> Self {
        self.max_width = width.max(self.min_width);
        self
    }

    pub(crate) fn max_height(mut self, height: f32) -> Self {
        self.max_height = height.max(0.0);
        self
    }

    pub(crate) fn highlighted(mut self, ix: Option<usize>, keyboard_nav: bool) -> Self {
        self.highlighted = ix;
        self.keyboard_nav = keyboard_nav;
        self
    }

    pub(crate) fn opened_at(mut self, opened_at: Option<Instant>) -> Self {
        self.opened_at = opened_at;
        self
    }

    /// Kept for callers that pass the resolved side: the web entrance always runs from the last
    /// row to the first, whichever side the list opened on.
    pub(crate) fn entrance_side(self, _side: Side) -> Self {
        self
    }

    /// Fades the row highlight in (and the previous one out) instead of switching it at once.
    pub(crate) fn highlight_fade(mut self, fade: Option<HighlightFade>) -> Self {
        self.highlight_fade = fade;
        self
    }

    pub(crate) fn content_opacity(mut self, opacity: f32) -> Self {
        self.content_opacity = opacity.clamp(0.0, 1.0);
        self
    }

    pub(crate) fn animate_items(mut self, animate: bool) -> Self {
        self.animate_items = animate;
        self
    }

    pub(crate) fn occlude(mut self, occlude: bool) -> Self {
        self.occlude = occlude;
        self
    }

    pub(crate) fn focus(mut self, handle: FocusHandle) -> Self {
        self.focus = Some(handle);
        self
    }

    pub(crate) fn scroll(mut self, handle: ScrollHandle) -> Self {
        self.scroll = Some(handle);
        self
    }

    pub(crate) fn on_highlight(mut self, f: HighlightFn) -> Self {
        self.on_highlight = Some(f);
        self
    }

    pub(crate) fn on_select(mut self, f: SelectIndexFn) -> Self {
        self.on_select = Some(f);
        self
    }

    pub(crate) fn on_dismiss(mut self, f: MenuDismissFn) -> Self {
        self.on_dismiss = Some(f);
        self
    }

    pub(crate) fn on_tab(mut self, f: TabFn) -> Self {
        self.on_tab = Some(f);
        self
    }

    #[allow(dead_code)]
    pub(crate) fn extra_overlay(mut self, el: impl IntoElement) -> Self {
        self.extra_overlay = Some(el.into_any_element());
        self
    }
}

/// Transparent canvas that records the panel's bounds and dismisses on any mouse press outside
/// both the panel and the trigger (capture phase, so nothing underneath swallows it). Put it as a
/// child of the panel.
#[allow(dead_code)]
pub(crate) fn outside_press_overlay(
    panel_bounds: Rc<Cell<Bounds<Pixels>>>,
    trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    dismiss: Option<MenuDismissFn>,
) -> impl IntoElement {
    let track = panel_bounds.clone();
    canvas(
        move |b, _, _| track.set(b),
        move |_, (), window, _| {
            let dismiss = dismiss.clone();
            let panel = panel_bounds.clone();
            let trigger = trigger_bounds.clone();
            window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && !panel.get().contains(&ev.position)
                    && !trigger.get().is_some_and(|b| b.contains(&ev.position))
                    && let Some(f) = &dismiss
                {
                    f(window, cx);
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Everything a row needs besides the item itself (shared by [`MenuList`] and the virtualized
/// list of `Select`).
pub(crate) struct RowEnv<'a> {
    pub(crate) theme: &'a Theme,
    pub(crate) density: MenuDensity,
    pub(crate) any_icon: bool,
    pub(crate) any_checked: bool,
    pub(crate) item_id_prefix: &'a ElementId,
    pub(crate) highlighted: Option<usize>,
    pub(crate) keyboard_nav: bool,
    pub(crate) on_highlight: Option<&'a HighlightFn>,
    pub(crate) on_select: Option<&'a SelectIndexFn>,
    /// Highlight fade of the menu (`None`: the highlight switches at once, the hover is the
    /// row's own hover style).
    pub(crate) highlight_fade: Option<HighlightFade>,
}

impl<'a> RowEnv<'a> {
    pub(crate) fn for_items(
        theme: &'a Theme,
        density: MenuDensity,
        items: &[MenuItem],
        item_id_prefix: &'a ElementId,
    ) -> Self {
        Self {
            theme,
            density,
            any_icon: items
                .iter()
                .any(|item| matches!(item, MenuItem::Action(a) if a.icon.is_some())),
            any_checked: items
                .iter()
                .any(|item| matches!(item, MenuItem::Action(a) if a.checked)),
            item_id_prefix,
            highlighted: None,
            keyboard_nav: false,
            on_highlight: None,
            on_select: None,
            highlight_fade: None,
        }
    }
}

/// One menu row (action, separator or label) with its entrance `pose`.
pub(crate) fn menu_item_row(env: &RowEnv, ix: usize, item: &MenuItem, pose: Pose) -> AnyElement {
    let theme = *env.theme;
    let c = theme.colors;
    let ty = theme.typography;
    let row_h = env.density.row_height();
    let row_r = env.density.row_radius();
    let row_px = env.density.row_px();
    let ring_color = theme.focus_ring();

    match item {
        MenuItem::Separator => div()
            .h(px(1.0))
            .my(px(6.0))
            .mx(px(12.0))
            .flex_none()
            .bg(c.outline_soft)
            .opacity(pose.opacity)
            .into_any_element(),

        MenuItem::Label(text) => div()
            .w_full()
            .px(px(row_px))
            .pt(px(8.0))
            .pb(px(4.0))
            .flex_none()
            .overflow_hidden()
            .text_ellipsis()
            .whitespace_nowrap()
            .font_family(ty.ui_family)
            .text_size(px(ty.ui_size_xs))
            .font_weight(FontWeight::MEDIUM)
            .text_color(c.muted)
            .opacity(pose.opacity)
            .child(text.clone())
            .into_any_element(),

        MenuItem::Action(action) => {
            let enabled = !action.disabled;
            let is_highlighted = enabled && env.highlighted == Some(ix);
            let show_ring = is_highlighted && env.keyboard_nav;
            // A checked row is the active selection: `accent_soft` fill (user decision) with
            // `on_selected` text; the highlight and press layers go on top of it.
            let checked_fill = action.checked && !action.danger;
            let fg = if action.danger {
                c.error
            } else if action.checked {
                theme.on_selected()
            } else {
                c.text
            };
            let icon_fg = if action.danger {
                c.error
            } else if action.checked {
                theme.on_selected()
            } else {
                c.muted
            };
            let layer = move |alpha: f32| Rgba { a: alpha, ..fg };
            // How strongly the highlight shows: faded over 150 ms in a menu, at once otherwise.
            let strength = match env.highlight_fade {
                Some(fade) if enabled => fade.strength(ix, env.highlighted, motion::now()),
                _ if is_highlighted => 1.0,
                _ => 0.0,
            };
            let fades = env.highlight_fade.is_some();

            let row_id =
                ElementId::NamedChild(Box::new(env.item_id_prefix.clone()), action.id.clone());
            let selector_id = row_id.to_string();

            let mut row = div()
                .id(row_id)
                .debug_selector(move || selector_id)
                .relative()
                .w_full()
                .map(|d| {
                    // Entering, the row fills the scaled slot of `scaled_row`.
                    if pose.is_rest() {
                        d.h(px(row_h))
                    } else {
                        d.h_full()
                    }
                })
                .flex_none()
                .px(px(row_px))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .rounded(px(row_r))
                .font_family(ty.ui_family)
                .text_size(px(ty.ui_size_md))
                .text_color(fg)
                .when(!enabled, |d| d.opacity(DISABLED_OPACITY))
                .when(checked_fill, |d| d.bg(theme.selected_fill()))
                .when(strength > 0.001, |d| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(row_r))
                            .bg(layer(HIGHLIGHT_ALPHA * strength)),
                    )
                })
                .when(enabled, |d| {
                    let on_hover_hl = env.on_highlight.cloned();
                    let on_click_sel = env.on_select.cloned();
                    let was_kb = env.keyboard_nav;
                    let has_click = on_click_sel.is_some();
                    let hover_bg = if checked_fill {
                        state_layer(fg, theme.selected_fill(), Interaction::Hover)
                    } else {
                        layer(HIGHLIGHT_ALPHA)
                    };
                    let press_bg = if checked_fill {
                        state_layer(fg, theme.selected_fill(), Interaction::Press)
                    } else {
                        layer(PRESS_ALPHA)
                    };
                    d.when(has_click, |d| {
                        d.cursor_pointer()
                            // In a menu the highlight follows the pointer and fades; elsewhere
                            // the hover style shows it.
                            .when(!fades, |d| d.hover(move |s| s.bg(hover_bg)))
                            .active(move |s| s.bg(press_bg))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(move |_, window, cx| {
                                if let Some(f) = &on_click_sel {
                                    f(ix, window, cx);
                                }
                            })
                    })
                    .when_some(on_hover_hl, |d, on_hover_hl| {
                        d.on_hover(move |hovered, window, cx| {
                            if *hovered {
                                on_hover_hl(Some(ix), false, window, cx);
                            } else if is_highlighted && !was_kb {
                                on_hover_hl(None, false, window, cx);
                            }
                        })
                    })
                })
                .when(env.any_icon, |d| {
                    d.child(
                        div()
                            .size(px(16.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when_some(action.icon, |slot, ic| slot.child(icon(ic, 16.0, icon_fg))),
                    )
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(action.label.clone()),
                )
                .when_some(action.shortcut.clone(), |d, sc| {
                    d.child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .text_size(px(ty.ui_size_sm))
                            .text_color(if action.danger { c.error } else { c.muted })
                            .child(sc),
                    )
                })
                .when(env.any_checked, |d| {
                    d.child(
                        div()
                            .size(px(16.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(action.checked, |slot| {
                                slot.child(icon(Icon::Check, 16.0, theme.on_selected()))
                            }),
                    )
                });

            if show_ring {
                row = row.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            window.paint_quad(quad(
                                bounds,
                                Corners::all(px(row_r)),
                                transparent_black(),
                                Edges::all(px(2.0)),
                                ring_color,
                                BorderStyle::Solid,
                            ));
                        },
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                );
            }

            entrance::scaled_row(row, px(row_h), pose)
        }
    }
}

/// Type-ahead buffer: letters typed in quick succession form one prefix query.
#[derive(Default)]
struct Typeahead {
    text: String,
    last: Option<Instant>,
}

/// Index armed by `Enter` / `Space` going down (run when the key comes back up) and the
/// type-ahead buffer. Lives in a keyed state so it survives the list being rebuilt each frame.
#[derive(Default)]
struct ListInput {
    pending: Rc<Cell<Option<usize>>>,
    typeahead: Rc<RefCell<Typeahead>>,
}

impl RenderOnce for MenuList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        ensure_menu_keys(cx);
        let theme = self.theme;
        let c = theme.colors;
        let ty = theme.typography;
        let density = self.density;

        let elapsed = self
            .opened_at
            .map(|s| motion::now().saturating_duration_since(s));

        let n = self.items.len();
        let fade_running = self
            .highlight_fade
            .is_some_and(|f| f.running(motion::now()));
        let anim_running = fade_running
            || (self.animate_items && elapsed.is_some_and(|el| entrance::items_running(n, el)));

        let row_env = RowEnv {
            highlighted: self.highlighted,
            keyboard_nav: self.keyboard_nav,
            on_highlight: self.on_highlight.as_ref(),
            on_select: self.on_select.as_ref(),
            highlight_fade: self.highlight_fade,
            ..RowEnv::for_items(&theme, density, &self.items, &self.item_id_prefix)
        };
        let mut rows: Vec<AnyElement> = Vec::with_capacity(n);
        for (ix, item) in self.items.iter().enumerate() {
            let pose = match elapsed {
                Some(el) => entrance::item_pose(ix, n, el),
                None => Pose::REST,
            };
            rows.push(menu_item_row(&row_env, ix, item, pose));
        }

        let scroll_id = ElementId::NamedChild(Box::new(self.id.clone()), "scroll".into());
        let mut list_box = div()
            .id(scroll_id)
            .w_full()
            .max_h(px(self.max_height))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(ROW_GAP))
            .when(self.content_opacity < 1.0, |d| {
                d.opacity(self.content_opacity)
            })
            .children(rows);
        if let Some(scroll) = &self.scroll {
            list_box = list_box.track_scroll(scroll);
        }

        let items_arc: Rc<[MenuItem]> = self.items.into();
        let hl_cur = self.highlighted;
        let (pending_confirm, typeahead) = {
            let input = window.use_keyed_state(
                ElementId::NamedChild(Box::new(self.id.clone()), "input".into()),
                cx,
                |_, _| ListInput::default(),
            );
            let input = input.read(cx);
            (input.pending.clone(), input.typeahead.clone())
        };
        let labels: Rc<[(SharedString, bool)]> = items_arc
            .iter()
            .map(|item| match item {
                MenuItem::Action(a) => (a.label.clone(), item.is_selectable()),
                _ => (SharedString::default(), false),
            })
            .collect();

        let mut panel =
            div()
                .id(self.id)
                .debug_selector(|| "menu-panel".to_string())
                .min_w(px(self.min_width))
                .max_w(px(self.max_width))
                .p(px(MENU_PADDING))
                .font_family(ty.ui_family)
                .text_color(c.text)
                .text_size(px(ty.ui_size_md))
                .flex()
                .flex_col()
                .when(self.occlude, |d| d.occlude())
                .key_context(CONTEXT)
                .when_some(self.focus, |d, f| d.track_focus(&f))
                .on_action({
                    let items = items_arc.clone();
                    let on_hl = self.on_highlight.clone();
                    move |_: &MenuNext, window, cx| {
                        let next = step_menu_index(&items, hl_cur, 1, true);
                        if let Some(f) = &on_hl {
                            f(next, true, window, cx);
                        }
                    }
                })
                .on_action({
                    let items = items_arc.clone();
                    let on_hl = self.on_highlight.clone();
                    move |_: &MenuPrev, window, cx| {
                        let prev = step_menu_index(&items, hl_cur, -1, true);
                        if let Some(f) = &on_hl {
                            f(prev, true, window, cx);
                        }
                    }
                })
                .on_action({
                    let items = items_arc.clone();
                    let on_hl = self.on_highlight.clone();
                    move |_: &MenuFirst, window, cx| {
                        let first = step_menu_index(&items, None, 1, true);
                        if let Some(f) = &on_hl {
                            f(first, true, window, cx);
                        }
                    }
                })
                .on_action({
                    let items = items_arc.clone();
                    let on_hl = self.on_highlight.clone();
                    move |_: &MenuLast, window, cx| {
                        let last = step_menu_index(&items, None, -1, true);
                        if let Some(f) = &on_hl {
                            f(last, true, window, cx);
                        }
                    }
                })
                // The action runs on key *release*: running it on press would hand focus back to the
                // trigger in the middle of the keystroke, and the trigger (a focused button) would
                // answer the same `Enter` / `Space` release by toggling the menu open again.
                .on_action({
                    let items = items_arc;
                    let pending = pending_confirm.clone();
                    move |_: &MenuConfirm, _, _| {
                        if let Some(ix) = hl_cur
                            && items.get(ix).is_some_and(MenuItem::is_selectable)
                            && pending.get().is_none()
                        {
                            pending.set(Some(ix));
                        }
                    }
                })
                .on_key_down({
                    let on_hl = self.on_highlight.clone();
                    move |ev: &gpui::KeyDownEvent, window, cx| {
                        let m = ev.keystroke.modifiers;
                        if m.control || m.alt || m.platform || m.function {
                            return;
                        }
                        let Some(ch) = ev.keystroke.key_char.as_deref().filter(|c| {
                            !c.trim().is_empty() && c.chars().all(|ch| !ch.is_control())
                        }) else {
                            return;
                        };
                        let hit = {
                            let mut t = typeahead.borrow_mut();
                            let now = motion::now();
                            if t.last
                                .is_none_or(|l| now.duration_since(l) > TYPEAHEAD_RESET)
                            {
                                t.text.clear();
                            }
                            t.last = Some(now);
                            t.text.push_str(ch);
                            let names: Vec<&str> = labels.iter().map(|(l, _)| l.as_ref()).collect();
                            let off: Vec<bool> = labels.iter().map(|(_, on)| !on).collect();
                            crate::select::typeahead_match(&names, &off, hl_cur, &t.text)
                        };
                        if let (Some(ix), Some(f)) = (hit, &on_hl) {
                            f(Some(ix), true, window, cx);
                            cx.stop_propagation();
                        }
                    }
                })
                .on_key_up({
                    let pending = pending_confirm;
                    let on_sel = self.on_select;
                    move |ev: &gpui::KeyUpEvent, window, cx| {
                        if matches!(ev.keystroke.key.as_str(), "enter" | "space")
                            && let Some(ix) = pending.take()
                            && let Some(f) = &on_sel
                        {
                            f(ix, window, cx);
                        }
                    }
                })
                .on_action({
                    let on_dismiss = self.on_dismiss;
                    move |_: &MenuCancel, window, cx| {
                        if let Some(f) = &on_dismiss {
                            f(window, cx);
                        }
                    }
                })
                .on_action({
                    let on_tab = self.on_tab.clone();
                    move |_: &focus::FocusNext, window, cx| {
                        if let Some(f) = &on_tab {
                            f(false, window, cx);
                        }
                    }
                })
                .on_action({
                    let on_tab = self.on_tab;
                    move |_: &focus::FocusPrev, window, cx| {
                        if let Some(f) = &on_tab {
                            f(true, window, cx);
                        }
                    }
                })
                .child(list_box)
                .when_some(self.extra_overlay, |d, el| d.child(el));

        if anim_running {
            panel = panel.child(
                canvas(
                    |_, _, _| (),
                    |_, (), window, _| motion::request_frame(window),
                )
                .absolute()
                .w(px(0.0))
                .h(px(0.0)),
            );
        }

        layout_probe::mark(panel, BoxKind::Region, "menu-panel", false)
    }
}

struct MenuState {
    morph: Morph,
    was_open: bool,
    opened_at: Option<Instant>,
    highlighted: Option<usize>,
    keyboard_nav: bool,
    highlight_fade: Option<HighlightFade>,
    resolved_side: Rc<Cell<Side>>,
    trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    panel_size: Rc<Cell<Option<Size<Pixels>>>>,
    panel_bounds: Rc<Cell<Bounds<Pixels>>>,
    panel_focus: FocusHandle,
    prev_focus: Rc<RefCell<Option<FocusHandle>>>,
    scroll: ScrollHandle,
}

impl MenuState {
    fn new(cx: &mut Context<Self>, preferred_side: Side) -> Self {
        Self {
            // The web menu is an anchored dialog: `morphOpen` / `morphClose` at their defaults
            // (`TIMING.dialog.open` 0.7 s, `.close` 0.5 s).
            morph: Morph::new()
                .with_durations(motion::DIALOG_OPEN_DURATION, motion::DIALOG_CLOSE_DURATION),
            was_open: false,
            opened_at: None,
            highlighted: None,
            keyboard_nav: false,
            highlight_fade: None,
            resolved_side: Rc::new(Cell::new(preferred_side)),
            trigger_bounds: Rc::new(Cell::new(None)),
            panel_size: Rc::new(Cell::new(None)),
            panel_bounds: Rc::new(Cell::new(Bounds::default())),
            panel_focus: cx.focus_handle().tab_stop(false),
            prev_focus: Rc::new(RefCell::new(None)),
            scroll: ScrollHandle::new(),
        }
    }
}

/// The select list's morphing surface (kept for `Select`, which builds it by fields): an
/// [`AnchoredMorph`] with the list's own look (`surface_2`, 1 px `outline_soft`, the kit
/// elevation, `final_radius`).
pub(crate) struct MorphMenuElement {
    pub(crate) inner: AnyElement,
    pub(crate) morph: Morph,
    pub(crate) open: bool,
    pub(crate) preferred_side: Side,
    pub(crate) align: Align,
    pub(crate) offset: Pixels,
    pub(crate) margin: Pixels,
    pub(crate) anchor: Option<Bounds<Pixels>>,
    pub(crate) trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(crate) panel_size: Rc<Cell<Option<Size<Pixels>>>>,
    pub(crate) panel_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) resolved_side: Rc<Cell<Side>>,
    pub(crate) final_radius: f32,
    pub(crate) origin_radius: Option<f32>,
    pub(crate) origin_color: Option<Rgba>,
    pub(crate) theme: Theme,
    pub(crate) on_dismiss: Option<MenuDismissFn>,
}

impl IntoElement for MorphMenuElement {
    type Element = AnchoredMorph;

    fn into_element(self) -> Self::Element {
        let c = self.theme.colors;
        AnchoredMorph {
            inner: self.inner,
            morph: self.morph,
            open: self.open,
            preferred_side: self.preferred_side,
            align: self.align,
            offset: self.offset,
            margin: self.margin,
            anchor: self.anchor,
            trigger_bounds: self.trigger_bounds,
            panel_size: self.panel_size,
            panel_bounds: self.panel_bounds,
            resolved_side: self.resolved_side,
            look: SurfaceLook {
                fill: c.surface_2,
                border: Some(c.outline_soft),
                shadows: elevation::shadow(&self.theme),
                radius: self.final_radius,
            },
            origin_radius: self.origin_radius,
            origin_color: self.origin_color,
            on_dismiss: self.on_dismiss,
            #[cfg(test)]
            probe: None,
        }
    }
}

/// Anchored floating option list with keyboard navigation, automatic viewport flipping/clamping,
/// click-outside and `Esc` dismissal, and physical-origin morph + staggered `POP` entrance.
///
/// The caller owns `open: bool`, toggling it from the trigger's click handler and resetting it to
/// `false` in [`Menu::on_dismiss`].
#[derive(IntoElement)]
pub struct Menu {
    id: SharedString,
    theme: Theme,
    trigger: Option<AnyElement>,
    open: bool,
    side: Side,
    align: Align,
    density: MenuDensity,
    min_width: f32,
    max_width: f32,
    max_height: f32,
    esc_interceptor: bool,
    anchor: Option<Bounds<Pixels>>,
    origin_color: Option<Rgba>,
    origin_radius: Option<f32>,
    fill: bool,
    items: Vec<MenuItem>,
    on_dismiss: Option<MenuDismissFn>,
}

impl Menu {
    /// Creates a closed menu with default placement (`Side::Bottom`, `Align::Start`),
    /// [`MenuDensity::Default`], and width bounds `220..=320` px (`menu.css`).
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            trigger: None,
            open: false,
            side: Side::Bottom,
            align: Align::Start,
            density: MenuDensity::Default,
            min_width: MENU_MIN_WIDTH,
            max_width: MENU_MAX_WIDTH,
            max_height: MENU_MAX_HEIGHT,
            esc_interceptor: true,
            anchor: None,
            origin_color: None,
            origin_radius: None,
            fill: false,
            items: Vec::new(),
            on_dismiss: None,
        }
    }

    /// The always-rendered trigger element that anchors the menu.
    pub fn trigger(mut self, trigger: impl IntoElement) -> Self {
        self.trigger = Some(trigger.into_any_element());
        self
    }

    /// Whether the floating menu panel is currently open.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Preferred side of the trigger to open on (default [`Side::Bottom`]). Flips automatically at
    /// viewport edges.
    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    /// Cross-axis alignment along the trigger (default [`Align::Start`]).
    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    /// Row height and corner-radius preset ([`MenuDensity::Default`] or [`MenuDensity::Compact`]).
    pub fn density(mut self, density: MenuDensity) -> Self {
        self.density = density;
        self
    }

    /// Minimum panel width in logical px (default `220.0`).
    pub fn min_width(mut self, min_width: f32) -> Self {
        self.min_width = min_width.max(0.0);
        self
    }

    /// Maximum panel width in logical px (default `320.0`).
    pub fn max_width(mut self, max_width: f32) -> Self {
        self.max_width = max_width.max(0.0);
        self
    }

    /// Maximum panel height in logical px before the list scrolls (default `360.0`). Raise it for
    /// long context menus that should show every action at once.
    pub fn max_height(mut self, max_height: f32) -> Self {
        self.max_height = max_height.max(0.0);
        self
    }

    /// Whether an open menu intercepts `Esc` regardless of where focus sits (default `true`).
    pub fn esc_interceptor(mut self, on: bool) -> Self {
        self.esc_interceptor = on;
        self
    }

    /// Opener fill color for morph color handover (`face_opacity`).
    pub fn origin_color(mut self, color: Option<Rgba>) -> Self {
        self.origin_color = color;
        self
    }

    /// Opener corner radius in logical px for morph radius interpolation.
    pub fn origin_radius(mut self, radius: Option<f32>) -> Self {
        self.origin_radius = radius;
        self
    }

    /// Opens the panel at fixed window bounds instead of next to the trigger (a context menu at
    /// the pointer is a zero-size anchor). A press on the trigger then dismisses like any press
    /// outside the panel.
    pub(crate) fn anchor_at(mut self, anchor: Option<Bounds<Pixels>>) -> Self {
        self.anchor = anchor;
        self
    }

    /// Makes the menu root fill its parent instead of sizing to the trigger.
    pub(crate) fn fill(mut self, fill: bool) -> Self {
        self.fill = fill;
        self
    }

    /// Replaces the menu's items.
    pub fn items(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.items = items.into_iter().collect();
        self
    }

    /// Called on `Esc`, click outside both panel and trigger, or after an action is executed.
    pub fn on_dismiss(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Menu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        ensure_menu_keys(cx);

        let base_id = ElementId::from(self.id.clone());
        let state_id = ElementId::NamedChild(Box::new(base_id.clone()), "state".into());
        let preferred_side = self.side;
        let state =
            window.use_keyed_state(state_id, cx, |_, cx| MenuState::new(cx, preferred_side));

        let at = motion::now();
        let currently_focused = window.focused(cx);
        let focus_in_panel = state.read(cx).panel_focus.contains_focused(window, cx);
        let (
            morph_state,
            opened_at,
            highlighted,
            keyboard_nav,
            highlight_fade,
            resolved_side_cell,
            trigger_bounds_cell,
            panel_size_cell,
            panel_bounds_cell,
            panel_focus,
            prev_focus_cell,
            scroll,
        ) = state.update(cx, |s, _| {
            if self.open && !s.was_open {
                s.was_open = true;
                s.opened_at = Some(at);
                s.morph.open_at(at);
                s.highlighted = None;
                s.keyboard_nav = false;
                s.highlight_fade = None;
                s.resolved_side.set(preferred_side);
                let prev = currently_focused.filter(|h| h != &s.panel_focus);
                *s.prev_focus.borrow_mut() = prev;
                window.focus(&s.panel_focus);
            } else if !self.open && s.was_open {
                s.was_open = false;
                s.morph.close_at(at);
                s.highlighted = None;
                s.keyboard_nav = false;
                if focus_in_panel {
                    restore_focus(s.prev_focus.borrow_mut().take(), window);
                } else {
                    *s.prev_focus.borrow_mut() = None;
                }
            }
            if !self.open && !s.morph.is_visible_at(at) {
                s.opened_at = None;
            }
            if let Some(ix) = s.highlighted
                && !self.items.get(ix).is_some_and(MenuItem::is_selectable)
            {
                s.highlighted = None;
            }
            (
                s.morph,
                s.opened_at,
                s.highlighted,
                s.keyboard_nav,
                s.highlight_fade,
                s.resolved_side.clone(),
                s.trigger_bounds.clone(),
                s.panel_size.clone(),
                s.panel_bounds.clone(),
                s.panel_focus.clone(),
                s.prev_focus.clone(),
                s.scroll.clone(),
            )
        });

        let visible = self.open || morph_state.is_visible_at(at);
        #[cfg(test)]
        crate::render_log::note(&format!("{}-panel", self.id), visible);

        if self.open && self.esc_interceptor {
            let esc_id = ElementId::NamedChild(Box::new(base_id.clone()), "esc".into());
            let on_escape: Option<EscFn> = self.on_dismiss.clone().map(|dismiss| {
                let pf = panel_focus.clone();
                let prev = prev_focus_cell.clone();
                Rc::new(move |window: &mut Window, cx: &mut App| {
                    if pf.contains_focused(window, cx) {
                        restore_focus(prev.borrow_mut().take(), window);
                    }
                    dismiss(window, cx);
                }) as EscFn
            });
            watch_escape(esc_id, on_escape, window, cx);
        }

        let track_trigger = trigger_bounds_cell.clone();
        let fill = self.fill;
        let trigger = div()
            .relative()
            .when(!fill, |d| d.flex_none())
            .when(fill, |d| d.size_full())
            .child(self.trigger.unwrap_or_else(|| div().into_any_element()))
            .child(
                canvas(move |b, _, _| track_trigger.set(Some(b)), |_, (), _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            );

        let panel = visible.then(|| {
            let anchor_opt = self.anchor.or_else(|| trigger_bounds_cell.get());
            if self.open && anchor_opt.is_none() {
                window.refresh();
            }

            let dismiss_cancel = self.on_dismiss.clone();
            let pf_cancel = panel_focus.clone();
            let prev_cancel = prev_focus_cell.clone();
            let on_dismiss: MenuDismissFn = Rc::new(move |window, cx| {
                if pf_cancel.contains_focused(window, cx) {
                    restore_focus(prev_cancel.borrow_mut().take(), window);
                }
                if let Some(d) = &dismiss_cancel {
                    d(window, cx);
                }
            });

            let state_hl = state.clone();
            let on_highlight: HighlightFn = Rc::new(move |ix, by_kb, _, cx| {
                state_hl.update(cx, |s, cx| {
                    if s.highlighted != ix || s.keyboard_nav != by_kb {
                        if s.highlighted != ix {
                            s.highlight_fade = Some(HighlightFade {
                                prev: s.highlighted,
                                at: motion::now(),
                            });
                        }
                        s.highlighted = ix;
                        s.keyboard_nav = by_kb;
                        if by_kb && let Some(i) = ix {
                            s.scroll.scroll_to_item(i);
                        }
                        cx.notify();
                    }
                });
            });

            let items_for_select: Rc<[MenuItem]> = self.items.iter().cloned().collect();
            let dismiss_after_select = self.on_dismiss.clone();
            let prev_after_select = prev_focus_cell.clone();
            let on_select: SelectIndexFn = Rc::new(move |ix, window, cx| {
                let Some(MenuItem::Action(action)) = items_for_select.get(ix) else {
                    return;
                };
                if action.disabled {
                    return;
                }
                let before_select = window.focused(cx);
                if let Some(cb) = &action.on_select {
                    cb(window, cx);
                }
                if window.focused(cx) == before_select
                    && let Some(prev) = prev_after_select.borrow_mut().take()
                {
                    window.focus(&prev);
                }
                if let Some(d) = &dismiss_after_select {
                    d(window, cx);
                }
            });

            let dismiss_tab = self.on_dismiss.clone();
            let prev_tab = prev_focus_cell.clone();
            let on_tab: TabFn = Rc::new(move |is_prev, window, cx| {
                if let Some(prev) = prev_tab.borrow_mut().take() {
                    window.focus(&prev);
                }
                if is_prev {
                    window.focus_prev();
                } else {
                    window.focus_next();
                }
                if let Some(d) = &dismiss_tab {
                    d(window, cx);
                }
            });

            let content_opacity = if self.open {
                1.0
            } else {
                morph_state.content_opacity_at(at)
            };
            let panel_id = ElementId::NamedChild(Box::new(base_id.clone()), "panel".into());
            let mut list = MenuList::new(panel_id, &self.theme, self.items)
                .item_id_prefix(base_id.clone())
                .density(self.density)
                .min_width(self.min_width)
                .max_width(self.max_width.max(self.min_width))
                .max_height(self.max_height)
                .highlighted(highlighted, keyboard_nav)
                .highlight_fade(highlight_fade)
                .opened_at(opened_at)
                .content_opacity(content_opacity)
                .animate_items(self.open)
                .occlude(false)
                .scroll(scroll);
            if self.open {
                list = list
                    .focus(panel_focus)
                    .on_highlight(on_highlight)
                    .on_select(on_select)
                    .on_dismiss(on_dismiss.clone())
                    .on_tab(on_tab);
            }

            deferred(AnchoredMorph {
                inner: list.into_any_element(),
                morph: morph_state,
                open: self.open,
                preferred_side: self.side,
                align: self.align,
                offset: px(MENU_OFFSET),
                margin: px(VIEWPORT_MARGIN),
                anchor: self.anchor,
                trigger_bounds: trigger_bounds_cell,
                panel_size: panel_size_cell,
                panel_bounds: panel_bounds_cell,
                resolved_side: resolved_side_cell,
                look: menu_surface_look(&self.theme),
                origin_radius: self.origin_radius,
                origin_color: self.origin_color,
                on_dismiss: self.open.then_some(on_dismiss),
                #[cfg(test)]
                probe: None,
            })
            .with_priority(1)
        });

        let mut root = div().id(base_id).flex().flex_col();
        if fill {
            root = root.size_full();
        } else {
            root = root.flex_none().items_start();
            root.style().align_self = Some(gpui::AlignSelf::FlexStart);
        }
        root.child(trigger).children(panel)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gpui::{Context, Entity, Render, TestAppContext, VisualTestContext, div, px};

    use super::*;
    use crate::Button;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{self, press};

    fn sample_items(log: &Rc<RefCell<Vec<&'static str>>>) -> Vec<MenuItem> {
        let record = |name: &'static str| {
            let log = log.clone();
            move |_: &mut Window, _: &mut App| log.borrow_mut().push(name)
        };
        vec![
            MenuItem::label("Edición"),
            MenuItem::action("copy", "Copiar")
                .icon(Icon::Copy)
                .shortcut("Ctrl+C")
                .on_select(record("copy")),
            MenuItem::action("paste", "Pegar")
                .disabled(true)
                .shortcut("Ctrl+V")
                .on_select(record("paste")),
            MenuItem::separator(),
            MenuItem::action("pin", "Fijar")
                .checked(true)
                .on_select(record("pin")),
            MenuItem::action("delete", "Eliminar")
                .icon(Icon::Trash)
                .danger(true)
                .on_select(record("delete")),
        ]
    }

    #[test]
    fn step_menu_index_skips_labels_separators_and_disabled() {
        let log = Rc::default();
        let items = sample_items(&log);
        // Selectable indices: 1 ("copy"), 4 ("pin"), 5 ("delete").
        assert_eq!(step_menu_index(&items, None, 1, true), Some(1));
        assert_eq!(step_menu_index(&items, None, -1, true), Some(5));
        assert_eq!(step_menu_index(&items, Some(1), 1, true), Some(4));
        assert_eq!(step_menu_index(&items, Some(4), 1, true), Some(5));
        assert_eq!(
            step_menu_index(&items, Some(5), 1, true),
            Some(1),
            "wraps forward"
        );
        assert_eq!(
            step_menu_index(&items, Some(1), -1, true),
            Some(5),
            "wraps backward"
        );

        // Non-wrapping mode (for Select) clamps at both ends.
        assert_eq!(step_menu_index(&items, Some(5), 1, false), Some(5));
        assert_eq!(step_menu_index(&items, Some(1), -1, false), Some(1));

        // Empty or non-selectable lists return None.
        assert_eq!(step_menu_index(&[], None, 1, true), None);
        assert_eq!(
            step_menu_index(
                &[
                    MenuItem::label("Only label"),
                    MenuItem::separator(),
                    MenuItem::action("off", "Disabled").disabled(true),
                ],
                None,
                1,
                true,
            ),
            None
        );
    }

    struct MenuHost {
        open: bool,
        density: MenuDensity,
        log: Rc<RefCell<Vec<&'static str>>>,
        dismisses: Rc<Cell<u32>>,
        extra_long: bool,
    }

    impl Render for MenuHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let this = cx.entity();
            let mut items = sample_items(&self.log);
            if self.extra_long {
                items.push(
                    MenuItem::action(
                        "long",
                        "Acción con un nombre bastante largo que debe truncarse con elipsis",
                    )
                    .shortcut("Ctrl+Shift+L"),
                );
            }
            let menu = Menu::new("m", &t)
                .open(self.open)
                .density(self.density)
                .on_dismiss({
                    let this = this.clone();
                    let dismisses = self.dismisses.clone();
                    move |_, cx| {
                        dismisses.set(dismisses.get() + 1);
                        this.update(cx, |h, cx| {
                            h.open = false;
                            cx.notify();
                        });
                    }
                })
                .trigger(
                    Button::tonal("m-trigger", &t, "Acciones").on_click(move |_, _, cx| {
                        this.update(cx, |h, cx| {
                            h.open = !h.open;
                            cx.notify();
                        });
                    }),
                )
                .items(items);

            div().size_full().p(px(24.0)).child(menu)
        }
    }

    fn open_host(
        cx: &mut TestAppContext,
        open: bool,
        extra_long: bool,
    ) -> (Entity<MenuHost>, &mut VisualTestContext) {
        testing::open_window(cx, move |_, _| MenuHost {
            open,
            density: MenuDensity::Default,
            log: Rc::default(),
            dismisses: Rc::new(Cell::new(0)),
            extra_long,
        })
    }

    #[gpui::test]
    fn menu_keyboard_navigation_executes_actions_and_esc_restores_focus(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = open_host(cx, false, false);

        // Tab onto trigger, Enter opens the menu.
        press(vcx, "tab enter");
        assert!(view.read_with(vcx, |h, _| h.open));

        // Down skips label (0), lands on "copy" (1); Down again skips disabled (2) & separator (3),
        // lands on "pin" (4); End jumps to "delete" (5); Home jumps to "copy" (1).
        press(vcx, "down down end home enter");
        assert!(!view.read_with(vcx, |h, _| h.open));
        assert_eq!(
            view.read_with(vcx, |h, _| h.log.borrow().clone()),
            vec!["copy"]
        );

        // Re-open with Enter (focus was restored to trigger!), navigate with Up (wraps to last: "delete"),
        // then activate with Space.
        press(vcx, "enter down up space");
        assert_eq!(
            view.read_with(vcx, |h, _| h.log.borrow().clone()),
            vec!["copy", "delete"]
        );

        // Re-open with Enter, navigate inside, then press Esc -> closes and restores focus to trigger.
        press(vcx, "enter down escape");
        assert!(!view.read_with(vcx, |h, _| h.open));
        // Pressing Enter again re-opens the menu, proving trigger focus was restored.
        press(vcx, "enter");
        assert!(view.read_with(vcx, |h, _| h.open));
    }

    #[gpui::test]
    fn menu_click_executes_action_and_outside_click_dismisses(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = open_host(cx, false, false);

        testing::click_id(vcx, "m-trigger");
        assert!(view.read_with(vcx, |h, _| h.open));

        testing::click_id(vcx, "m-pin");
        assert!(!view.read_with(vcx, |h, _| h.open));
        assert_eq!(
            view.read_with(vcx, |h, _| h.log.borrow().clone()),
            vec!["pin"]
        );

        // Re-open and click outside (far corner of the window).
        press(vcx, "tab enter");
        assert!(view.read_with(vcx, |h, _| h.open));
        testing::click_at(vcx, gpui::point(px(700.0), px(500.0)));
        vcx.run_until_parked();
        assert!(!view.read_with(vcx, |h, _| h.open));
        // Outside click also restores focus to trigger so Enter re-opens immediately.
        press(vcx, "enter");
        assert!(view.read_with(vcx, |h, _| h.open));
    }

    #[gpui::test]
    fn menu_typeahead_jumps_to_the_matching_row(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = open_host(cx, false, false);
        press(vcx, "tab enter");
        assert!(view.read_with(vcx, |h, _| h.open));
        // "e" skips the label ("Edici\u{f3}n") and lands on "Eliminar"; Space is not typeahead.
        press(vcx, "e");
        press(vcx, "enter");
        assert_eq!(
            view.read_with(vcx, |h, _| h.log.borrow().clone()),
            vec!["delete"]
        );
        // A disabled row is never a typeahead hit: "p" would be "Pegar" (disabled) -> "Fijar" has no p.
        press(vcx, "enter");
        press(vcx, "p");
        press(vcx, "enter");
        assert_eq!(
            view.read_with(vcx, |h, _| h.log.borrow().len()),
            1,
            "no enabled row starts with p, so Enter had nothing highlighted"
        );
    }

    struct EdgeMenuHost {
        open: bool,
    }

    impl Render for EdgeMenuHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let this = cx.entity();
            let items = sample_items(&Rc::default());
            div().size_full().relative().child(
                div().absolute().right(px(10.0)).bottom(px(10.0)).child(
                    Menu::new("edge", &t)
                        .open(self.open)
                        .on_dismiss({
                            let this = this.clone();
                            move |_, cx| {
                                this.update(cx, |h, cx| {
                                    h.open = false;
                                    cx.notify();
                                })
                            }
                        })
                        .trigger(Button::tonal("edge-trigger", &t, "Abajo").on_click(
                            move |_, _, cx| {
                                this.update(cx, |h, cx| {
                                    h.open = !h.open;
                                    cx.notify();
                                })
                            },
                        ))
                        .items(items),
                ),
            )
        }
    }

    #[gpui::test]
    fn menu_flips_up_and_clamps_in_the_bottom_right_corner(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (_view, vcx) = testing::open_window(cx, |_, _| EdgeMenuHost { open: false });
        let trigger = testing::bounds_of(vcx, "edge-trigger").expect("trigger");
        testing::click_id(vcx, "edge-trigger");
        render_frame(vcx);
        let first = testing::bounds_of(vcx, "edge-copy").expect("first row");
        let last = testing::bounds_of(vcx, "edge-delete").expect("last row");
        let vp = vcx.update(|w, _| w.viewport_size());
        assert!(
            last.bottom() <= trigger.top(),
            "flipped above the trigger: {last:?} vs {trigger:?}"
        );
        assert!(
            first.right() <= vp.width && last.bottom() <= vp.height,
            "inside the window: {first:?} {last:?}"
        );
    }

    #[gpui::test]
    fn menu_pop_stagger_settles_to_zero_frames_at_rest(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_host(cx, false, false);
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.open = true;
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "opening menu must animate POP + Stagger::MENU"
        );
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_menu_snaps_with_zero_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = open_host(cx, false, false);
        view.update(vcx, |h, cx| {
            h.open = true;
            cx.notify();
        });
        assert_idle(vcx);
    }

    #[gpui::test]
    fn menu_layout_audit_passes_with_long_labels_and_shortcuts(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (_view, vcx) = open_host(cx, true, true);
        let frame = measure(vcx, 640.0, 460.0);
        let mut bad = Vec::new();
        let at = |what: &str| format!("menu@640: {what}");
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "menu-panel", &["menu-panel"], &mut bad);
        assert!(bad.is_empty(), "layout audit failed: {bad:#?}");
    }

    #[gpui::test]
    fn menu_morph_grows_from_trigger_folds_back_on_close_and_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_host(cx, false, false);
        assert_idle(vcx);

        let trigger = testing::bounds_of(vcx, "m-trigger").expect("trigger");
        testing::click_id(vcx, "m-trigger");
        assert!(view.read_with(vcx, |h, _| h.open));

        // Frame 0: morph starts at trigger origin.
        let panel_start = testing::bounds_of(vcx, "menu-panel").expect("panel start");
        assert!(
            (panel_start.origin.x - trigger.origin.x).abs() < px(2.0)
                && (panel_start.origin.y - trigger.origin.y).abs() < px(2.0),
            "menu morph starts at trigger origin: {panel_start:?} vs {trigger:?}"
        );

        // Halfway through 450 ms open, panel is travelling toward final position.
        crate::motion::testing::advance(Duration::from_millis(200));
        render_frame(vcx);
        let panel_mid = testing::bounds_of(vcx, "menu-panel").expect("panel mid");
        assert_ne!(panel_mid.origin.y, panel_start.origin.y);

        // Settle open -> zero idle frames.
        settle(vcx);
        assert_idle(vcx);
        let panel_open = testing::bounds_of(vcx, "menu-panel").expect("panel open");
        assert!(panel_open.top() >= trigger.bottom());

        // Dismiss via Esc -> model closes immediately, panel stays visible while folding (320 ms),
        // then unmounts and reaches zero idle frames.
        press(vcx, "escape");
        vcx.run_until_parked();
        assert!(!view.read_with(vcx, |h, _| h.open));
        crate::motion::testing::advance(Duration::from_millis(120));
        render_frame(vcx);
        assert!(
            crate::render_log::visible("m-panel"),
            "menu panel stays visible while folding back into trigger"
        );

        settle(vcx);
        assert_idle(vcx);
        assert!(
            !crate::render_log::visible("m-panel"),
            "menu panel unmounts once morph close lands"
        );
    }
}
