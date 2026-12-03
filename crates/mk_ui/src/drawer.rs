//! `Drawer`: edge-docked sheet panel (`Left`, `Right`, or `Bottom`) with `SHEET` / `power3.in`
//! motion, backdrop scrim, Esc dismissal, focus restoration, and keyboard focus trapping.
//!
//! Parity notes vs web (`drawer.css` / `dialog/engine.ts`):
//! - Web builds `mk-drawer` on `<dialog>` with `inset: 8px` floating panels and `border-radius`
//!   24 px (`Radius::LG`), squaring outer edges on narrow viewports (`< 680 px`) and bottom corners
//!   on `Bottom` drawers (`480 / 640 / 800 px` max width by size). GPUI anchors the overlay to
//!   `(0, 0)` in window space and reproduces the same geometry, clamping extents to the viewport.
//! - Open uses `560 ms` with `ease::SHEET`; side panels close in `448 ms` (`0.8×`) with cubic
//!   ease-in (`power3.in`), and `Bottom` closes in `560 ms` with `ease::SHEET`. Drag-to-dismiss on
//!   `Bottom` drawers is omitted.
//!
//! ```ignore
//! Drawer::new("filters", &theme)
//!     .open(self.open)
//!     .side(DrawerSide::Right)
//!     .size(DrawerSize::Md)
//!     .title("Filters")
//!     .description("Narrow the list.")
//!     .on_close(cx.listener(|this, _, cx| { this.open = false; cx.notify(); }))
//!     .child("Filter controls...")
//! ```

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Corner, ElementId, FocusHandle, IntoElement, Modifiers, MouseButton,
    ParentElement, RenderOnce, ScrollHandle, SharedString, Subscription, Window, actions, anchored,
    deferred, div, point, prelude::*, px, relative,
};
use mk_icons::Icon;
use mk_theme::{Radius, Rgba, Theme, tokens};

use crate::button::IconButton;
use crate::focus::{FocusNext, FocusPrev};
use crate::motion::{self, CubicBezier, Ease, Tween, elevation};

actions!(
    mk_drawer,
    [
        /// `Esc` inside an open drawer: close it (runs `on_close`).
        Cancel,
    ]
);

/// Key context of the drawer surface.
pub const CONTEXT: &str = "MkDrawer";

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys([gpui::KeyBinding::new("escape", Cancel, Some(CONTEXT))]);
}

/// Edge the [`Drawer`] slides out from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DrawerSide {
    /// Docked to the left edge.
    Left,
    /// Docked to the right edge (default).
    #[default]
    Right,
    /// Docked to the bottom edge (centered sheet, 480 / 640 / 800 px max width by size).
    Bottom,
}

/// Preset extents for [`Drawer`]. Clamped to the viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DrawerSize {
    /// 320 px wide (Left/Right) or 280 px tall (Bottom).
    Sm,
    /// 400 px wide (Left/Right) or 400 px tall (Bottom). Default.
    #[default]
    Md,
    /// 560 px wide (Left/Right) or 560 px tall (Bottom).
    Lg,
}

impl DrawerSize {
    /// Width in logical px for `Left` / `Right` drawers.
    pub const fn side_width(self) -> f32 {
        match self {
            DrawerSize::Sm => 320.0,
            DrawerSize::Md => 400.0,
            DrawerSize::Lg => 560.0,
        }
    }

    /// Height in logical px for `Bottom` drawers.
    pub const fn bottom_height(self) -> f32 {
        match self {
            DrawerSize::Sm => 280.0,
            DrawerSize::Md => 400.0,
            DrawerSize::Lg => 560.0,
        }
    }

    /// Max width in logical px for `Bottom` drawers (`--mk-drawer-size-bottom`).
    pub const fn bottom_width(self) -> f32 {
        match self {
            DrawerSize::Sm => 480.0,
            DrawerSize::Md => 640.0,
            DrawerSize::Lg => 800.0,
        }
    }
}

type CloseFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

const OPEN_DURATION: Duration = Duration::from_millis(560);
const SIDE_CLOSE_DURATION: Duration = Duration::from_millis(448);
const BOTTOM_CLOSE_DURATION: Duration = Duration::from_millis(560);
const SIDE_CLOSE_EASE: Ease = Ease::Cubic(CubicBezier::new(0.55, 0.055, 0.675, 0.19));
const MAX_FOCUS_STEPS: usize = 512;

/// An edge-docked sheet overlay (`Left`, `Right`, or `Bottom`) with `SHEET` / `CLOSE` slide
/// motion, backdrop scrim, and trapped focus.
#[derive(IntoElement)]
pub struct Drawer {
    id: SharedString,
    theme: Theme,
    open: bool,
    side: DrawerSide,
    size: DrawerSize,
    width: Option<f32>,
    inset: f32,
    title: Option<SharedString>,
    description: Option<SharedString>,
    dividers: bool,
    closable: bool,
    close_on_backdrop: bool,
    close_on_esc: bool,
    footer: Option<AnyElement>,
    on_close: Option<CloseFn>,
    children: Vec<AnyElement>,
}

impl Drawer {
    /// Creates a closed drawer with `id` and `theme`.
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            open: false,
            side: DrawerSide::default(),
            size: DrawerSize::default(),
            width: None,
            inset: 8.0,
            title: None,
            description: None,
            dividers: false,
            closable: true,
            close_on_backdrop: true,
            close_on_esc: true,
            footer: None,
            on_close: None,
            children: Vec::new(),
        }
    }

    /// Whether the drawer is open. Flipping to `false` plays the exit slide before unmounting.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Edge to slide in from (`Left`, `Right`, or `Bottom`).
    pub fn side(mut self, side: DrawerSide) -> Self {
        self.side = side;
        self
    }

    /// Preset extent (`Sm`, `Md`, `Lg`), clamped to the viewport.
    pub fn size(mut self, size: DrawerSize) -> Self {
        self.size = size;
        self
    }

    /// Custom extent in logical px (width for `Left`/`Right`, height for `Bottom`).
    pub fn width(mut self, extent: f32) -> Self {
        self.width = Some(extent);
        self
    }

    /// Margin from viewport edges in logical px (default `8.0`; `0.0` on narrow windows `< 680 px`).
    pub fn inset(mut self, inset: f32) -> Self {
        self.inset = inset;
        self
    }

    /// Optional header title (`HEADLINE_SMALL`, 24 px).
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Optional muted description below the title (`BODY_MEDIUM`, 14 px).
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Draws 1 px `outline_soft` hairlines under the header and above the footer (default `false`).
    pub fn dividers(mut self, dividers: bool) -> Self {
        self.dividers = dividers;
        self
    }

    /// Shows the circular close button (`Icon::Close`) in the header (default `true`).
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// Clicking the dimmed scrim invokes `on_close` (default `true`).
    pub fn close_on_backdrop(mut self, close: bool) -> Self {
        self.close_on_backdrop = close;
        self
    }

    /// Pressing `Esc` anywhere in the window invokes `on_close` while open (default `true`).
    pub fn close_on_esc(mut self, close: bool) -> Self {
        self.close_on_esc = close;
        self
    }

    /// Footer element pinned to the bottom of the drawer.
    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }

    /// Callback invoked when the user requests to close the drawer (Esc, backdrop, or close button).
    pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }
}

impl ParentElement for Drawer {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

struct DrawerState {
    tween: Tween<f32>,
    backdrop: Tween<f32>,
    was_open: bool,
    closing: bool,
    focus: FocusHandle,
    prev_focus: Option<FocusHandle>,
    scroll: ScrollHandle,
    open_flag: Rc<Cell<bool>>,
    last_tab_forward: Rc<Cell<bool>>,
    _focus_out: Option<Subscription>,
}

impl DrawerState {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let open_flag = Rc::new(Cell::new(false));
        let last_tab_forward = Rc::new(Cell::new(true));

        let open_ref = open_flag.clone();
        let dir_ref = last_tab_forward.clone();
        let trap_handle = focus.clone();
        let focus_out = window.on_focus_out(&focus, cx, move |_, window, cx| {
            if open_ref.get()
                && window.focused(cx).is_some()
                && !trap_handle.contains_focused(window, cx)
            {
                trap_focus(&trap_handle, dir_ref.get(), window, cx);
            }
        });

        Self {
            tween: Tween::new(0.0),
            backdrop: Tween::new(0.0),
            was_open: false,
            closing: false,
            focus,
            prev_focus: None,
            scroll: ScrollHandle::new(),
            open_flag,
            last_tab_forward,
            _focus_out: Some(focus_out),
        }
    }

    fn sync(
        &mut self,
        open: bool,
        side: DrawerSide,
        at: std::time::Instant,
        window: &mut Window,
        cx: &mut App,
    ) -> (f32, f32) {
        self.open_flag.set(open);
        if open && !self.was_open {
            self.closing = false;
            let current = window.focused(cx);
            if current.as_ref() != Some(&self.focus) && !self.focus.contains_focused(window, cx) {
                self.prev_focus = current;
            }
            window.focus(&self.focus);
            self.tween
                .to_at(1.0, OPEN_DURATION, motion::ease::SHEET, at);
            self.backdrop
                .to_at(1.0, OPEN_DURATION, motion::ease::SIGNATURE, at);
        } else if !open && self.was_open {
            self.closing = true;
            if let Some(prev) = self.prev_focus.take() {
                window.focus(&prev);
            } else if self.focus.contains_focused(window, cx) {
                window.blur();
            }
            let (close_dur, close_ease) = match side {
                DrawerSide::Left | DrawerSide::Right => (SIDE_CLOSE_DURATION, SIDE_CLOSE_EASE),
                DrawerSide::Bottom => (BOTTOM_CLOSE_DURATION, motion::ease::SHEET),
            };
            self.tween.to_at(0.0, close_dur, close_ease, at);
            self.backdrop.to_at(0.0, close_dur, SIDE_CLOSE_EASE, at);
        }
        if !open && !self.tween.is_running_at(at) && !self.backdrop.is_running_at(at) {
            self.closing = false;
        }
        self.was_open = open;
        (self.tween.tick(window), self.backdrop.tick(window))
    }
}

struct EscWatch {
    on_close: Rc<RefCell<Option<CloseFn>>>,
    last_tab_forward: Rc<Cell<bool>>,
    _sub: Subscription,
}

impl EscWatch {
    fn new(cx: &mut Context<Self>) -> Self {
        let on_close: Rc<RefCell<Option<CloseFn>>> = Rc::new(RefCell::new(None));
        let last_tab_forward = Rc::new(Cell::new(true));
        let close_ref = on_close.clone();
        let dir_ref = last_tab_forward.clone();
        let sub = cx.intercept_keystrokes(move |ev, window, cx| {
            let k = &ev.keystroke;
            if k.key == "tab" && !(k.modifiers.control || k.modifiers.alt || k.modifiers.platform) {
                dir_ref.set(!k.modifiers.shift);
            }
            if k.key == "escape" && k.modifiers == Modifiers::default() {
                let f = close_ref.borrow().clone();
                if let Some(f) = f {
                    f(window, cx);
                    cx.stop_propagation();
                }
            }
        });
        Self {
            on_close,
            last_tab_forward,
            _sub: sub,
        }
    }
}

fn trap_focus(drawer_focus: &FocusHandle, forward: bool, window: &mut Window, cx: &mut App) {
    let start = window.focused(cx);
    for _ in 0..MAX_FOCUS_STEPS {
        if forward {
            window.focus_next();
        } else {
            window.focus_prev();
        }
        if drawer_focus.contains_focused(window, cx) {
            return;
        }
        if window.focused(cx) == start {
            break;
        }
    }
    window.focus(drawer_focus);
}

impl RenderOnce for Drawer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let state_id = ElementId::Name(SharedString::from(format!("{}-drawer-state", self.id)));
        let state_entity = window.use_keyed_state(state_id, cx, DrawerState::new);

        let at = motion::now();
        let side = self.side;
        let (
            progress_raw,
            backdrop_raw,
            running,
            backdrop_running,
            drawer_focus,
            scroll_handle,
            last_tab_forward,
        ) = state_entity.update(cx, |s, cx| {
            let (val, veil) = s.sync(self.open, side, at, window, cx);
            (
                val,
                veil,
                s.tween.is_running_at(at),
                s.backdrop.is_running_at(at),
                s.focus.clone(),
                s.scroll.clone(),
                s.last_tab_forward.clone(),
            )
        });

        let visible =
            self.open || running || backdrop_running || progress_raw > 0.0 || backdrop_raw > 0.0;
        #[cfg(test)]
        crate::render_log::note(&self.id, visible);
        if !visible {
            return div().into_any_element();
        }

        if self.open {
            let watch = window.use_keyed_state(
                SharedString::from(format!("{}-esc", self.id)),
                cx,
                |_, cx| EscWatch::new(cx),
            );
            let esc_cb = if self.close_on_esc {
                self.on_close.clone()
            } else {
                None
            };
            watch.update(cx, |w, _| {
                *w.on_close.borrow_mut() = esc_cb;
                last_tab_forward.set(w.last_tab_forward.get());
                w.last_tab_forward = last_tab_forward.clone();
            });
        }

        let c = self.theme.colors;
        let ty = self.theme.typography;
        let vp = window.viewport_size();
        let vp_w = f32::from(vp.width);
        let vp_h = f32::from(vp.height);
        let narrow = vp_w < tokens::space::BREAKPOINT;
        let inset = if narrow { 0.0 } else { self.inset.max(0.0) };
        let progress = progress_raw.clamp(0.0, 1.0);
        let backdrop_progress = backdrop_raw.clamp(0.0, 1.0);
        let mut shadows = elevation::shadow(&self.theme);
        if progress < 1.0 {
            for s in &mut shadows {
                s.color.a *= progress;
            }
        }

        let (panel_x, panel_y, panel_w, panel_h, (r_tl, r_tr, r_br, r_bl)) = match self.side {
            DrawerSide::Left => {
                let w = self
                    .width
                    .unwrap_or_else(|| self.size.side_width())
                    .min((vp_w - 2.0 * inset).max(0.0));
                let h = (vp_h - 2.0 * inset).max(0.0);
                let x_closed = -(w * 1.04) - inset;
                let x = x_closed + (inset - x_closed) * progress;
                let inner_r = Radius::LG;
                let outer_r = if inset == 0.0 { 0.0 } else { Radius::LG };
                (x, inset, w, h, (outer_r, inner_r, inner_r, outer_r))
            }
            DrawerSide::Right => {
                let w = self
                    .width
                    .unwrap_or_else(|| self.size.side_width())
                    .min((vp_w - 2.0 * inset).max(0.0));
                let h = (vp_h - 2.0 * inset).max(0.0);
                let x_closed = vp_w + (w * 0.04);
                let x_open = vp_w - inset - w;
                let x = x_closed + (x_open - x_closed) * progress;
                let inner_r = Radius::LG;
                let outer_r = if inset == 0.0 { 0.0 } else { Radius::LG };
                (x, inset, w, h, (inner_r, outer_r, outer_r, inner_r))
            }
            DrawerSide::Bottom => {
                let h = self
                    .width
                    .unwrap_or_else(|| self.size.bottom_height())
                    .min((vp_h - inset).max(0.0));
                let avail_w = if narrow { vp_w } else { vp_w - 2.0 * inset };
                let w = avail_w.clamp(0.0, self.size.bottom_width());
                let x = ((vp_w - w) * 0.5).max(0.0);
                let y = (vp_h - h) + h * (1.0 - progress);
                (x, y, w, h, (Radius::LG, Radius::LG, 0.0, 0.0))
            }
        };

        let has_header = self.title.is_some() || self.description.is_some() || self.closable;
        let has_footer = self.footer.is_some();

        let header = has_header.then(|| {
            let title_style = tokens::type_scale::HEADLINE_SMALL;
            let desc_style = tokens::type_scale::BODY_MEDIUM;
            let text_col = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .when_some(self.title, |d, title| {
                    d.child(
                        div()
                            .font_family(ty.ui_family)
                            .text_size(px(title_style.size))
                            .line_height(relative(title_style.relative_line_height()))
                            .font_weight(title_style.font_weight())
                            .text_color(c.text)
                            .child(title),
                    )
                })
                .when_some(self.description, |d, desc| {
                    d.child(
                        div()
                            .font_family(ty.ui_family)
                            .text_size(px(desc_style.size))
                            .line_height(relative(desc_style.relative_line_height()))
                            .font_weight(desc_style.font_weight())
                            .text_color(c.muted)
                            .child(desc),
                    )
                });

            let close_btn = self.closable.then(|| {
                let on_close = self.on_close.clone();
                let open_now = self.open;
                IconButton::new(format!("{}-close", self.id), &self.theme, Icon::Close)
                    .size(36.0)
                    .focusable(open_now)
                    .disabled(!open_now)
                    .on_click(move |_, window, cx| {
                        if open_now && let Some(f) = &on_close {
                            f(window, cx);
                        }
                    })
            });

            div()
                .flex_none()
                .flex()
                .flex_row()
                .items_start()
                .justify_between()
                .gap(px(16.0))
                .pt(px(24.0))
                .px(px(24.0))
                .pb(px(12.0))
                .when(self.dividers, |d| {
                    d.border_b_1().border_color(c.outline_soft)
                })
                .child(text_col)
                .when_some(close_btn, |d, btn| d.child(div().flex_none().child(btn)))
        });

        let body_top = if has_header {
            if self.dividers { 12.0 } else { 4.0 }
        } else {
            24.0
        };
        let body_bottom = if has_footer {
            if self.dividers { 12.0 } else { 8.0 }
        } else {
            24.0
        };
        let body_style = tokens::type_scale::BODY_MEDIUM;
        let body = div()
            .id(SharedString::from(format!("{}-body", self.id)))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&scroll_handle)
            .pt(px(body_top))
            .px(px(24.0))
            .pb(px(body_bottom))
            .font_family(ty.ui_family)
            .text_size(px(body_style.size))
            .line_height(relative(body_style.relative_line_height()))
            .text_color(c.text)
            .flex()
            .flex_col()
            .children(self.children);

        let footer = self.footer.map(|f| {
            div()
                .flex_none()
                .mt_auto()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .pt(px(12.0))
                .px(px(24.0))
                .pb(px(24.0))
                .when(self.dividers, |d| {
                    d.border_t_1().border_color(c.outline_soft)
                })
                .child(f)
        });

        let open_now = self.open;
        let focus_next = drawer_focus.clone();
        let focus_prev = drawer_focus.clone();
        let on_cancel = self.on_close.clone();
        let panel_id = self.id.clone();

        let panel = div()
            .id(ElementId::Name(panel_id.clone()))
            .debug_selector(move || panel_id.to_string())
            .key_context(CONTEXT)
            .track_focus(&drawer_focus)
            .capture_action(move |_: &FocusNext, window, cx| {
                trap_focus(&focus_next, true, window, cx);
                cx.stop_propagation();
            })
            .capture_action(move |_: &FocusPrev, window, cx| {
                trap_focus(&focus_prev, false, window, cx);
                cx.stop_propagation();
            })
            .on_action(move |_: &Cancel, window, cx| {
                if open_now && let Some(f) = &on_cancel {
                    f(window, cx);
                }
            })
            .when(self.open, |d| {
                d.occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            })
            .absolute()
            .left(px(panel_x.round()))
            .top(px(panel_y.round()))
            .w(px(panel_w))
            .h(px(panel_h))
            .rounded_tl(px(r_tl))
            .rounded_tr(px(r_tr))
            .rounded_br(px(r_br))
            .rounded_bl(px(r_bl))
            .bg(c.surface_2)
            .border_1()
            .border_color(c.outline_soft)
            .shadow(shadows)
            .overflow_hidden()
            .flex()
            .flex_col()
            .children(header)
            .child(body)
            .children(footer);

        let backdrop_id = SharedString::from(format!("{}-backdrop", self.id));
        let backdrop_sel = backdrop_id.clone();
        let backdrop = div()
            .id(ElementId::Name(backdrop_id))
            .debug_selector(move || backdrop_sel.to_string())
            .absolute()
            .inset_0()
            .bg(Rgba {
                a: c.scrim.a * backdrop_progress,
                ..c.scrim
            })
            .when(self.open, |d| {
                let on_close = self.on_close.clone();
                d.occlude().when(self.close_on_backdrop, |d| {
                    d.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        if let Some(f) = &on_close {
                            f(window, cx);
                        }
                    })
                })
            });

        let overlay = div()
            .absolute()
            .top_0()
            .left_0()
            .w(vp.width)
            .h(vp.height)
            .child(backdrop)
            .child(panel);

        deferred(
            anchored()
                .position(point(px(0.0), px(0.0)))
                .anchor(Corner::TopLeft)
                .child(overlay),
        )
        .with_priority(10)
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    use gpui::{
        Context, FocusHandle, IntoElement, ParentElement, Render, TestAppContext, Window, div,
        point, px, size,
    };
    use mk_theme::Theme;

    use super::*;
    use crate::Button;
    use crate::motion::testing::{
        advance, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{self, press};

    struct DrawerHarness {
        open: bool,
        side: DrawerSide,
        size: DrawerSize,
        close_on_backdrop: bool,
        close_on_esc: bool,
        trigger_focus: FocusHandle,
        close_count: Rc<Cell<u32>>,
    }

    impl DrawerHarness {
        fn new(cx: &mut Context<Self>) -> Self {
            Self {
                open: false,
                side: DrawerSide::Right,
                size: DrawerSize::Md,
                close_on_backdrop: true,
                close_on_esc: true,
                trigger_focus: cx.focus_handle().tab_index(0).tab_stop(true),
                close_count: Rc::new(Cell::new(0)),
            }
        }
    }

    impl Render for DrawerHarness {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let this = cx.entity();
            let close_count = self.close_count.clone();

            let trigger = div()
                .id("drw-open-btn")
                .debug_selector(|| "drw-open-btn".to_string())
                .track_focus(&self.trigger_focus)
                .px(px(12.0))
                .py(px(6.0))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open = true;
                    cx.notify();
                }))
                .child("Open drawer");

            let drw = Drawer::new("drw", &t)
                .open(self.open)
                .side(self.side)
                .size(self.size)
                .close_on_backdrop(self.close_on_backdrop)
                .close_on_esc(self.close_on_esc)
                .title("Filters")
                .description("Refine your query.")
                .on_close(move |_, cx| {
                    close_count.set(close_count.get() + 1);
                    this.update(cx, |s, cx| {
                        s.open = false;
                        cx.notify();
                    });
                })
                .footer(Button::primary("drw-apply", &t, "Apply").on_click(|_, _, _| {}))
                .child(div().child("Drawer body"));

            div().size_full().p(px(20.0)).child(trigger).child(drw)
        }
    }

    #[gpui::test]
    fn drawer_left_right_bottom_open_and_close_idle(cx: &mut TestAppContext) {
        for side in [DrawerSide::Left, DrawerSide::Right, DrawerSide::Bottom] {
            let _clock = freeze_clock();
            let _motion = reduced_motion_override(false);
            let (view, vcx) = testing::open_window(cx, |_, cx| {
                let mut h = DrawerHarness::new(cx);
                h.side = side;
                h
            });
            assert_idle(vcx);
            assert!(!crate::render_log::visible("drw"));

            view.update(vcx, |h, cx| {
                h.open = true;
                cx.notify();
            });
            vcx.run_until_parked();
            let b0 = testing::bounds_of(vcx, "drw").unwrap();

            advance(Duration::from_millis(200));
            render_frame(vcx);
            let b_mid = testing::bounds_of(vcx, "drw").unwrap();
            assert_ne!(
                b_mid.origin, b0.origin,
                "drawer slides during open ({side:?})"
            );

            settle(vcx);
            assert_idle(vcx);
            let b_open = testing::bounds_of(vcx, "drw").unwrap();
            let vp = vcx.update(|w, _| w.viewport_size());
            match side {
                DrawerSide::Left => assert_eq!(f32::from(b_open.origin.x), 8.0),
                DrawerSide::Right => {
                    assert_eq!(f32::from(b_open.right()), f32::from(vp.width) - 8.0)
                }
                DrawerSide::Bottom => {
                    assert_eq!(f32::from(b_open.bottom()), f32::from(vp.height))
                }
            }

            view.update(vcx, |h, cx| {
                h.open = false;
                cx.notify();
            });
            vcx.run_until_parked();
            settle(vcx);
            assert_idle(vcx);
            assert!(!crate::render_log::visible("drw"));
        }
    }

    #[gpui::test]
    fn drawer_esc_closes_and_restores_focus(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(false);
        let (view, vcx) = testing::open_window(cx, |_, cx| DrawerHarness::new(cx));
        let trigger_focus = view.read_with(vcx, |v, _| v.trigger_focus.clone());

        vcx.update(|w, _| w.focus(&trigger_focus));
        testing::click_id(vcx, "drw-open-btn");
        assert!(!testing::is_focused(vcx, &trigger_focus));

        settle(vcx);
        assert_idle(vcx);

        press(vcx, "escape");
        vcx.run_until_parked();
        assert!(!view.read_with(vcx, |v, _| v.open));
        assert!(testing::is_focused(vcx, &trigger_focus));

        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn drawer_backdrop_click_closes_when_enabled(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(true);
        let (view, vcx) = testing::open_window(cx, |_, cx| {
            let mut h = DrawerHarness::new(cx);
            h.close_on_backdrop = false;
            h.open = true;
            h
        });
        assert_idle(vcx);

        testing::click_at(vcx, point(px(10.0), px(10.0)));
        vcx.run_until_parked();
        assert!(view.read_with(vcx, |v, _| v.open));

        view.update(vcx, |h, cx| {
            h.close_on_backdrop = true;
            cx.notify();
        });
        vcx.run_until_parked();
        testing::click_at(vcx, point(px(10.0), px(10.0)));
        vcx.run_until_parked();
        assert!(!view.read_with(vcx, |v, _| v.open));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn drawer_reduced_motion_is_instant_and_idle(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(true);
        let (view, vcx) = testing::open_window(cx, |_, cx| DrawerHarness::new(cx));
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.open = true;
            cx.notify();
        });
        vcx.run_until_parked();
        let b = testing::bounds_of(vcx, "drw").unwrap();
        assert_eq!(f32::from(b.size.width), 400.0);
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.open = false;
            cx.notify();
        });
        vcx.run_until_parked();
        assert!(!crate::render_log::visible("drw"));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn drawer_narrow_window_uses_zero_inset(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(true);
        let (_view, vcx) = testing::open_window(cx, |_, cx| {
            let mut h = DrawerHarness::new(cx);
            h.side = DrawerSide::Left;
            h.open = true;
            h
        });
        vcx.simulate_resize(size(px(500.0), px(600.0)));
        render_frame(vcx);
        let b = testing::bounds_of(vcx, "drw").unwrap();
        assert_eq!(f32::from(b.origin.x), 0.0);
        assert_eq!(f32::from(b.origin.y), 0.0);
        assert_eq!(f32::from(b.size.height), 600.0);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn drawer_offset_container_anchors_to_window_viewport(cx: &mut TestAppContext) {
        struct OffsetHarness {
            side: DrawerSide,
            size: DrawerSize,
        }

        impl Render for OffsetHarness {
            fn render(
                &mut self,
                _window: &mut Window,
                _cx: &mut Context<Self>,
            ) -> impl IntoElement {
                let t = Theme::dark();
                div().size_full().pl(px(240.0)).pt(px(160.0)).child(
                    Drawer::new("offset-drw", &t)
                        .open(true)
                        .side(self.side)
                        .size(self.size)
                        .title("Offset drawer")
                        .child("Body"),
                )
            }
        }

        for (side, drw_size) in [
            (DrawerSide::Left, DrawerSize::Md),
            (DrawerSide::Right, DrawerSize::Md),
            (DrawerSide::Bottom, DrawerSize::Sm),
            (DrawerSide::Bottom, DrawerSize::Md),
            (DrawerSide::Bottom, DrawerSize::Lg),
        ] {
            let _clock = freeze_clock();
            let _motion = reduced_motion_override(true);
            let (_view, vcx) = testing::open_window(cx, |_, _| OffsetHarness {
                side,
                size: drw_size,
            });
            vcx.simulate_resize(size(px(1024.0), px(768.0)));
            render_frame(vcx);

            let vp = vcx.update(|w, _| w.viewport_size());
            let vp_w = f32::from(vp.width);
            let vp_h = f32::from(vp.height);

            let backdrop = testing::bounds_of(vcx, "offset-drw-backdrop").unwrap();
            assert_eq!(f32::from(backdrop.origin.x), 0.0, "{side:?}");
            assert_eq!(f32::from(backdrop.origin.y), 0.0, "{side:?}");
            assert_eq!(f32::from(backdrop.size.width), vp_w, "{side:?}");
            assert_eq!(f32::from(backdrop.size.height), vp_h, "{side:?}");

            let panel = testing::bounds_of(vcx, "offset-drw").unwrap();
            let panel_w = f32::from(panel.size.width);
            let panel_h = f32::from(panel.size.height);
            match side {
                DrawerSide::Left => {
                    assert!(
                        (f32::from(panel.origin.x) - 8.0).abs() <= 0.5,
                        "Left origin.x = {} (expected 8.0)",
                        f32::from(panel.origin.x)
                    );
                    assert!((f32::from(panel.origin.y) - 8.0).abs() <= 0.5);
                }
                DrawerSide::Right => {
                    let expected_x = vp_w - 8.0 - panel_w;
                    assert!(
                        (f32::from(panel.origin.x) - expected_x).abs() <= 0.5,
                        "Right origin.x = {} (expected {expected_x})",
                        f32::from(panel.origin.x)
                    );
                    assert!((f32::from(panel.origin.y) - 8.0).abs() <= 0.5);
                }
                DrawerSide::Bottom => {
                    let expected_w = (vp_w - 16.0).clamp(0.0, drw_size.bottom_width());
                    let expected_x = ((vp_w - expected_w) * 0.5).round();
                    let expected_y = (vp_h - panel_h).round();
                    assert_eq!(panel_w, expected_w, "Bottom width for {drw_size:?}");
                    assert!(
                        (f32::from(panel.origin.x) - expected_x).abs() <= 0.5,
                        "Bottom origin.x = {} (expected {expected_x})",
                        f32::from(panel.origin.x)
                    );
                    assert!(
                        (f32::from(panel.origin.y) - expected_y).abs() <= 0.5,
                        "Bottom origin.y = {} (expected {expected_y})",
                        f32::from(panel.origin.y)
                    );
                }
            }
            assert_idle(vcx);
        }
    }

    #[gpui::test]
    fn drawer_slide_endpoints_bottom_widths_and_close_curves(cx: &mut TestAppContext) {
        assert_eq!(DrawerSize::Sm.bottom_width(), 480.0);
        assert_eq!(DrawerSize::Md.bottom_width(), 640.0);
        assert_eq!(DrawerSize::Lg.bottom_width(), 800.0);

        for (side, expected_start_x) in [
            (DrawerSide::Left, (-(400.0_f32 * 1.04) - 8.0).round()),
            (DrawerSide::Right, (1024.0_f32 + 400.0 * 0.04).round()),
        ] {
            let _clock = freeze_clock();
            let _motion = reduced_motion_override(false);
            let (view, vcx) = testing::open_window(cx, |_, cx| {
                let mut h = DrawerHarness::new(cx);
                h.side = side;
                h
            });
            vcx.simulate_resize(size(px(1024.0), px(768.0)));
            render_frame(vcx);

            view.update(vcx, |h, cx| {
                h.open = true;
                cx.notify();
            });
            vcx.run_until_parked();
            let b0 = testing::bounds_of(vcx, "drw").unwrap();
            assert_eq!(f32::from(b0.origin.x), expected_start_x, "{side:?} at t=0");

            settle(vcx);
            assert_idle(vcx);
            let b_open = testing::bounds_of(vcx, "drw").unwrap();

            // Midpoint of side close (224 ms / 448 ms): power3.in moves < 25% of total travel.
            view.update(vcx, |h, cx| {
                h.open = false;
                cx.notify();
            });
            vcx.run_until_parked();
            advance(Duration::from_millis(224));
            render_frame(vcx);
            let b_close_mid = testing::bounds_of(vcx, "drw").unwrap();
            let traveled = (f32::from(b_close_mid.origin.x) - f32::from(b_open.origin.x)).abs();
            let total = (expected_start_x - f32::from(b_open.origin.x)).abs();
            assert!(
                traveled < total * 0.25,
                "{side:?} power3.in at 50% time should travel < 25% (got {traveled}/{total})"
            );

            settle(vcx);
            assert_idle(vcx);
        }

        // Bottom close uses ease::SHEET (fast out: > 75% traveled at 50% time) and clamps width on narrow.
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(false);
        let (view, vcx) = testing::open_window(cx, |_, cx| {
            let mut h = DrawerHarness::new(cx);
            h.side = DrawerSide::Bottom;
            h.size = DrawerSize::Sm;
            h
        });
        vcx.simulate_resize(size(px(500.0), px(600.0)));
        render_frame(vcx);
        view.update(vcx, |h, cx| {
            h.open = true;
            cx.notify();
        });
        vcx.run_until_parked();
        settle(vcx);
        let b_open = testing::bounds_of(vcx, "drw").unwrap();
        assert_eq!(f32::from(b_open.size.width), 480.0);

        view.update(vcx, |h, cx| {
            h.open = false;
            cx.notify();
        });
        vcx.run_until_parked();
        advance(Duration::from_millis(280));
        render_frame(vcx);
        let b_close_mid = testing::bounds_of(vcx, "drw").unwrap();
        let traveled = f32::from(b_close_mid.origin.y) - f32::from(b_open.origin.y);
        let total = f32::from(b_open.size.height);
        assert!(
            traveled > total * 0.75,
            "Bottom SHEET close at 50% time should travel > 75% (got {traveled}/{total})"
        );
        settle(vcx);
        assert_idle(vcx);
    }
}
