//! `Dialog`: modal surface with physical-origin morph or bottom sheet animation, backdrop scrim,
//! Esc dismissal, focus restoration, and keyboard focus trapping.
//!
//! Parity notes vs web (`dialog.css` / `dialog/engine.ts`):
//! - Web uses native `<dialog>` top-layer and `backdrop-filter: blur(4px)`. GPUI has no per-element
//!   backdrop blur, so the backdrop paints `theme.colors.scrim` faded in lockstep with the surface.
//! - Surface (`dialog.css`): `surface_2`, 40 px corners (`--mk-radius-dialog`), no border,
//!   shadow `0 24 64 -16 / .35`; widths 360 / 400 (default) / 640 / 960 px.
//! - Morph: `700 ms` open (`DIALOG_OPEN_DURATION`), `500 ms` close (`DIALOG_CLOSE_DURATION`),
//!   `300 ms` opener colour handover (`SURFACE_COLOR_DURATION`). The backdrop tints in 500 ms on
//!   the signature curve and fades with the close on `cubic-bezier(.55, .055, .675, .19)`.
//! - Sheet: rises in 720 ms and drops in 720 ms on `EASE.sheet` (`TIMING.sheet`, `sheet.ts`).
//! - Web drag-to-dismiss, shared-element text flight, and floating lift are omitted here; width is
//!   clamped to `viewport.width - 32` and the body scrolls with a `ScrollHandle`.
//!
//! ```ignore
//! Dialog::new("confirm-delete", &theme)
//!     .open(self.open)
//!     .origin(self.trigger_bounds)
//!     .title("Delete project")
//!     .description("This removes local metadata only.")
//!     .on_close(cx.listener(|this, _, cx| { this.open = false; cx.notify(); }))
//!     .footer(Button::primary("ok", &theme, "Delete").on_click(...))
//!     .child("Are you sure you want to continue?")
//! ```

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, ContentMask, Context, Corner, Corners, Element, ElementId, Entity,
    FocusHandle, GlobalElementId, InspectorElementId, IntoElement, LayoutId, MouseButton,
    ParentElement, Pixels, Position, RenderOnce, ScrollHandle, SharedString, Style, Subscription,
    Window, actions, anchored, deferred, div, point, prelude::*, px, relative,
};
use mk_icons::Icon;
use mk_theme::{Radius, Rgba, Theme, tokens};

use crate::button::IconButton;
use crate::focus::{FocusNext, FocusPrev};
use crate::motion::{self, Morph, Tween};
use crate::overlay::esc_watch::watch_escape;
use crate::overlay::focus_trap::{pull_focus_back, trap_focus};
use crate::overlay::morph_surface::{
    SurfaceAlphas, SurfaceLook, content_origin, morph_radii, paint_surface,
};
use crate::overlay::shadow;

actions!(
    mk_dialog,
    [
        /// `Esc` inside an open dialog: close it (runs `on_close`).
        Cancel,
    ]
);

/// Key context of the dialog surface.
pub const CONTEXT: &str = "MkDialog";

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys([gpui::KeyBinding::new("escape", Cancel, Some(CONTEXT))]);
}

/// Preset widths for [`Dialog`] (`dialog.css` `--mk-dialog-size`). Clamped to
/// `viewport.width - 32`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DialogSize {
    /// 360 px.
    Sm,
    /// 400 px (default).
    #[default]
    Md,
    /// 640 px.
    Lg,
    /// 960 px.
    Xl,
}

impl DialogSize {
    /// Nominal width in logical px before viewport clamping.
    pub const fn width(self) -> f32 {
        match self {
            DialogSize::Sm => 360.0,
            DialogSize::Md => 400.0,
            DialogSize::Lg => 640.0,
            DialogSize::Xl => 960.0,
        }
    }

    /// Corner radius of the dialog surface: `--mk-radius-dialog` (`Radius::R2XL`, 40 px) for
    /// every size.
    pub const fn radius(self) -> f32 {
        Radius::R2XL
    }
}

/// Presentation and motion style of a [`Dialog`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DialogVariant {
    /// Centered modal that morphs out of its trigger bounds (`Morph`) and folds back into them.
    #[default]
    Morph,
    /// Bottom-docked sheet that slides up from the bottom edge with `ease::SHEET`.
    Sheet,
}

type CloseFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

const VIEWPORT_MARGIN: f32 = 32.0;
const SHEET_DEFAULT_MAX_W: f32 = 720.0;
/// Backdrop tint on open (`TIMING.dialog.backdrop`, on the signature curve).
const BACKDROP_OPEN: Duration = Duration::from_millis(500);
/// Backdrop fade on close: the close's own duration on `cubic-bezier(.55, .055, .675, .19)`
/// (`dialog/engine.ts`).
const BACKDROP_CLOSE_EASE: motion::Ease =
    motion::Ease::Cubic(motion::CubicBezier::new(0.55, 0.055, 0.675, 0.19));
/// Sheet variant: rises in 0.72 s and drops in 0.72 s on `EASE.sheet` (`TIMING.sheet`,
/// `motion/sheet.ts`).
const SHEET_OPEN: Duration = Duration::from_millis(720);
const SHEET_CLOSE: Duration = Duration::from_millis(720);

/// A modal dialog overlay with morph or sheet animation, backdrop scrim, and trapped focus.
#[derive(IntoElement)]
pub struct Dialog {
    id: SharedString,
    theme: Theme,
    open: bool,
    origin: Option<Bounds<Pixels>>,
    origin_color: Option<Rgba>,
    origin_radius: Option<f32>,
    variant: DialogVariant,
    size: DialogSize,
    size_set: bool,
    width: Option<f32>,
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

impl Dialog {
    /// Creates a closed dialog with `id` and `theme`.
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            open: false,
            origin: None,
            origin_color: None,
            origin_radius: None,
            variant: DialogVariant::default(),
            size: DialogSize::default(),
            size_set: false,
            width: None,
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

    /// Whether the dialog is open. Flipping to `false` plays the close animation before unmounting.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Physical trigger bounds in window coordinates for [`DialogVariant::Morph`].
    pub fn origin(mut self, origin: Option<Bounds<Pixels>>) -> Self {
        self.origin = origin;
        self
    }

    /// Opener fill color for [`DialogVariant::Morph`] color handover (`face_opacity`).
    pub fn origin_color(mut self, color: Option<Rgba>) -> Self {
        self.origin_color = color;
        self
    }

    /// Opener corner radius in logical px for [`DialogVariant::Morph`] radius interpolation.
    pub fn origin_radius(mut self, radius: Option<f32>) -> Self {
        self.origin_radius = radius;
        self
    }

    /// Motion and placement variant (`Morph` centered, or `Sheet` docked to bottom edge).
    pub fn variant(mut self, variant: DialogVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Preset width (`Sm` 360, `Md` 400, `Lg` 640, `Xl` 960; clamped to `viewport.width - 32`).
    pub fn size(mut self, size: DialogSize) -> Self {
        self.size = size;
        self.size_set = true;
        self
    }

    /// Explicit width in logical px (overrides [`Dialog::size`], still clamped to viewport).
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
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

    /// Footer element (typically right-aligned action buttons).
    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }

    /// Callback invoked when the user requests to close the dialog (Esc, backdrop, or close button).
    pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }
}

impl ParentElement for Dialog {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

struct DialogState {
    morph: Morph,
    sheet: Tween<f32>,
    backdrop: Tween<f32>,
    was_open: bool,
    focus: FocusHandle,
    prev_focus: Option<FocusHandle>,
    scroll: ScrollHandle,
    open_flag: Rc<Cell<bool>>,
    last_tab_forward: Rc<Cell<bool>>,
    _focus_out: Option<Subscription>,
}

impl DialogState {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let open_flag = Rc::new(Cell::new(false));
        let last_tab_forward = Rc::new(Cell::new(true));

        // A child (a field with its own Tab binding) that moves the focus out is pulled back in.
        let focus_out = pull_focus_back(
            &focus,
            open_flag.clone(),
            last_tab_forward.clone(),
            window,
            cx,
        );

        Self {
            morph: Morph::new()
                .with_durations(motion::DIALOG_OPEN_DURATION, motion::DIALOG_CLOSE_DURATION),
            sheet: Tween::new(0.0),
            backdrop: Tween::new(0.0),
            was_open: false,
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
        variant: DialogVariant,
        at: std::time::Instant,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.open_flag.set(open);
        if open && !self.was_open {
            let current = window.focused(cx);
            if current.as_ref() != Some(&self.focus) && !self.focus.contains_focused(window, cx) {
                self.prev_focus = current;
            }
            window.focus(&self.focus);
            self.backdrop
                .to_at(1.0, BACKDROP_OPEN, motion::ease::SIGNATURE, at);
            match variant {
                DialogVariant::Morph => self.morph.open_at(at),
                DialogVariant::Sheet => {
                    self.sheet.to_at(1.0, SHEET_OPEN, motion::ease::SHEET, at);
                }
            }
        } else if !open && self.was_open {
            if let Some(prev) = self.prev_focus.take() {
                window.focus(&prev);
            } else if self.focus.contains_focused(window, cx) {
                window.blur();
            }
            let close = match variant {
                DialogVariant::Morph => motion::DIALOG_CLOSE_DURATION,
                DialogVariant::Sheet => SHEET_CLOSE,
            };
            self.backdrop.to_at(0.0, close, BACKDROP_CLOSE_EASE, at);
            match variant {
                DialogVariant::Morph => self.morph.close_at(at),
                DialogVariant::Sheet => {
                    self.sheet.to_at(0.0, SHEET_CLOSE, motion::ease::SHEET, at);
                }
            }
        }
        self.was_open = open;
    }
}

#[derive(Clone, Copy)]
#[allow(clippy::large_enum_variant)]
enum SurfaceMotion {
    Morph {
        state: Morph,
        origin: Option<Bounds<Pixels>>,
        origin_color: Option<Rgba>,
        origin_radius: Option<f32>,
        final_radius: f32,
    },
    Sheet {
        state: Tween<f32>,
        final_radius: f32,
    },
}

struct DialogSurfaceElement {
    state_entity: Entity<DialogState>,
    open: bool,
    motion: SurfaceMotion,
    theme: Theme,
    child: AnyElement,
}

struct DialogSurfaceLayout {
    child_layout: LayoutId,
}

struct DialogSurfacePrepaint {
    rect: Bounds<Pixels>,
    radii: Corners<Pixels>,
    surface_alpha: f32,
    shadow_alpha: f32,
    face_color: Option<Rgba>,
    face_alpha: f32,
}

impl IntoElement for DialogSurfaceElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for DialogSurfaceElement {
    type RequestLayoutState = DialogSurfaceLayout;
    type PrepaintState = DialogSurfacePrepaint;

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
        let child_layout = self.child.request_layout(window, cx);
        let style = Style {
            position: Position::Absolute,
            ..Style::default()
        };
        let layout_id = window.request_layout(style, [child_layout], cx);
        (layout_id, DialogSurfaceLayout { child_layout })
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let child_bounds = window.layout_bounds(layout.child_layout);
        let vp = window.viewport_size();

        let (rect, radii, delta, surface_alpha, shadow_alpha, face_color, face_alpha) = match self
            .motion
        {
            SurfaceMotion::Morph {
                state,
                origin,
                origin_color,
                origin_radius,
                final_radius,
            } => {
                let final_x = ((vp.width - child_bounds.size.width) * 0.5).max(px(0.0));
                let final_y = ((vp.height - child_bounds.size.height) * 0.5).max(px(0.0));
                let final_bounds = Bounds::new(point(final_x, final_y), child_bounds.size);

                let frame = state.surface_tick(window, origin, final_bounds);
                let _ = &self.state_entity;

                let (rect, progress, face_opacity, surface_opacity) = match frame {
                    Some(f) => (f.rect, f.progress, f.face_opacity, f.surface_opacity),
                    None => (origin.unwrap_or(final_bounds), 0.0, 0.0, 0.0),
                };
                let radii = morph_radii(origin, origin_radius, final_radius, progress, rect.size);

                // `shapeOf` alignment: anchor the child's clamped opener region to `rect` so
                // corners near the trigger grow outward instead of pulling the header off-clip.
                let content_origin = content_origin(origin, final_bounds, rect, progress);
                let delta = content_origin - child_bounds.origin;
                let delta = point(delta.x.round(), delta.y.round());
                let shadow_alpha = (progress * surface_opacity).clamp(0.0, 1.0);
                let face_alpha = if origin_color.is_some() {
                    (face_opacity * surface_opacity).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (
                    rect,
                    radii,
                    delta,
                    surface_opacity,
                    shadow_alpha,
                    origin_color,
                    face_alpha,
                )
            }
            SurfaceMotion::Sheet {
                state,
                final_radius,
            } => {
                let final_x = ((vp.width - child_bounds.size.width) * 0.5).max(px(0.0));
                let final_y = (vp.height - child_bounds.size.height).max(px(0.0));
                let progress = state.tick(window).clamp(0.0, 1.0);
                let offset_y = child_bounds.size.height * (1.0 - progress);
                let rect = Bounds::new(point(final_x, final_y + offset_y), child_bounds.size);
                let radii = Corners {
                    top_left: px(final_radius),
                    top_right: px(final_radius),
                    bottom_right: px(0.0),
                    bottom_left: px(0.0),
                };
                let delta = rect.origin - child_bounds.origin;
                let delta = point(delta.x.round(), delta.y.round());
                (rect, radii, delta, 1.0, progress, None, 0.0)
            }
        };

        let prepaint_mask = if self.open { rect } else { Bounds::default() };
        window.with_content_mask(
            Some(ContentMask {
                bounds: prepaint_mask,
            }),
            |window| {
                window.with_element_offset(delta, |window| {
                    self.child.prepaint(window, cx);
                });
            },
        );

        DialogSurfacePrepaint {
            rect,
            radii,
            surface_alpha,
            shadow_alpha,
            face_color,
            face_alpha,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let c = self.theme.colors;
        let look = SurfaceLook {
            fill: c.surface_2,
            border: None,
            shadows: shadow::DIALOG.layers(1.0),
            radius: 0.0,
        };
        let child = &mut self.child;
        paint_surface(
            window,
            prepaint.rect,
            prepaint.radii,
            &look,
            SurfaceAlphas {
                surface: prepaint.surface_alpha,
                shadow: prepaint.shadow_alpha,
                face: prepaint.face_alpha,
            },
            prepaint.face_color,
            |window| child.paint(window, cx),
        );
    }
}

impl RenderOnce for Dialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let state_id = ElementId::Name(SharedString::from(format!("{}-dialog-state", self.id)));
        let state_entity = window.use_keyed_state(state_id, cx, DialogState::new);

        let at = motion::now();
        let (
            morph_state,
            sheet_state,
            backdrop_state,
            dialog_focus,
            scroll_handle,
            last_tab_forward,
        ) = state_entity.update(cx, |s, cx| {
            s.sync(self.open, self.variant, at, window, cx);
            (
                s.morph,
                s.sheet,
                s.backdrop,
                s.focus.clone(),
                s.scroll.clone(),
                s.last_tab_forward.clone(),
            )
        });

        let surface_visible = match self.variant {
            DialogVariant::Morph => morph_state.is_visible_at(at),
            DialogVariant::Sheet => {
                self.open || sheet_state.is_running_at(at) || sheet_state.value_at(at) > 0.0
            }
        };
        let visible = surface_visible || backdrop_state.is_running_at(at);

        #[cfg(test)]
        crate::render_log::note(&self.id, visible);
        if !visible {
            return div().into_any_element();
        }
        let backdrop_progress = backdrop_state.tick(window).clamp(0.0, 1.0);

        if self.open {
            let esc_cb = if self.close_on_esc {
                self.on_close.clone()
            } else {
                None
            };
            let watch = watch_escape(
                ElementId::Name(SharedString::from(format!("{}-esc", self.id))),
                esc_cb,
                window,
                cx,
            );
            // The trap follows the direction of the last Tab the watch saw.
            last_tab_forward.set(watch.read(cx).tab_forward().get());
        }

        let c = self.theme.colors;
        let ty = self.theme.typography;
        let vp = window.viewport_size();
        let vp_w = f32::from(vp.width);
        let vp_h = f32::from(vp.height);

        let content_opacity = match self.variant {
            DialogVariant::Morph => morph_state.content_opacity_at(at),
            DialogVariant::Sheet => 1.0,
        };

        let target_w = match self.variant {
            DialogVariant::Morph => {
                let nominal = self.width.unwrap_or_else(|| self.size.width());
                nominal.min((vp_w - VIEWPORT_MARGIN).max(0.0))
            }
            DialogVariant::Sheet => {
                let nominal = self.width.unwrap_or_else(|| {
                    if self.size_set {
                        self.size.width()
                    } else {
                        SHEET_DEFAULT_MAX_W
                    }
                });
                nominal.min(vp_w.max(0.0))
            }
        };
        let max_h = match self.variant {
            DialogVariant::Morph => (vp_h * 0.88).min((vp_h - VIEWPORT_MARGIN).max(0.0)),
            DialogVariant::Sheet => (vp_h - 24.0).max(0.0),
        };
        let final_radius = self.size.radius();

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
            .flex_shrink()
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
        let focus_next = dialog_focus.clone();
        let focus_prev = dialog_focus.clone();
        let on_cancel = self.on_close.clone();
        let panel_id = self.id.clone();

        let surface_content = div()
            .id(ElementId::Name(panel_id.clone()))
            .debug_selector(move || panel_id.to_string())
            .key_context(CONTEXT)
            .track_focus(&dialog_focus)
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
            .w(px(target_w))
            .max_h(px(max_h))
            .flex()
            .flex_col()
            .overflow_hidden()
            .opacity(content_opacity)
            .children(header)
            .child(body)
            .children(footer)
            .into_any_element();

        let surface_motion = match self.variant {
            DialogVariant::Morph => SurfaceMotion::Morph {
                state: morph_state,
                origin: self.origin,
                origin_color: self.origin_color,
                origin_radius: self.origin_radius,
                final_radius,
            },
            DialogVariant::Sheet => SurfaceMotion::Sheet {
                state: sheet_state,
                final_radius,
            },
        };

        let surface = DialogSurfaceElement {
            state_entity,
            open: self.open,
            motion: surface_motion,
            theme: self.theme,
            child: surface_content,
        };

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
            .child(surface);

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
        Bounds, Context, FocusHandle, IntoElement, ParentElement, Render, TestAppContext, Window,
        div, point, px, size,
    };
    use mk_theme::Theme;

    use super::*;
    use crate::Button;
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{self, press};

    struct DialogHarness {
        open: bool,
        variant: DialogVariant,
        size: DialogSize,
        origin: Option<Bounds<Pixels>>,
        origin_color: Option<Rgba>,
        origin_radius: Option<f32>,
        close_on_backdrop: bool,
        close_on_esc: bool,
        with_footer: bool,
        long_body: bool,
        trigger_focus: FocusHandle,
        trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
        close_count: Rc<Cell<u32>>,
        confirm_count: Rc<Cell<u32>>,
        outside_count: Rc<Cell<u32>>,
    }

    impl DialogHarness {
        fn new(cx: &mut Context<Self>) -> Self {
            Self {
                open: false,
                variant: DialogVariant::Morph,
                size: DialogSize::Md,
                origin: None,
                origin_color: None,
                origin_radius: None,
                close_on_backdrop: true,
                close_on_esc: true,
                with_footer: true,
                long_body: false,
                trigger_focus: cx.focus_handle().tab_index(0).tab_stop(true),
                trigger_bounds: Rc::new(Cell::new(None)),
                close_count: Rc::new(Cell::new(0)),
                confirm_count: Rc::new(Cell::new(0)),
                outside_count: Rc::new(Cell::new(0)),
            }
        }
    }

    impl Render for DialogHarness {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let this = cx.entity();
            let tb = self.trigger_bounds.clone();
            let outside_count = self.outside_count.clone();
            let confirm_count = self.confirm_count.clone();
            let close_count = self.close_count.clone();

            let trigger = div()
                .id("dlg-open-btn")
                .debug_selector(|| "dlg-open-btn".to_string())
                .track_focus(&self.trigger_focus)
                .w(px(96.0))
                .px(px(12.0))
                .py(px(6.0))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.origin = this.trigger_bounds.get();
                    this.open = true;
                    cx.notify();
                }))
                .child("Open")
                .child(
                    gpui::canvas(move |b, _, _| tb.set(Some(b)), |_, (), _, _| {})
                        .absolute()
                        .inset_0(),
                );

            let outside_btn =
                Button::tonal("outside-btn", &t, "Outside").on_click(move |_, _, _| {
                    outside_count.set(outside_count.get() + 1);
                });

            let mut dlg = Dialog::new("dlg", &t)
                .open(self.open)
                .origin(self.origin)
                .origin_color(self.origin_color)
                .origin_radius(self.origin_radius)
                .variant(self.variant)
                .size(self.size)
                .close_on_backdrop(self.close_on_backdrop)
                .close_on_esc(self.close_on_esc)
                .title("Title")
                .description("Description")
                .on_close({
                    let this = this.clone();
                    move |_, cx| {
                        close_count.set(close_count.get() + 1);
                        this.update(cx, |s, cx| {
                            s.open = false;
                            cx.notify();
                        });
                    }
                });

            if self.long_body {
                for i in 0..80 {
                    dlg = dlg.child(div().h(px(24.0)).child(format!("Line {i}")));
                }
            } else {
                dlg = dlg.child(div().child("Short content"));
            }

            if self.with_footer {
                let this_cancel = this.clone();
                let this_confirm = this;
                dlg = dlg.footer(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(8.0))
                        .child(Button::ghost("dlg-cancel", &t, "Cancel").on_click(
                            move |_, _, cx| {
                                this_cancel.update(cx, |s, cx| {
                                    s.open = false;
                                    cx.notify();
                                });
                            },
                        ))
                        .child(Button::primary("dlg-confirm", &t, "Confirm").on_click(
                            move |_, _, cx| {
                                confirm_count.set(confirm_count.get() + 1);
                                this_confirm.update(cx, |s, cx| {
                                    s.open = false;
                                    cx.notify();
                                });
                            },
                        )),
                );
            }

            div()
                .size_full()
                .p(px(20.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(trigger)
                .child(outside_btn)
                .child(dlg)
        }
    }

    #[gpui::test]
    fn dialog_morph_opens_from_origin_and_closes_idle(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(false);
        let (view, vcx) = testing::open_window(cx, |_, cx| DialogHarness::new(cx));

        // Closed at rest asks for 0 frames.
        assert_idle(vcx);
        assert!(!crate::render_log::visible("dlg"));

        // Focus trigger and click to open with measured trigger bounds.
        let trigger_focus = view.read_with(vcx, |v, _| v.trigger_focus.clone());
        vcx.update(|window, _| window.focus(&trigger_focus));
        testing::click_id(vcx, "dlg-open-btn");

        let origin = view.read_with(vcx, |v, _| v.origin).unwrap();
        let b_start = testing::bounds_of(vcx, "dlg").unwrap();
        assert!(
            (b_start.origin.x - origin.origin.x).abs() < px(2.0)
                && (b_start.origin.y - origin.origin.y).abs() < px(2.0),
            "morph aligns top-left with trigger origin via shapeOf clamping: {b_start:?} vs {origin:?}"
        );

        // Advance past 450 ms into open (700 ms total): still animating.
        crate::motion::testing::advance(Duration::from_millis(500));
        render_frame(vcx);
        let b_mid = testing::bounds_of(vcx, "dlg").unwrap();
        assert_ne!(b_mid.origin, b_start.origin);

        // Settle open: 0 frames at rest.
        settle(vcx);
        assert_idle(vcx);
        let b_open = testing::bounds_of(vcx, "dlg").unwrap();
        assert_eq!(f32::from(b_open.size.width), 400.0);

        // Close via Esc: restores focus to trigger immediately, animates back to origin over 500 ms.
        press(vcx, "escape");
        vcx.run_until_parked();
        assert!(testing::is_focused(vcx, &trigger_focus));
        crate::motion::testing::advance(Duration::from_millis(300));
        render_frame(vcx);
        assert!(
            testing::bounds_of(vcx, "dlg").is_some(),
            "still visible 300 ms into 500 ms close animation"
        );

        settle(vcx);
        assert_idle(vcx);
        assert!(!crate::render_log::visible("dlg"));
    }

    struct SelectInDialog {
        select: gpui::Entity<crate::Select>,
    }

    impl Render for SelectInDialog {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(
                Dialog::new("dlg-sel", &Theme::dark())
                    .open(true)
                    .child(self.select.clone()),
            )
        }
    }

    #[gpui::test]
    fn a_select_opens_inside_a_dialog(cx: &mut TestAppContext) {
        // Both the dialog and the select's list are deferred draws: the list is deferred while
        // the dialog's own deferred draw is being prepainted. That used to abort the app.
        let _motion = reduced_motion_override(true);
        let (view, vcx) = testing::open_window(cx, |_, cx| {
            let select =
                cx.new(|cx| {
                    crate::Select::new("fmt", Theme::dark(), cx)
                        .options((0..4).map(|i| {
                            crate::SelectOption::new(format!("f{i}"), format!("Formato {i}"))
                        }))
                        .with_value("f0")
                });
            SelectInDialog { select }
        });
        vcx.run_until_parked();
        testing::click_id(vcx, "fmt-trigger");
        let select = view.read_with(vcx, |v, _| v.select.clone());
        assert!(select.read_with(vcx, |s, _| s.is_open()));
        render_frame(vcx);
        let dialog = testing::bounds_of(vcx, "dlg-sel").expect("dialog");
        let row = testing::bounds_of(vcx, "fmt-f3").expect("the list paints above the dialog");
        assert!(dialog.intersects(&row) || row.top() >= dialog.top());
        testing::click_id(vcx, "fmt-f3");
        assert_eq!(select.read_with(vcx, |s, _| s.selected_index()), Some(3));
    }

    #[gpui::test]
    fn dialog_sheet_opens_and_closes_idle(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(false);
        let (view, vcx) = testing::open_window(cx, |_, cx| {
            let mut h = DialogHarness::new(cx);
            h.variant = DialogVariant::Sheet;
            h
        });
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.open = true;
            cx.notify();
        });
        vcx.run_until_parked();
        let b0 = testing::bounds_of(vcx, "dlg").unwrap();
        let vp_h = vcx.update(|w, _| f32::from(w.viewport_size().height));
        assert!(
            f32::from(b0.origin.y) >= vp_h - 2.0,
            "sheet starts below viewport bottom"
        );

        settle(vcx);
        assert_idle(vcx);
        let b_settled = testing::bounds_of(vcx, "dlg").unwrap();
        assert!(
            (f32::from(b_settled.bottom()) - vp_h).abs() < 2.0,
            "sheet settles docked to bottom edge"
        );

        press(vcx, "escape");
        vcx.run_until_parked();
        settle(vcx);
        assert_idle(vcx);
        assert!(!crate::render_log::visible("dlg"));
    }

    #[gpui::test]
    fn dialog_backdrop_click_closes_when_enabled(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(true);
        let (view, vcx) = testing::open_window(cx, |_, cx| {
            let mut h = DialogHarness::new(cx);
            h.close_on_backdrop = false;
            h.open = true;
            h
        });
        assert_idle(vcx);

        // Clicking outside while close_on_backdrop = false does NOT close.
        testing::click_at(vcx, point(px(5.0), px(5.0)));
        vcx.run_until_parked();
        assert!(view.read_with(vcx, |v, _| v.open));

        // Enabling close_on_backdrop closes on backdrop click.
        view.update(vcx, |h, cx| {
            h.close_on_backdrop = true;
            cx.notify();
        });
        vcx.run_until_parked();
        testing::click_at(vcx, point(px(5.0), px(5.0)));
        vcx.run_until_parked();
        assert!(!view.read_with(vcx, |v, _| v.open));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn dialog_traps_tab_and_shift_tab_inside(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(true);
        let (view, vcx) = testing::open_window(cx, |_, cx| {
            let mut h = DialogHarness::new(cx);
            h.open = true;
            h
        });
        assert_idle(vcx);

        // Tab through: Close button -> Cancel -> Confirm -> wraps back to Close -> Shift+Tab -> Confirm.
        press(vcx, "tab"); // focuses dlg-close
        press(vcx, "tab"); // focuses dlg-cancel
        press(vcx, "tab"); // focuses dlg-confirm
        press(vcx, "tab"); // wraps to dlg-close (not outside-btn!)
        press(vcx, "shift-tab"); // wraps back to dlg-confirm
        press(vcx, "enter"); // activates dlg-confirm
        vcx.run_until_parked();

        assert_eq!(view.read_with(vcx, |v, _| v.confirm_count.get()), 1);
        assert_eq!(view.read_with(vcx, |v, _| v.outside_count.get()), 0);
        assert!(!view.read_with(vcx, |v, _| v.open));
    }

    #[gpui::test]
    fn dialog_reduced_motion_is_instant_and_idle(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(true);
        let (view, vcx) = testing::open_window(cx, |_, cx| {
            let mut h = DialogHarness::new(cx);
            h.origin = Some(Bounds::new(point(px(20.), px(20.)), size(px(80.), px(32.))));
            h
        });
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.open = true;
            cx.notify();
        });
        vcx.run_until_parked();
        // Immediately settled at final width without needing settle().
        let b = testing::bounds_of(vcx, "dlg").unwrap();
        assert_eq!(f32::from(b.size.width), 400.0);
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.open = false;
            cx.notify();
        });
        vcx.run_until_parked();
        assert!(!crate::render_log::visible("dlg"));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn dialog_sizes_clamp_to_viewport_and_body_scrolls(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(true);
        let (view, vcx) = testing::open_window(cx, |_, cx| {
            let mut h = DialogHarness::new(cx);
            h.size = DialogSize::Xl;
            h.open = true;
            h
        });
        let vp = vcx.update(|w, _| w.viewport_size());
        let short_b = testing::bounds_of(vcx, "dlg").unwrap();
        assert_eq!(
            f32::from(short_b.size.width),
            960.0_f32.min(f32::from(vp.width) - 32.0)
        );
        assert!(f32::from(short_b.size.height) < f32::from(vp.height) * 0.5);

        view.update(vcx, |h, cx| {
            h.long_body = true;
            cx.notify();
        });
        vcx.run_until_parked();
        let tall_b = testing::bounds_of(vcx, "dlg").unwrap();
        let max_h = (f32::from(vp.height) * 0.88).min(f32::from(vp.height) - 32.0);
        assert!(
            f32::from(tall_b.size.height) <= max_h + 1.0,
            "tall dialog clamps to max_h"
        );
    }

    #[gpui::test]
    fn dialog_fallback_without_origin_fades_and_settles_idle(cx: &mut TestAppContext) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(false);
        let (view, vcx) = testing::open_window(cx, |_, cx| DialogHarness::new(cx));
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.origin = None;
            h.open = true;
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "fallback morph + backdrop must animate"
        );

        settle(vcx);
        assert_idle(vcx);
        let b = testing::bounds_of(vcx, "dlg").unwrap();
        assert_eq!(f32::from(b.size.width), 400.0);

        view.update(vcx, |h, cx| {
            h.open = false;
            cx.notify();
        });
        render_frame(vcx);
        settle(vcx);
        assert_idle(vcx);
        assert!(!crate::render_log::visible("dlg"));
    }

    struct NestedDialogHost {
        open: bool,
    }

    impl Render for NestedDialogHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let c = t.colors;
            let this = cx.entity();
            div().size_full().pl(px(180.0)).pt(px(140.0)).child(
                Dialog::new("nested-dlg", &t)
                    .open(self.open)
                    .origin(Some(Bounds::new(
                        point(px(200.0), px(160.0)),
                        size(px(110.0), px(36.0)),
                    )))
                    .origin_color(Some(c.accent))
                    .origin_radius(Some(18.0))
                    .title("Nested")
                    .on_close(move |_, cx| {
                        this.update(cx, |s, cx| {
                            s.open = false;
                            cx.notify();
                        });
                    })
                    .child("Anchored full-viewport backdrop"),
            )
        }
    }

    #[gpui::test]
    fn dialog_backdrop_covers_full_viewport_when_nested_in_offset_container(
        cx: &mut TestAppContext,
    ) {
        let _clock = freeze_clock();
        let _motion = reduced_motion_override(false);
        let (view, vcx) = testing::open_window(cx, |_, _| NestedDialogHost { open: true });
        settle(vcx);
        assert_idle(vcx);

        let vp = vcx.update(|w, _| w.viewport_size());
        let backdrop = testing::bounds_of(vcx, "nested-dlg-backdrop").unwrap();
        assert_eq!(backdrop.origin, point(px(0.0), px(0.0)));
        assert_eq!(backdrop.size, vp);

        view.update(vcx, |h, cx| {
            h.open = false;
            cx.notify();
        });
        render_frame(vcx);
        settle(vcx);
        assert_idle(vcx);
        assert!(!crate::render_log::visible("nested-dlg"));
    }
}
