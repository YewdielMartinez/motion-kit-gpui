//! The surface that grows out of its trigger (web `morphOpen` / `morphClose`, `motion/morph.ts`):
//! the geometry and the painting the menu, the popover, the select list and the dialog share.
//!
//! - [`content_origin`]: where the content sits while the shape travels (web `shapeOf`: the part
//!   of the content under the opener stays under it, so the corners near the trigger grow outward).
//! - [`morph_radii`]: the corner radius goes from the opener's to the surface's.
//! - [`paint_surface`]: shadow, fill, content (clipped to the shape), the opener's colour handing
//!   over (`face`) and the hairline border, each faded by its own alpha.
//! - [`AnchoredMorph`]: the anchored element (menu, popover, select): measures its content,
//!   places it next to the trigger with [`resolve_position`] (flip + clamp), morphs it with
//!   [`Morph`] and dismisses on a press outside.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, BorderStyle, Bounds, BoxShadow, ContentMask, Corners, DispatchPhase, Display,
    Edges, Element, ElementId, GlobalElementId, HitboxBehavior, InspectorElementId, IntoElement,
    LayoutId, MouseDownEvent, Pixels, Point, Position, Rgba, Size, Style, Window, point, px, quad,
    size, transparent_black,
};

use crate::motion::{self, Morph};
#[cfg(test)]
use crate::positioner::ResolvedPosition;
use crate::positioner::{Align, PositionRequest, Side, resolve_position};

/// Dismisses the overlay (a press outside).
pub(crate) type DismissFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// How a surface looks at rest.
#[derive(Clone)]
pub(crate) struct SurfaceLook {
    pub(crate) fill: Rgba,
    /// 1 px hairline, or none (the web menu and popover have none).
    pub(crate) border: Option<Rgba>,
    pub(crate) shadows: Vec<BoxShadow>,
    /// Corner radius at rest, logical px.
    pub(crate) radius: f32,
}

/// Per-layer alphas of one frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SurfaceAlphas {
    pub(crate) surface: f32,
    pub(crate) shadow: f32,
    /// Opener colour over the surface (`1` at the trigger, `0` open).
    pub(crate) face: f32,
}

/// The corner radius the surface starts from: the opener's (`origin_radius`, else a pill of the
/// opener's height capped at `final_radius`), or `final_radius` without an opener.
pub(crate) fn start_radius(
    origin: Option<Bounds<Pixels>>,
    origin_radius: Option<f32>,
    final_radius: f32,
) -> f32 {
    match origin {
        Some(o) => {
            origin_radius.unwrap_or_else(|| (f32::from(o.size.height) * 0.5).min(final_radius))
        }
        None => origin_radius.unwrap_or(final_radius),
    }
}

/// Corner radii at shape `progress`, clamped to the rect.
pub(crate) fn morph_radii(
    origin: Option<Bounds<Pixels>>,
    origin_radius: Option<f32>,
    final_radius: f32,
    progress: f32,
    rect_size: Size<Pixels>,
) -> Corners<Pixels> {
    let r = motion::lerp(
        start_radius(origin, origin_radius, final_radius),
        final_radius,
        progress,
    )
    .max(0.0);
    Corners::all(px(r)).clamp_radii_for_quad_size(rect_size)
}

/// Top-left corner of the content (laid out at its final size) inside the travelling `rect`.
/// With an opener the part of the content under the opener stays under it (web `shapeOf`);
/// without one the content stays centred on the scaling rect.
pub(crate) fn content_origin(
    origin: Option<Bounds<Pixels>>,
    final_bounds: Bounds<Pixels>,
    rect: Bounds<Pixels>,
    progress: f32,
) -> Point<Pixels> {
    match origin {
        Some(orig) => {
            let cw = orig.size.width.min(final_bounds.size.width);
            let ch = orig.size.height.min(final_bounds.size.height);
            let clamped_left = (orig.origin.x - final_bounds.origin.x)
                .clamp(px(0.0), (final_bounds.size.width - cw).max(px(0.0)));
            let clamped_top = (orig.origin.y - final_bounds.origin.y)
                .clamp(px(0.0), (final_bounds.size.height - ch).max(px(0.0)));
            let t_inv = (1.0 - progress).max(0.0);
            point(
                rect.origin.x + ((orig.size.width - cw) * 0.5 - clamped_left) * t_inv,
                rect.origin.y + ((orig.size.height - ch) * 0.5 - clamped_top) * t_inv,
            )
        }
        None => {
            let c = rect.center();
            point(
                c.x - final_bounds.size.width * 0.5,
                c.y - final_bounds.size.height * 0.5,
            )
        }
    }
}

fn faded(color: Rgba, alpha: f32) -> Rgba {
    Rgba {
        a: color.a * alpha,
        ..color
    }
}

/// Paints one frame of a surface: shadow, fill, `paint_inner` clipped to `rect`, the opener's
/// `face` colour and the border.
pub(crate) fn paint_surface(
    window: &mut Window,
    rect: Bounds<Pixels>,
    radii: Corners<Pixels>,
    look: &SurfaceLook,
    alphas: SurfaceAlphas,
    face: Option<Rgba>,
    paint_inner: impl FnOnce(&mut Window),
) {
    if rect.size.width <= px(0.0) || rect.size.height <= px(0.0) {
        return;
    }
    if alphas.shadow > 0.001 && !look.shadows.is_empty() {
        let mut shadows = look.shadows.clone();
        if alphas.shadow < 1.0 {
            for s in &mut shadows {
                s.color.a *= alphas.shadow;
            }
        }
        window.paint_shadows(rect, radii, &shadows);
    }
    if alphas.surface > 0.001 {
        window.paint_quad(gpui::fill(rect, faded(look.fill, alphas.surface)).corner_radii(radii));
    }
    window.with_content_mask(Some(ContentMask { bounds: rect }), paint_inner);
    if alphas.face > 0.001
        && let Some(fc) = face
    {
        window.paint_quad(gpui::fill(rect, faded(fc, alphas.face)).corner_radii(radii));
    }
    if alphas.surface > 0.001
        && let Some(border) = look.border
    {
        window.paint_quad(quad(
            rect,
            radii,
            transparent_black(),
            Edges::all(px(1.0)),
            faded(border, alphas.surface),
            BorderStyle::Solid,
        ));
    }
}

/// Test probe of an [`AnchoredMorph`]: the rect painted last and the resolved placement.
#[cfg(test)]
#[derive(Clone, Default)]
pub(crate) struct MorphProbe {
    pub(crate) rect: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(crate) resolved: Rc<Cell<Option<ResolvedPosition>>>,
}

/// An anchored surface that morphs out of its trigger (menu, popover, select list).
pub(crate) struct AnchoredMorph {
    pub(crate) inner: AnyElement,
    pub(crate) morph: Morph,
    pub(crate) open: bool,
    pub(crate) preferred_side: Side,
    pub(crate) align: Align,
    /// Gap between trigger and surface.
    pub(crate) offset: Pixels,
    /// Distance kept from the window edges.
    pub(crate) margin: Pixels,
    /// Explicit anchor rect (a context menu's pointer); `None` anchors to `trigger_bounds`.
    pub(crate) anchor: Option<Bounds<Pixels>>,
    pub(crate) trigger_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(crate) panel_size: Rc<Cell<Option<Size<Pixels>>>>,
    pub(crate) panel_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) resolved_side: Rc<Cell<Side>>,
    pub(crate) look: SurfaceLook,
    pub(crate) origin_radius: Option<f32>,
    pub(crate) origin_color: Option<Rgba>,
    pub(crate) on_dismiss: Option<DismissFn>,
    #[cfg(test)]
    pub(crate) probe: Option<MorphProbe>,
}

pub(crate) struct AnchoredMorphPrepaint {
    rect: Bounds<Pixels>,
    hit_bounds: Bounds<Pixels>,
    radii: Corners<Pixels>,
    alphas: SurfaceAlphas,
}

impl IntoElement for AnchoredMorph {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for AnchoredMorph {
    type RequestLayoutState = LayoutId;
    type PrepaintState = AnchoredMorphPrepaint;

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
        let rect = Bounds::new(
            point(raw_rect.origin.x.round(), raw_rect.origin.y.round()),
            size(raw_rect.size.width.round(), raw_rect.size.height.round()),
        );
        #[cfg(test)]
        if let Some(probe) = &self.probe {
            probe.rect.set(Some(rect));
            probe.resolved.set(Some(resolved));
        }

        let radii = morph_radii(
            morph_origin,
            self.origin_radius,
            self.look.radius,
            progress,
            rect.size,
        );
        let hit_bounds = rect.union(&final_bounds);
        if self.open {
            window.insert_hitbox(final_bounds, HitboxBehavior::BlockMouse);
        }

        let delta =
            content_origin(morph_origin, final_bounds, rect, progress) - inner_bounds.origin;
        let delta = point(delta.x.round(), delta.y.round());
        // While closing, an empty mask keeps the hitboxes of the shrinking content from catching
        // clicks.
        let mask = if self.open {
            final_bounds
        } else {
            Bounds::default()
        };
        window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
            window.with_element_offset(delta, |window| self.inner.prepaint(window, cx));
        });

        AnchoredMorphPrepaint {
            rect,
            hit_bounds,
            radii,
            alphas: SurfaceAlphas {
                surface: surface_opacity,
                shadow: (progress * surface_opacity).clamp(0.0, 1.0),
                face: if self.origin_color.is_some() {
                    (face_opacity * surface_opacity).clamp(0.0, 1.0)
                } else {
                    0.0
                },
            },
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
        let inner = &mut self.inner;
        paint_surface(
            window,
            prepaint.rect,
            prepaint.radii,
            &self.look,
            prepaint.alphas,
            self.origin_color,
            |window| inner.paint(window, cx),
        );

        if self.open
            && let Some(dismiss) = self.on_dismiss.clone()
        {
            let hit_bounds = prepaint.hit_bounds;
            // A press on the trigger toggles it itself; with an explicit anchor (context menu)
            // there is no trigger to spare.
            let ignore_trigger = self.anchor.is_none().then(|| self.trigger_bounds.clone());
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
