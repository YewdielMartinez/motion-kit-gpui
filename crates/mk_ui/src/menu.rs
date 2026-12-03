//! `Menu`: anchored floating option list with keyboard navigation and staggered `POP` entrance.
//!
//! Opens relative to its `trigger` via [`Positioned`](crate::positioner::Positioned) (automatic
//! viewport flipping and clamping with an 8 px margin), supports [`MenuDensity::Default`] (32 px)
//! and [`MenuDensity::Compact`] (28 px), section labels, separators, icons, shortcuts, checkmarks,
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
//! | `Enter` / `Space` | Execute highlighted action and dismiss |
//! | `Esc` | Dismiss even if focus is elsewhere; restores focus to trigger when focus was inside the menu |
//!
//! # Parity vs web
//!
//! * Web `.mk-menu` rows are 48 px (`36 px` compact) with 20 px radius for touch targets; desktop
//!   uses 32 px rows (`Radius::SM` 12 px) and 28 px compact (`Radius::PILL` 10 px), matching
//!   `docs/teoria-de-diseno.md` §4 and §12.
//! * Web `blurIn('pop')` blurs items as they stagger; GPUI lacks per-element blur, so
//!   [`enter_pose`](crate::motion::enter_pose) fades opacity on `e^2` with `Enter::Pop` and
//!   [`Stagger::MENU`] (350 ms item, 40 ms gap, 100 ms delay).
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
    AnyElement, App, BorderStyle, Bounds, ContentMask, Context, Corners, DispatchPhase, Display,
    Div, Edges, Element, ElementId, FocusHandle, FontWeight, Global, GlobalElementId,
    HitboxBehavior, InspectorElementId, IntoElement, LayoutId, Modifiers, MouseButton,
    MouseDownEvent, ParentElement, Pixels, Point, Position, RenderOnce, Rgba, ScrollHandle,
    SharedString, Size, Style, Subscription, Window, actions, canvas, deferred, div, point,
    prelude::*, px, quad, size, transparent_black,
};
use mk_icons::{Icon, icon};
use mk_theme::{Radius, Theme};

use crate::focus;
use crate::layout_probe::{self, BoxKind};
use crate::motion::{
    self, DISABLED_OPACITY, Enter, Interaction, Morph, Pose, Stagger, elevation, enter_pose,
    reduced_motion, state_layer,
};
use crate::positioner::{Align, PositionRequest, Side, resolve_position};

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
/// Gap (px) between the trigger and the menu panel.
const MENU_OFFSET: f32 = 6.0;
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

/// Shared floating menu surface style (`c.surface_2`, 1 px `c.outline_soft`, `Radius::MD` 16 px,
/// `elevation::shadow`). Reusable by `Select` and `ContextMenu`.
#[allow(dead_code)]
pub(crate) fn menu_panel_style(theme: &Theme, min_width: f32, max_width: f32) -> Div {
    let c = theme.colors;
    let ty = theme.typography;
    div()
        .min_w(px(min_width))
        .max_w(px(max_width))
        .p(px(4.0))
        .rounded(px(Radius::MD))
        .bg(c.surface_2)
        .border_1()
        .border_color(c.outline_soft)
        .shadow(elevation::shadow(theme))
        .font_family(ty.ui_family)
        .text_color(c.text)
        .text_size(px(ty.ui_size_md))
        .flex()
        .flex_col()
        .occlude()
}

pub(crate) type HighlightFn = Rc<dyn Fn(Option<usize>, bool, &mut Window, &mut App) + 'static>;
pub(crate) type SelectIndexFn = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;
pub(crate) type TabFn = Rc<dyn Fn(bool, &mut Window, &mut App) + 'static>;

/// Reusable menu item list with keyboard context [`CONTEXT`], staggered `POP` entrance
/// (`Stagger::MENU`), Material state layers, and 2 px inner keyboard focus ring.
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
    entrance_side: Side,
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
            min_width: 200.0,
            max_width: 320.0,
            max_height: MENU_MAX_HEIGHT,
            highlighted: None,
            keyboard_nav: false,
            opened_at: None,
            entrance_side: Side::Bottom,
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

    pub(crate) fn entrance_side(mut self, side: Side) -> Self {
        self.entrance_side = side;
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
    let item_dy = if pose.is_rest() {
        0.0
    } else {
        -4.0 * (1.0 - pose.opacity)
    };

    match item {
        MenuItem::Separator => div()
            .w_full()
            .h(px(1.0))
            .my(px(4.0))
            .flex_none()
            .bg(c.outline_soft)
            .opacity(pose.opacity)
            .into_any_element(),

        MenuItem::Label(text) => div()
            .w_full()
            .px(px(row_px))
            .py(px(4.0))
            .flex_none()
            .overflow_hidden()
            .text_ellipsis()
            .whitespace_nowrap()
            .font_family(ty.ui_family)
            .text_size(px(ty.ui_size_xs))
            .font_weight(FontWeight::MEDIUM)
            .text_color(c.muted)
            .opacity(pose.opacity)
            .relative()
            .top(px(item_dy))
            .child(text.clone())
            .into_any_element(),

        MenuItem::Action(action) => {
            let enabled = !action.disabled;
            let is_highlighted = enabled && env.highlighted == Some(ix);
            let show_ring = is_highlighted && env.keyboard_nav;
            // A checked row is the active selection: `accent_soft` fill (user decision) with
            // `on_selected` text; hover / press layers go on top of whichever base it has.
            let base_bg = if action.checked && !action.danger {
                theme.selected_fill()
            } else {
                c.surface_2
            };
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
            let hover_bg = state_layer(fg, base_bg, Interaction::Hover);
            let press_bg = state_layer(fg, base_bg, Interaction::Press);

            let row_id =
                ElementId::NamedChild(Box::new(env.item_id_prefix.clone()), action.id.clone());
            let selector_id = row_id.to_string();

            let mut row = div()
                .id(row_id)
                .debug_selector(move || selector_id)
                .relative()
                .top(px(item_dy))
                .w_full()
                .h(px(row_h))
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
                .opacity(if enabled {
                    pose.opacity
                } else {
                    pose.opacity * DISABLED_OPACITY
                })
                .when(action.checked && !action.danger, |d| d.bg(base_bg))
                .when(is_highlighted, |d| d.bg(hover_bg))
                .when(enabled, |d| {
                    let on_hover_hl = env.on_highlight.cloned();
                    let on_click_sel = env.on_select.cloned();
                    let was_kb = env.keyboard_nav;
                    let has_click = on_click_sel.is_some();
                    d.when(has_click, |d| {
                        d.cursor_pointer()
                            .hover(move |s| s.bg(hover_bg))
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

            row.into_any_element()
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
        let total_anim = Stagger::MENU.total(n);
        let anim_running =
            self.animate_items && !reduced_motion() && elapsed.is_some_and(|el| el < total_anim);

        let row_env = RowEnv {
            highlighted: self.highlighted,
            keyboard_nav: self.keyboard_nav,
            on_highlight: self.on_highlight.as_ref(),
            on_select: self.on_select.as_ref(),
            ..RowEnv::for_items(&theme, density, &self.items, &self.item_id_prefix)
        };
        let mut rows: Vec<AnyElement> = Vec::with_capacity(n);
        for (ix, item) in self.items.iter().enumerate() {
            let stagger_ix = if self.entrance_side == Side::Top {
                n - 1 - ix
            } else {
                ix
            };
            let pose = match elapsed {
                Some(el) => enter_pose(Enter::Pop, stagger_ix, Stagger::MENU, el),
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
                .p(px(4.0))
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

/// Window-level `Esc` interceptor alive only while the menu is open.
pub(crate) struct MenuEscWatch {
    pub(crate) dismiss: Rc<RefCell<Option<MenuDismissFn>>>,
    pub(crate) panel_focus: Rc<RefCell<Option<FocusHandle>>>,
    pub(crate) prev_focus: Rc<RefCell<Option<FocusHandle>>>,
    _sub: Subscription,
}

impl MenuEscWatch {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let dismiss: Rc<RefCell<Option<MenuDismissFn>>> = Rc::new(RefCell::new(None));
        let panel_focus: Rc<RefCell<Option<FocusHandle>>> = Rc::new(RefCell::new(None));
        let prev_focus: Rc<RefCell<Option<FocusHandle>>> = Rc::new(RefCell::new(None));
        let d = dismiss.clone();
        let pf = panel_focus.clone();
        let prev = prev_focus.clone();
        let sub = cx.intercept_keystrokes(move |ev, window, cx| {
            if ev.keystroke.key == "escape" && ev.keystroke.modifiers == Modifiers::default() {
                let inside = pf
                    .borrow()
                    .as_ref()
                    .is_some_and(|h| h.contains_focused(window, cx));
                if inside {
                    if let Some(p) = prev.borrow_mut().take() {
                        window.focus(&p);
                    } else {
                        window.blur();
                    }
                }
                if let Some(f) = d.borrow().clone() {
                    f(window, cx);
                    cx.stop_propagation();
                }
            }
        });
        Self {
            dismiss,
            panel_focus,
            prev_focus,
            _sub: sub,
        }
    }
}

struct MenuState {
    morph: Morph,
    was_open: bool,
    opened_at: Option<Instant>,
    highlighted: Option<usize>,
    keyboard_nav: bool,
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
            morph: Morph::new()
                .with_durations(motion::MENU_OPEN_DURATION, motion::MENU_CLOSE_DURATION),
            was_open: false,
            opened_at: None,
            highlighted: None,
            keyboard_nav: false,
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

pub(crate) struct MorphMenuPrepaint {
    panel_rect: Bounds<Pixels>,
    hit_bounds: Bounds<Pixels>,
    radii: Corners<Pixels>,
    surface_alpha: f32,
    shadow_alpha: f32,
    face_alpha: f32,
}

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
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for MorphMenuElement {
    type RequestLayoutState = LayoutId;
    type PrepaintState = MorphMenuPrepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let inner_layout_id = self.inner.request_layout(window, cx);
        let style = Style {
            position: Position::Absolute,
            display: Display::Flex,
            ..Style::default()
        };
        let layout_id = window.request_layout(style, [inner_layout_id], cx);
        (layout_id, inner_layout_id)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        inner_layout_id: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let inner_bounds = window.layout_bounds(*inner_layout_id);
        let measured_size = inner_bounds.size;
        let popup_size = if self.open {
            self.panel_size.set(Some(measured_size));
            measured_size
        } else {
            self.panel_size.get().unwrap_or(measured_size)
        };

        let trigger = self.trigger_bounds.get();
        let anchor_opt = self.anchor.or(trigger);
        let anchor =
            anchor_opt.unwrap_or_else(|| Bounds::new(bounds.origin, size(px(0.0), px(0.0))));
        let morph_origin = anchor_opt
            .filter(|b| f32::from(b.size.width) >= 4.0 && f32::from(b.size.height) >= 4.0);

        let viewport = Bounds {
            origin: Point::default(),
            size: window.viewport_size(),
        };
        let client_inset = window.client_inset().unwrap_or(px(0.0));
        let req = PositionRequest::new(anchor, popup_size, viewport)
            .preferred_side(self.preferred_side)
            .align(self.align)
            .offset(self.offset)
            .margin(self.margin)
            .flip(true)
            .clamp(true)
            .frame_insets(Edges::all(client_inset));
        let resolved = resolve_position(&req);
        self.resolved_side.set(resolved.side);
        let final_bounds = resolved.bounds(popup_size);
        self.panel_bounds.set(final_bounds);

        let frame = self.morph.surface_tick(window, morph_origin, final_bounds);
        let (raw_rect, progress, face_opacity, surface_opacity) = match frame {
            Some(f) => (f.rect, f.progress, f.face_opacity, f.surface_opacity),
            None => (morph_origin.unwrap_or(final_bounds), 0.0, 0.0, 0.0),
        };
        let panel_rect = Bounds::new(
            point(raw_rect.origin.x.round(), raw_rect.origin.y.round()),
            size(raw_rect.size.width.round(), raw_rect.size.height.round()),
        );

        let start_r = match morph_origin {
            Some(orig) => self
                .origin_radius
                .unwrap_or_else(|| (f32::from(orig.size.height) * 0.5).min(self.final_radius)),
            None => self.origin_radius.unwrap_or(self.final_radius),
        };
        let r = motion::lerp(start_r, self.final_radius, progress).max(0.0);
        let radii = Corners::all(px(r)).clamp_radii_for_quad_size(panel_rect.size);

        let hit_bounds = panel_rect.union(&final_bounds);
        if self.open {
            window.insert_hitbox(final_bounds, HitboxBehavior::BlockMouse);
        }

        let content_origin = match morph_origin {
            Some(orig) => {
                let cw = orig.size.width.min(final_bounds.size.width);
                let ch = orig.size.height.min(final_bounds.size.height);
                let clamped_left = (orig.origin.x - final_bounds.origin.x)
                    .clamp(px(0.0), (final_bounds.size.width - cw).max(px(0.0)));
                let clamped_top = (orig.origin.y - final_bounds.origin.y)
                    .clamp(px(0.0), (final_bounds.size.height - ch).max(px(0.0)));
                let t_inv = (1.0 - progress).max(0.0);
                point(
                    panel_rect.origin.x + ((orig.size.width - cw) * 0.5 - clamped_left) * t_inv,
                    panel_rect.origin.y + ((orig.size.height - ch) * 0.5 - clamped_top) * t_inv,
                )
            }
            None => {
                let c = panel_rect.center();
                point(
                    c.x - final_bounds.size.width * 0.5,
                    c.y - final_bounds.size.height * 0.5,
                )
            }
        };
        let delta = content_origin - inner_bounds.origin;
        let delta = point(delta.x.round(), delta.y.round());

        if self.open {
            window.with_content_mask(
                Some(ContentMask {
                    bounds: final_bounds,
                }),
                |window| {
                    window.with_element_offset(delta, |window| {
                        self.inner.prepaint(window, cx);
                    });
                },
            );
        } else {
            // Prevent hitboxes inside the shrinking menu from catching clicks while closing.
            window.with_content_mask(
                Some(ContentMask {
                    bounds: Bounds::default(),
                }),
                |window| {
                    window.with_element_offset(delta, |window| {
                        self.inner.prepaint(window, cx);
                    });
                },
            );
        }

        let shadow_alpha = (progress * surface_opacity).clamp(0.0, 1.0);
        let face_alpha = if self.origin_color.is_some() {
            (face_opacity * surface_opacity).clamp(0.0, 1.0)
        } else {
            0.0
        };

        MorphMenuPrepaint {
            panel_rect,
            hit_bounds,
            radii,
            surface_alpha: surface_opacity,
            shadow_alpha,
            face_alpha,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _inner_layout_id: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let rect = prepaint.panel_rect;
        let c = self.theme.colors;
        if rect.size.width > px(0.0) && rect.size.height > px(0.0) {
            if prepaint.shadow_alpha > 0.001 {
                let mut shadows = elevation::shadow(&self.theme);
                if prepaint.shadow_alpha < 1.0 {
                    for s in &mut shadows {
                        s.color.a *= prepaint.shadow_alpha;
                    }
                }
                window.paint_shadows(rect, prepaint.radii, &shadows);
            }
            if prepaint.surface_alpha > 0.001 {
                let bg = Rgba {
                    a: c.surface_2.a * prepaint.surface_alpha,
                    ..c.surface_2
                };
                window.paint_quad(gpui::fill(rect, bg).corner_radii(prepaint.radii));
            }
            window.with_content_mask(Some(ContentMask { bounds: rect }), |window| {
                self.inner.paint(window, cx);
            });
            if prepaint.face_alpha > 0.001
                && let Some(fc) = self.origin_color
            {
                let face_bg = Rgba {
                    a: fc.a * prepaint.face_alpha,
                    ..fc
                };
                window.paint_quad(gpui::fill(rect, face_bg).corner_radii(prepaint.radii));
            }
            if prepaint.surface_alpha > 0.001 {
                let border = Rgba {
                    a: c.outline_soft.a * prepaint.surface_alpha,
                    ..c.outline_soft
                };
                window.paint_quad(quad(
                    rect,
                    prepaint.radii,
                    transparent_black(),
                    Edges::all(px(1.0)),
                    border,
                    BorderStyle::Solid,
                ));
            }
        }

        if self.open
            && let Some(dismiss) = self.on_dismiss.clone()
        {
            let hit_bounds = prepaint.hit_bounds;
            let ignore_trigger = if self.anchor.is_some() {
                None
            } else {
                Some(self.trigger_bounds.clone())
            };
            window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && !hit_bounds.contains(&ev.position)
                    && !ignore_trigger
                        .as_ref()
                        .and_then(|tb| tb.get())
                        .is_some_and(|tb| tb.contains(&ev.position))
                {
                    dismiss(window, cx);
                }
            });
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
    /// [`MenuDensity::Default`], and width bounds `200..=320` px.
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            trigger: None,
            open: false,
            side: Side::Bottom,
            align: Align::Start,
            density: MenuDensity::Default,
            min_width: 200.0,
            max_width: 320.0,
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

    /// Minimum panel width in logical px (default `200.0`).
    pub fn min_width(mut self, min_width: f32) -> Self {
        self.min_width = min_width.max(0.0);
        self
    }

    /// Maximum panel width in logical px (default `320.0`).
    pub fn max_width(mut self, max_width: f32) -> Self {
        self.max_width = max_width.max(0.0);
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
                    if let Some(prev) = s.prev_focus.borrow_mut().take() {
                        window.focus(&prev);
                    } else {
                        window.blur();
                    }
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
            let watch = window.use_keyed_state(esc_id, cx, |_, cx| MenuEscWatch::new(cx));
            let dismiss_clone = self.on_dismiss.clone();
            let pf = panel_focus.clone();
            let prev = prev_focus_cell.borrow().clone();
            watch.update(cx, |w, _| {
                *w.dismiss.borrow_mut() = dismiss_clone;
                *w.panel_focus.borrow_mut() = Some(pf);
                *w.prev_focus.borrow_mut() = prev;
            });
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
                    if let Some(prev) = prev_cancel.borrow_mut().take() {
                        window.focus(&prev);
                    } else {
                        window.blur();
                    }
                }
                if let Some(d) = &dismiss_cancel {
                    d(window, cx);
                }
            });

            let state_hl = state.clone();
            let on_highlight: HighlightFn = Rc::new(move |ix, by_kb, _, cx| {
                state_hl.update(cx, |s, cx| {
                    if s.highlighted != ix || s.keyboard_nav != by_kb {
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
                .highlighted(highlighted, keyboard_nav)
                .opened_at(opened_at)
                .entrance_side(resolved_side_cell.get())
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

            deferred(MorphMenuElement {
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
                final_radius: Radius::MD,
                origin_radius: self.origin_radius,
                origin_color: self.origin_color,
                theme: self.theme,
                on_dismiss: self.open.then_some(on_dismiss),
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
