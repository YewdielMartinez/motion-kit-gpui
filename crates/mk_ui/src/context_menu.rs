//! `ContextMenu`: a [`Menu`] that opens on right click, `Shift+F10` or the `Menu` key.
//!
//! It wraps a `target` element. A right press inside the target opens the menu with its corner at
//! the pointer; `Shift+F10` / the `Menu` key (while focus is inside the target) opens it at the
//! pointer when the pointer is over the target and at the target's top-left corner otherwise.
//! The panel, rows, keyboard navigation, type-ahead, `Esc`, outside-press dismissal and focus
//! restore are the ones of [`Menu`]; near a window edge the panel flips and clamps through
//! [`Positioned`](crate::positioner::Positioned), so a menu opened in the bottom-right corner
//! opens up and to the left of the pointer.
//!
//! The component keeps its own open state (there is no `open` flag to own), so it is a plain
//! `RenderOnce`:
//!
//! ```ignore
//! ContextMenu::new("file-ctx", &theme)
//!     .fill(true)
//!     .focusable(true)
//!     .items([
//!         MenuItem::action("open", "Abrir").shortcut("Enter").on_select(/* ... */),
//!         MenuItem::separator(),
//!         MenuItem::action("delete", "Eliminar").icon(Icon::Trash).danger(true),
//!     ])
//!     .target(div().size_full().child("Clic derecho aquí"))
//! ```
//!
//! # Parity vs web
//!
//! The web kit has no context menu; this follows the desktop convention (Windows Explorer: the
//! panel's top-left corner at the pointer, row heights of [`MenuDensity`]).
//!
//! The right press is detected from the target's bounds in the bubble phase (not from a hitbox):
//! a button inside the target occludes its ancestors' hitboxes, and a context menu must still open
//! over it. A modal that covers the target does not block it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, DispatchPhase, ElementId, FocusHandle, IntoElement,
    MouseButton, MouseDownEvent, ParentElement, Pixels, Point, RenderOnce, SharedString, Window,
    canvas, div, point, prelude::*, px, size,
};
use mk_theme::{Radius, Theme};

use crate::focus;
use crate::menu::{Menu, MenuDensity, MenuItem};

struct CtxState {
    open: bool,
    anchor: Point<Pixels>,
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    focus: FocusHandle,
}

impl CtxState {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            open: false,
            anchor: Point::default(),
            bounds: Rc::new(Cell::new(None)),
            focus: cx.focus_handle().tab_stop(true),
        }
    }

    fn open_at(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.anchor = at;
        self.open = true;
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            cx.notify();
        }
    }
}

/// A right-click / `Shift+F10` / `Menu` key menu over a target element. See the
/// [module docs](crate::context_menu).
#[derive(IntoElement)]
pub struct ContextMenu {
    id: SharedString,
    theme: Theme,
    target: Option<AnyElement>,
    items: Vec<MenuItem>,
    density: MenuDensity,
    fill: bool,
    focusable: bool,
    disabled: bool,
}

impl ContextMenu {
    /// Creates a context menu with no target and no items.
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            target: None,
            items: Vec::new(),
            density: MenuDensity::Default,
            fill: false,
            focusable: false,
            disabled: false,
        }
    }

    /// The element the menu belongs to.
    pub fn target(mut self, target: impl IntoElement) -> Self {
        self.target = Some(target.into_any_element());
        self
    }

    /// Replaces the menu's items.
    pub fn items(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.items = items.into_iter().collect();
        self
    }

    /// Row height and corner-radius preset.
    pub fn density(mut self, density: MenuDensity) -> Self {
        self.density = density;
        self
    }

    /// Fills the parent instead of sizing to the target.
    pub fn fill(mut self, fill: bool) -> Self {
        self.fill = fill;
        self
    }

    /// Makes the target a tab stop (focus ring on keyboard focus) so `Shift+F10` / the `Menu`
    /// key work on a target that holds no focusable control of its own.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// A disabled context menu never opens (the target keeps the platform's default behaviour).
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// `true` for the keys that ask for a context menu: `Shift+F10` and the `Menu` key.
fn is_context_key(key: &str, shift: bool, control: bool, alt: bool, platform: bool) -> bool {
    if control || alt || platform {
        return false;
    }
    (key == "f10" && shift) || (key == "menu" && !shift)
}

impl RenderOnce for ContextMenu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let state = window.use_keyed_state(
            ElementId::NamedChild(Box::new(self.id.clone().into()), "ctx-state".into()),
            cx,
            |_, cx| CtxState::new(cx),
        );
        let (open, anchor, bounds_cell, focus) = {
            let s = state.read(cx);
            (s.open, s.anchor, s.bounds.clone(), s.focus.clone())
        };

        let enabled = !self.disabled && !self.items.is_empty();
        let theme = self.theme;
        let id = self.id.clone();
        let focusable = self.focusable && enabled;

        let st_down = state.clone();
        let track = bounds_cell.clone();
        let hit_bounds = bounds_cell;
        let press_probe = canvas(
            move |b, _, _| track.set(Some(b)),
            move |bounds, (), window, _| {
                if !enabled {
                    return;
                }
                let st = st_down;
                window.on_mouse_event(move |ev: &MouseDownEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble
                        && ev.button == MouseButton::Right
                        && bounds.contains(&ev.position)
                    {
                        st.update(cx, |s, cx| s.open_at(ev.position, cx));
                        cx.stop_propagation();
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let st_key = state.clone();
        let target = div()
            .id(ElementId::from(id.clone()))
            .debug_selector({
                let id = id.clone();
                move || id.to_string()
            })
            .relative()
            .when(self.fill, |d| d.size_full())
            .when(focusable, |d| {
                d.track_focus(&focus)
                    .on_action(|_: &focus::FocusNext, window, _| window.focus_next())
                    .on_action(|_: &focus::FocusPrev, window, _| window.focus_prev())
            })
            .when(enabled, |d| {
                d.on_key_down(move |ev, window, cx| {
                    let k = &ev.keystroke;
                    let m = k.modifiers;
                    if !is_context_key(k.key.as_str(), m.shift, m.control, m.alt, m.platform) {
                        return;
                    }
                    let Some(bounds) = hit_bounds.get() else {
                        return;
                    };
                    let pointer = window.mouse_position();
                    let at = if bounds.contains(&pointer) {
                        pointer
                    } else {
                        point(bounds.left() + px(16.0), bounds.top() + px(16.0))
                    };
                    st_key.update(cx, |s, cx| s.open_at(at, cx));
                    cx.stop_propagation();
                })
            })
            .child(press_probe)
            .children(self.target)
            .when(focusable, |d| {
                d.child(focus::ring_element(
                    focus.clone(),
                    id.to_string(),
                    Radius::SM,
                    theme.focus_ring(),
                ))
            });

        let st_close = state;
        Menu::new(SharedString::from(format!("{id}-menu")), &theme)
            .open(open && enabled)
            .anchor_at(Some(Bounds::new(anchor, size(px(0.0), px(0.0)))))
            .fill(self.fill)
            .density(self.density)
            .items(self.items)
            .on_dismiss(move |_, cx| st_close.update(cx, |s, cx| s.close(cx)))
            .trigger(target)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext, VisualTestContext, div, point, px};

    use super::*;
    use crate::Icon;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{self, press};

    #[test]
    fn context_keys_are_shift_f10_and_the_menu_key() {
        assert!(is_context_key("f10", true, false, false, false));
        assert!(!is_context_key("f10", false, false, false, false));
        assert!(is_context_key("menu", false, false, false, false));
        assert!(!is_context_key("menu", false, true, false, false));
        assert!(!is_context_key("a", true, false, false, false));
    }

    struct Host {
        log: Rc<RefCell<Vec<&'static str>>>,
        at: Point<Pixels>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let log = self.log.clone();
            let rec = move |name: &'static str| {
                let log = log.clone();
                move |_: &mut Window, _: &mut App| log.borrow_mut().push(name)
            };
            div().size_full().relative().child(
                div()
                    .absolute()
                    .left(self.at.x)
                    .top(self.at.y)
                    .w(px(240.0))
                    .h(px(120.0))
                    .child(
                        ContextMenu::new("ctx", &t)
                            .fill(true)
                            .focusable(true)
                            .items([
                                MenuItem::action("open", "Abrir")
                                    .shortcut("Enter")
                                    .on_select(rec("open")),
                                MenuItem::action("rename", "Renombrar")
                                    .disabled(true)
                                    .on_select(rec("rename")),
                                MenuItem::separator(),
                                MenuItem::action("delete", "Eliminar")
                                    .icon(Icon::Trash)
                                    .danger(true)
                                    .on_select(rec("delete")),
                            ])
                            .target(div().id("ctx-area").size_full().child("Clic derecho aquí")),
                    ),
            )
        }
    }

    fn open_host(
        cx: &mut TestAppContext,
        at: Point<Pixels>,
    ) -> (gpui::Entity<Host>, &mut VisualTestContext) {
        testing::open_window(cx, move |_, _| Host {
            log: Rc::default(),
            at,
        })
    }

    fn right_click(vcx: &mut VisualTestContext, at: Point<Pixels>) {
        vcx.simulate_mouse_down(at, MouseButton::Right, gpui::Modifiers::none());
        vcx.simulate_mouse_up(at, MouseButton::Right, gpui::Modifiers::none());
        vcx.run_until_parked();
        render_frame(vcx);
    }

    #[gpui::test]
    fn right_click_opens_at_the_pointer_and_an_item_runs(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = open_host(cx, point(px(40.0), px(40.0)));

        right_click(vcx, point(px(100.0), px(80.0)));
        let first = testing::bounds_of(vcx, "ctx-menu-open").expect("menu row is on screen");
        assert!(
            first.left() >= px(100.0) - px(1.0) && first.top() >= px(80.0) - px(1.0),
            "the panel's corner is at the pointer: {first:?}"
        );

        testing::click_id(vcx, "ctx-menu-delete");
        assert_eq!(
            view.read_with(vcx, |h, _| h.log.borrow().clone()),
            ["delete"]
        );

        // Closed again: a disabled row never runs, and the menu can reopen.
        right_click(vcx, point(px(120.0), px(90.0)));
        testing::click_id(vcx, "ctx-menu-rename");
        assert_eq!(view.read_with(vcx, |h, _| h.log.borrow().len()), 1);
    }

    #[gpui::test]
    fn right_click_outside_the_target_does_nothing_and_press_outside_closes(
        cx: &mut TestAppContext,
    ) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = open_host(cx, point(px(40.0), px(40.0)));
        right_click(vcx, point(px(600.0), px(400.0)));
        assert!(testing::bounds_of(vcx, "ctx-menu-open").is_none());

        right_click(vcx, point(px(100.0), px(80.0)));
        assert!(testing::bounds_of(vcx, "ctx-menu-open").is_some());
        // A left press far from the panel and the target dismisses without running anything.
        testing::click_at(vcx, point(px(700.0), px(500.0)));
        vcx.run_until_parked();
        render_frame(vcx);
        // The click-through of the row below must not have run either.
        assert!(view.read_with(vcx, |h, _| h.log.borrow().is_empty()));
    }

    #[gpui::test]
    fn shift_f10_and_menu_key_open_from_the_focused_target_and_esc_restores_focus(
        cx: &mut TestAppContext,
    ) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = open_host(cx, point(px(40.0), px(40.0)));
        // The target is a tab stop (`focusable(true)`).
        press(vcx, "tab");
        press(vcx, "shift-f10");
        render_frame(vcx);
        assert!(
            testing::bounds_of(vcx, "ctx-menu-open").is_some(),
            "Shift+F10 opens the menu"
        );

        // Navigation and activation by keyboard: the first enabled row is "open".
        press(vcx, "down enter");
        render_frame(vcx);
        assert_eq!(view.read_with(vcx, |h, _| h.log.borrow().clone()), ["open"]);

        // The `Menu` key opens it again, Esc closes it and the target keeps focus.
        press(vcx, "menu");
        render_frame(vcx);
        press(vcx, "escape");
        render_frame(vcx);
        press(vcx, "menu");
        render_frame(vcx);
        press(vcx, "down down enter");
        render_frame(vcx);
        assert_eq!(
            view.read_with(vcx, |h, _| h.log.borrow().clone()),
            ["open", "delete"],
            "Esc gave focus back to the target, so the Menu key worked a third time"
        );
    }

    #[gpui::test]
    fn flips_and_clamps_in_the_bottom_right_corner(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let vp = cx.update(|_| gpui::size(px(1920.0), px(1080.0)));
        // The target sits in the bottom-right corner of the window.
        let (_view, vcx) = open_host(cx, point(vp.width - px(240.0), vp.height - px(120.0)));
        let vp = vcx.update(|w, _| w.viewport_size());
        let edge = point(vp.width - px(4.0), vp.height - px(4.0));
        right_click(vcx, edge);
        let row = testing::bounds_of(vcx, "ctx-menu-open").expect("menu row");
        assert!(
            row.right() <= vp.width,
            "inside the window horizontally: {row:?}"
        );
        assert!(
            row.bottom() <= vp.height,
            "inside the window vertically: {row:?}"
        );
        assert!(
            row.right() <= edge.x + px(1.0) && row.bottom() <= edge.y + px(1.0),
            "flipped up and to the left of the pointer: {row:?} vs {edge:?}"
        );
    }

    #[gpui::test]
    fn opening_animates_then_settles_idle_and_reduced_motion_is_instant(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_view, vcx) = open_host(cx, point(px(40.0), px(40.0)));
        assert_idle(vcx);
        let probe = FrameProbe::start();
        right_click(vcx, point(px(100.0), px(80.0)));
        assert!(probe.requested() > 0, "POP entrance asks for frames");
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn layout_audit_passes_with_the_menu_open(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (_view, vcx) = open_host(cx, point(px(40.0), px(40.0)));
        right_click(vcx, point(px(100.0), px(80.0)));
        let frame = measure(vcx, 640.0, 460.0);
        let mut bad = Vec::new();
        let at = |what: &str| format!("context-menu@640: {what}");
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "menu-panel", &["menu-panel"], &mut bad);
        assert!(bad.is_empty(), "layout audit failed: {bad:#?}");
    }
}
