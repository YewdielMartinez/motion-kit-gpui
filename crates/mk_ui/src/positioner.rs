// Adapted from longbridge/gpui-kit crates/base/src/positioner.rs @88530860, Apache-2.0,
// (c) Longbridge. Modified: adapted to gpui 0.2.2 (`Corner`, `Bounds<Pixels>`, `Edges<Pixels>`,
// `Point<Pixels>`, `Size<Pixels>`; removed `Anchor`, `Role`, and `LayoutDirection`).
// See `docs/referencia-gpui-kit.md` §2.1.

//! `Positioner`: popup placement with automatic side flipping, alignment, and viewport clamping.
//!
//! Computes where a floating surface (`Popover`, `Select`, `Tooltip`, `Menu`) should sit next to
//! its trigger `anchor` inside the window viewport (minus client-decoration `frame_insets`,
//! optional custom `boundary`, and `margin`).

use gpui::{
    AnyElement, App, Bounds, Corner, Display, Edges, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, ParentElement, Pixels, Point, Position, Size, Style,
    Window, point, px, size,
};

type PositionCallback = Box<dyn FnMut(ResolvedPosition) + 'static>;

/// Which side of the anchor the popup prefers to open on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Side {
    Top,
    #[default]
    Bottom,
    Left,
    Right,
}

impl Side {
    /// Returns the opposite side along the same axis.
    pub const fn opposite(self) -> Self {
        match self {
            Side::Top => Side::Bottom,
            Side::Bottom => Side::Top,
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }

    /// Returns `true` for [`Side::Top`] and [`Side::Bottom`].
    pub const fn is_vertical(self) -> bool {
        matches!(self, Side::Top | Side::Bottom)
    }
}

/// Alignment of the popup along the anchor's cross axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

/// Inputs to [`resolve_position`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionRequest {
    /// Anchor bounds in window coordinates.
    pub anchor: Bounds<Pixels>,
    /// Measured size of the popup.
    pub popup_size: Size<Pixels>,
    /// Available viewport bounds (usually `Bounds { origin: Point::default(), size: viewport_size }`).
    pub viewport: Bounds<Pixels>,
    /// Preferred side relative to `anchor`.
    pub preferred_side: Side,
    /// Cross-axis alignment along `anchor`.
    pub align: Align,
    /// Gap between `anchor` and the popup along the primary axis.
    pub offset: Pixels,
    /// Minimum clearance from the edges of the effective viewport.
    pub margin: Pixels,
    /// Whether to flip to the opposite side when the preferred side overflows.
    pub flip: bool,
    /// Whether to clamp the final origin inside the effective viewport.
    pub clamp: bool,
    /// Client-side window decoration shadow insets to exclude from the usable viewport.
    pub frame_insets: Edges<Pixels>,
    /// Optional inner boundary to intersect with the viewport.
    pub boundary: Option<Bounds<Pixels>>,
}

impl PositionRequest {
    /// Creates a request with `Bottom` / `Start`, zero offset/margin, and both `flip` and `clamp` enabled.
    pub fn new(anchor: Bounds<Pixels>, popup_size: Size<Pixels>, viewport: Bounds<Pixels>) -> Self {
        Self {
            anchor,
            popup_size,
            viewport,
            preferred_side: Side::Bottom,
            align: Align::Start,
            offset: px(0.0),
            margin: px(0.0),
            flip: true,
            clamp: true,
            frame_insets: Edges::default(),
            boundary: None,
        }
    }

    pub fn preferred_side(mut self, side: Side) -> Self {
        self.preferred_side = side;
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    pub fn offset(mut self, offset: Pixels) -> Self {
        self.offset = offset;
        self
    }

    pub fn margin(mut self, margin: Pixels) -> Self {
        self.margin = margin;
        self
    }

    pub fn flip(mut self, flip: bool) -> Self {
        self.flip = flip;
        self
    }

    pub fn clamp(mut self, clamp: bool) -> Self {
        self.clamp = clamp;
        self
    }

    pub fn frame_insets(mut self, insets: Edges<Pixels>) -> Self {
        self.frame_insets = insets;
        self
    }

    pub fn boundary(mut self, boundary: Bounds<Pixels>) -> Self {
        self.boundary = Some(boundary);
        self
    }
}

/// Output of [`resolve_position`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResolvedPosition {
    /// Top-left origin of the popup in window coordinates.
    pub origin: Point<Pixels>,
    /// Final side chosen (may differ from `preferred_side` if `flipped`).
    pub side: Side,
    /// `true` when the popup flipped to the opposite side.
    pub flipped: bool,
    /// `true` when clamping adjusted `origin` to keep the popup inside the effective viewport.
    pub clamped: bool,
    /// Maximum space available on `side` inside the effective viewport.
    pub available_size: Size<Pixels>,
}

impl ResolvedPosition {
    /// Returns the resolved popup bounds for `popup_size`.
    pub fn bounds(self, popup_size: Size<Pixels>) -> Bounds<Pixels> {
        Bounds::new(self.origin, popup_size)
    }

    /// Corner of the popup that faces the anchor for [`side`](Self::side).
    pub fn corner(self) -> Corner {
        match self.side {
            Side::Bottom => Corner::TopLeft,
            Side::Top => Corner::BottomLeft,
            Side::Right => Corner::TopLeft,
            Side::Left => Corner::TopRight,
        }
    }
}

/// Computes the usable bounds inside `viewport` after subtracting `frame_insets`, intersecting
/// with `boundary` (if any), and applying `margin`.
pub fn effective_viewport(
    viewport: Bounds<Pixels>,
    frame_insets: Edges<Pixels>,
    boundary: Option<Bounds<Pixels>>,
    margin: Pixels,
) -> Bounds<Pixels> {
    let mut left = viewport.left() + frame_insets.left;
    let mut top = viewport.top() + frame_insets.top;
    let mut right = viewport.right() - frame_insets.right;
    let mut bottom = viewport.bottom() - frame_insets.bottom;

    if let Some(b) = boundary {
        left = left.max(b.left());
        top = top.max(b.top());
        right = right.min(b.right());
        bottom = bottom.min(b.bottom());
    }

    left += margin;
    top += margin;
    right -= margin;
    bottom -= margin;

    if right < left {
        let mid = (left + right) * 0.5;
        left = mid;
        right = mid;
    }
    if bottom < top {
        let mid = (top + bottom) * 0.5;
        top = mid;
        bottom = mid;
    }

    Bounds::new(
        point(left, top),
        size((right - left).max(px(0.0)), (bottom - top).max(px(0.0))),
    )
}

fn space_on_side(
    anchor: Bounds<Pixels>,
    bounds: Bounds<Pixels>,
    side: Side,
    offset: Pixels,
) -> Pixels {
    match side {
        Side::Top => anchor.top() - bounds.top() - offset,
        Side::Bottom => bounds.bottom() - anchor.bottom() - offset,
        Side::Left => anchor.left() - bounds.left() - offset,
        Side::Right => bounds.right() - anchor.right() - offset,
    }
}

fn fits_on_side(popup_size: Size<Pixels>, side: Side, space: Pixels) -> bool {
    let needed = if side.is_vertical() {
        popup_size.height
    } else {
        popup_size.width
    };
    space >= needed
}

/// Chooses the final side and whether a flip occurred.
///
/// If `flip` is `true` and `preferred` does not fit inside `bounds`, tries `preferred.opposite()`.
/// When neither fits, chooses whichever of the two has strictly more available space (keeping
/// `preferred` on a tie).
pub fn resolve_side(
    anchor: Bounds<Pixels>,
    popup_size: Size<Pixels>,
    bounds: Bounds<Pixels>,
    preferred: Side,
    offset: Pixels,
    flip: bool,
) -> (Side, bool) {
    if !flip {
        return (preferred, false);
    }

    let pref_space = space_on_side(anchor, bounds, preferred, offset);
    if fits_on_side(popup_size, preferred, pref_space) {
        return (preferred, false);
    }

    let opp = preferred.opposite();
    let opp_space = space_on_side(anchor, bounds, opp, offset);
    if fits_on_side(popup_size, opp, opp_space) || opp_space > pref_space {
        (opp, true)
    } else {
        (preferred, false)
    }
}

/// Unclamped popup origin for `side`, `align`, and `offset` relative to `anchor`.
pub fn side_origin(
    anchor: Bounds<Pixels>,
    popup_size: Size<Pixels>,
    side: Side,
    align: Align,
    offset: Pixels,
) -> Point<Pixels> {
    let x = match side {
        Side::Left => anchor.left() - offset - popup_size.width,
        Side::Right => anchor.right() + offset,
        Side::Top | Side::Bottom => match align {
            Align::Start => anchor.left(),
            Align::Center => anchor.left() + (anchor.size.width - popup_size.width) * 0.5,
            Align::End => anchor.right() - popup_size.width,
        },
    };
    let y = match side {
        Side::Top => anchor.top() - offset - popup_size.height,
        Side::Bottom => anchor.bottom() + offset,
        Side::Left | Side::Right => match align {
            Align::Start => anchor.top(),
            Align::Center => anchor.top() + (anchor.size.height - popup_size.height) * 0.5,
            Align::End => anchor.bottom() - popup_size.height,
        },
    };
    point(x, y)
}

/// Clamps `origin` so a popup of `popup_size` stays within `bounds`. If the popup is larger than
/// `bounds` on an axis, it aligns to `bounds.left()` / `bounds.top()`.
pub fn clamp_to_bounds(
    origin: Point<Pixels>,
    popup_size: Size<Pixels>,
    bounds: Bounds<Pixels>,
) -> (Point<Pixels>, bool) {
    let x = if popup_size.width <= bounds.size.width {
        origin
            .x
            .clamp(bounds.left(), bounds.right() - popup_size.width)
    } else {
        bounds.left()
    };
    let y = if popup_size.height <= bounds.size.height {
        origin
            .y
            .clamp(bounds.top(), bounds.bottom() - popup_size.height)
    } else {
        bounds.top()
    };
    let clamped = x != origin.x || y != origin.y;
    (point(x, y), clamped)
}

/// Resolves the final position, side, flip/clamp flags, and available space for `req`.
pub fn resolve_position(req: &PositionRequest) -> ResolvedPosition {
    let bounds = effective_viewport(req.viewport, req.frame_insets, req.boundary, req.margin);
    let (side, flipped) = resolve_side(
        req.anchor,
        req.popup_size,
        bounds,
        req.preferred_side,
        req.offset,
        req.flip,
    );
    let raw = side_origin(req.anchor, req.popup_size, side, req.align, req.offset);
    let (origin, clamped) = if req.clamp {
        clamp_to_bounds(raw, req.popup_size, bounds)
    } else {
        (raw, false)
    };
    let side_space = space_on_side(req.anchor, bounds, side, req.offset).max(px(0.0));
    let available_size = if side.is_vertical() {
        size(bounds.size.width, side_space.min(bounds.size.height))
    } else {
        size(side_space.min(bounds.size.width), bounds.size.height)
    };

    ResolvedPosition {
        origin,
        side,
        flipped,
        clamped,
        available_size,
    }
}

/// GPUI element that positions its children relative to `anchor` using [`resolve_position`].
///
/// Measures the laid-out children during `prepaint`, resolves placement against
/// `window.viewport_size()` and `window.client_inset()`, optionally notifies `on_position`, and
/// shifts children via `Position::Absolute` + `window.with_element_offset`.
pub struct Positioned {
    anchor: Bounds<Pixels>,
    preferred_side: Side,
    align: Align,
    offset: Pixels,
    margin: Pixels,
    flip: bool,
    clamp: bool,
    boundary: Option<Bounds<Pixels>>,
    on_position: Option<PositionCallback>,
    children: Vec<AnyElement>,
}

impl Positioned {
    /// Creates a positioned container anchored to `anchor` (window coordinates).
    pub fn new(anchor: Bounds<Pixels>) -> Self {
        Self {
            anchor,
            preferred_side: Side::Bottom,
            align: Align::Start,
            offset: px(0.0),
            margin: px(0.0),
            flip: true,
            clamp: true,
            boundary: None,
            on_position: None,
            children: Vec::new(),
        }
    }

    /// Sets the preferred side relative to the anchor (default [`Side::Bottom`]).
    pub fn preferred_side(mut self, side: Side) -> Self {
        self.preferred_side = side;
        self
    }

    /// Alias for [`Positioned::preferred_side`].
    pub fn side(mut self, side: Side) -> Self {
        self.preferred_side = side;
        self
    }

    /// Cross-axis alignment along the anchor (default [`Align::Start`]).
    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    /// Distance between the anchor and the popup along the primary axis.
    pub fn offset(mut self, offset: Pixels) -> Self {
        self.offset = offset;
        self
    }

    /// Minimum margin from the effective viewport edges.
    pub fn margin(mut self, margin: Pixels) -> Self {
        self.margin = margin;
        self
    }

    /// Whether to flip to the opposite side when the preferred side overflows (default `true`).
    pub fn flip(mut self, flip: bool) -> Self {
        self.flip = flip;
        self
    }

    /// Whether to clamp the final position inside the effective viewport (default `true`).
    pub fn clamp(mut self, clamp: bool) -> Self {
        self.clamp = clamp;
        self
    }

    /// Custom clipping boundary in window coordinates.
    pub fn boundary(mut self, boundary: Bounds<Pixels>) -> Self {
        self.boundary = Some(boundary);
        self
    }

    /// Invoked during prepaint with the resolved placement.
    pub fn on_position(mut self, f: impl FnMut(ResolvedPosition) + 'static) -> Self {
        self.on_position = Some(Box::new(f));
        self
    }
}

impl ParentElement for Positioned {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

#[doc(hidden)]
pub struct PositionedState {
    child_layout_ids: Vec<LayoutId>,
}

impl Element for Positioned {
    type RequestLayoutState = PositionedState;
    type PrepaintState = ();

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
        let child_layout_ids: Vec<LayoutId> = self
            .children
            .iter_mut()
            .map(|child| child.request_layout(window, cx))
            .collect();

        let style = Style {
            position: Position::Absolute,
            display: Display::Flex,
            ..Style::default()
        };
        let layout_id = window.request_layout(style, child_layout_ids.iter().copied(), cx);
        (layout_id, PositionedState { child_layout_ids })
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if request_layout.child_layout_ids.is_empty() {
            return;
        }

        let mut child_min = point(Pixels::MAX, Pixels::MAX);
        let mut child_max = Point::default();
        for child_layout_id in &request_layout.child_layout_ids {
            let child_bounds = window.layout_bounds(*child_layout_id);
            child_min = child_min.min(&child_bounds.origin);
            child_max = child_max.max(&child_bounds.bottom_right());
        }
        let popup_size: Size<Pixels> = (child_max - child_min).into();

        let viewport = Bounds {
            origin: Point::default(),
            size: window.viewport_size(),
        };
        let client_inset = window.client_inset().unwrap_or(px(0.0));
        let mut req = PositionRequest::new(self.anchor, popup_size, viewport)
            .preferred_side(self.preferred_side)
            .align(self.align)
            .offset(self.offset)
            .margin(self.margin)
            .flip(self.flip)
            .clamp(self.clamp)
            .frame_insets(Edges::all(client_inset));
        if let Some(boundary) = self.boundary {
            req = req.boundary(boundary);
        }

        let resolved = resolve_position(&req);
        if let Some(cb) = &mut self.on_position {
            cb(resolved);
        }

        let delta = resolved.origin - bounds.origin;
        let delta = point(delta.x.round(), delta.y.round());
        window.with_element_offset(delta, |window| {
            for child in &mut self.children {
                child.prepaint(window, cx);
            }
        });
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        for child in &mut self.children {
            child.paint(window, cx);
        }
    }
}

impl IntoElement for Positioned {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext, deferred, div, prelude::*};

    use super::*;
    use crate::testing::open_window;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    fn vp(w: f32, h: f32) -> Bounds<Pixels> {
        rect(0.0, 0.0, w, h)
    }

    #[test]
    fn fits_preferred_bottom_without_flip_or_clamp() {
        let req = PositionRequest::new(
            rect(100.0, 40.0, 80.0, 32.0),
            size(px(120.0), px(90.0)),
            vp(800.0, 600.0),
        )
        .offset(px(6.0));
        let res = resolve_position(&req);
        assert_eq!(res.side, Side::Bottom);
        assert!(!res.flipped);
        assert!(!res.clamped);
        assert_eq!(res.origin, point(px(100.0), px(78.0)));
    }

    #[test]
    fn flips_bottom_to_top_when_bottom_overflows() {
        let req = PositionRequest::new(
            rect(100.0, 520.0, 80.0, 32.0),
            size(px(120.0), px(90.0)),
            vp(800.0, 600.0),
        )
        .preferred_side(Side::Bottom)
        .offset(px(6.0));
        let res = resolve_position(&req);
        assert_eq!(res.side, Side::Top);
        assert!(res.flipped);
        assert!(!res.clamped);
        assert_eq!(res.origin, point(px(100.0), px(424.0)));
    }

    #[test]
    fn flips_top_to_bottom_when_top_overflows() {
        let req = PositionRequest::new(
            rect(100.0, 20.0, 80.0, 32.0),
            size(px(120.0), px(90.0)),
            vp(800.0, 600.0),
        )
        .preferred_side(Side::Top)
        .offset(px(6.0));
        let res = resolve_position(&req);
        assert_eq!(res.side, Side::Bottom);
        assert!(res.flipped);
        assert!(!res.clamped);
        assert_eq!(res.origin, point(px(100.0), px(58.0)));
    }

    #[test]
    fn flips_left_to_right_when_left_overflows() {
        let req = PositionRequest::new(
            rect(30.0, 200.0, 40.0, 32.0),
            size(px(120.0), px(80.0)),
            vp(800.0, 600.0),
        )
        .preferred_side(Side::Left)
        .offset(px(8.0));
        let res = resolve_position(&req);
        assert_eq!(res.side, Side::Right);
        assert!(res.flipped);
        assert!(!res.clamped);
        assert_eq!(res.origin, point(px(78.0), px(200.0)));
    }

    #[test]
    fn flips_right_to_left_when_right_overflows() {
        let req = PositionRequest::new(
            rect(720.0, 200.0, 40.0, 32.0),
            size(px(120.0), px(80.0)),
            vp(800.0, 600.0),
        )
        .preferred_side(Side::Right)
        .offset(px(8.0));
        let res = resolve_position(&req);
        assert_eq!(res.side, Side::Left);
        assert!(res.flipped);
        assert!(!res.clamped);
        assert_eq!(res.origin, point(px(592.0), px(200.0)));
    }

    #[test]
    fn picks_side_with_most_space_when_neither_fits_vertical() {
        // Space above: 120, space below: 50, popup height: 150 -> picks Top.
        let req = PositionRequest::new(
            rect(100.0, 120.0, 80.0, 30.0),
            size(px(100.0), px(150.0)),
            vp(400.0, 200.0),
        )
        .preferred_side(Side::Bottom);
        let res = resolve_position(&req);
        assert_eq!(res.side, Side::Top);
        assert!(res.flipped);
        assert!(res.clamped);
        assert_eq!(res.origin.y, px(0.0));
    }

    #[test]
    fn picks_side_with_most_space_when_neither_fits_horizontal() {
        // Space left: 40, space right: 120, popup width: 150 -> picks Right.
        let req = PositionRequest::new(
            rect(40.0, 80.0, 40.0, 30.0),
            size(px(150.0), px(60.0)),
            vp(200.0, 300.0),
        )
        .preferred_side(Side::Left);
        let res = resolve_position(&req);
        assert_eq!(res.side, Side::Right);
        assert!(res.flipped);
        assert!(res.clamped);
        assert_eq!(res.origin.x, px(50.0));
    }

    #[test]
    fn keeps_preferred_side_when_neither_fits_and_spaces_tie() {
        let req = PositionRequest::new(
            rect(100.0, 85.0, 40.0, 30.0),
            size(px(100.0), px(120.0)),
            vp(400.0, 200.0),
        )
        .preferred_side(Side::Bottom);
        let res = resolve_position(&req);
        assert_eq!(res.side, Side::Bottom);
        assert!(!res.flipped);
    }

    #[test]
    fn alignment_start_center_end_for_vertical_sides() {
        let anchor = rect(200.0, 100.0, 80.0, 32.0);
        let popup = size(px(120.0), px(60.0));
        let start = side_origin(anchor, popup, Side::Bottom, Align::Start, px(4.0));
        let center = side_origin(anchor, popup, Side::Bottom, Align::Center, px(4.0));
        let end = side_origin(anchor, popup, Side::Bottom, Align::End, px(4.0));
        assert_eq!(start, point(px(200.0), px(136.0)));
        assert_eq!(center, point(px(180.0), px(136.0)));
        assert_eq!(end, point(px(160.0), px(136.0)));
    }

    #[test]
    fn alignment_start_center_end_for_horizontal_sides() {
        let anchor = rect(200.0, 100.0, 80.0, 40.0);
        let popup = size(px(100.0), px(80.0));
        let start = side_origin(anchor, popup, Side::Right, Align::Start, px(4.0));
        let center = side_origin(anchor, popup, Side::Right, Align::Center, px(4.0));
        let end = side_origin(anchor, popup, Side::Right, Align::End, px(4.0));
        assert_eq!(start, point(px(284.0), px(100.0)));
        assert_eq!(center, point(px(284.0), px(80.0)));
        assert_eq!(end, point(px(284.0), px(60.0)));
    }

    #[test]
    fn clamps_cross_axis_with_margin() {
        let req = PositionRequest::new(
            rect(750.0, 100.0, 40.0, 32.0),
            size(px(140.0), px(80.0)),
            vp(800.0, 600.0),
        )
        .preferred_side(Side::Bottom)
        .align(Align::Start)
        .margin(px(8.0));
        let res = resolve_position(&req);
        assert_eq!(res.side, Side::Bottom);
        assert!(res.clamped);
        // 800 - 8 - 140 = 652
        assert_eq!(res.origin, point(px(652.0), px(132.0)));
    }

    #[test]
    fn frame_insets_shrink_usable_viewport_and_trigger_flip() {
        // Without frame_insets, bottom has 100 px (500..600) and popup 90 px fits.
        // With 16 px bottom inset, usable bottom is 584, leaving only 84 px -> flips to Top!
        let req = PositionRequest::new(
            rect(100.0, 468.0, 80.0, 32.0),
            size(px(120.0), px(90.0)),
            vp(800.0, 600.0),
        )
        .preferred_side(Side::Bottom)
        .frame_insets(Edges::all(px(16.0)));
        let res = resolve_position(&req);
        assert_eq!(res.side, Side::Top);
        assert!(res.flipped);
        assert_eq!(res.origin, point(px(100.0), px(378.0)));
    }

    #[test]
    fn boundary_restricts_placement_inside_viewport() {
        let boundary = rect(50.0, 50.0, 300.0, 200.0);
        let req = PositionRequest::new(
            rect(280.0, 200.0, 50.0, 30.0),
            size(px(120.0), px(80.0)),
            vp(800.0, 600.0),
        )
        .preferred_side(Side::Bottom)
        .boundary(boundary)
        .margin(px(8.0));
        let res = resolve_position(&req);
        // Boundary bottom is 250 - 8 = 242, anchor bottom is 230 -> Bottom doesn't fit, flips to Top.
        // Boundary right is 350 - 8 = 342 -> x clamped to 342 - 120 = 222.
        assert_eq!(res.side, Side::Top);
        assert!(res.flipped);
        assert!(res.clamped);
        assert_eq!(res.origin, point(px(222.0), px(120.0)));
    }

    #[test]
    fn flip_false_keeps_preferred_side_even_when_overflowing() {
        let req = PositionRequest::new(
            rect(100.0, 540.0, 80.0, 32.0),
            size(px(120.0), px(90.0)),
            vp(800.0, 600.0),
        )
        .preferred_side(Side::Bottom)
        .flip(false);
        let res = resolve_position(&req);
        assert_eq!(res.side, Side::Bottom);
        assert!(!res.flipped);
        assert!(res.clamped);
        assert_eq!(res.origin.y, px(510.0));
    }

    #[test]
    fn clamp_false_allows_origin_outside_viewport() {
        let req = PositionRequest::new(
            rect(760.0, 560.0, 30.0, 30.0),
            size(px(120.0), px(80.0)),
            vp(800.0, 600.0),
        )
        .preferred_side(Side::Bottom)
        .flip(false)
        .clamp(false);
        let res = resolve_position(&req);
        assert_eq!(res.side, Side::Bottom);
        assert!(!res.flipped);
        assert!(!res.clamped);
        assert_eq!(res.origin, point(px(760.0), px(590.0)));
    }

    #[test]
    fn oversized_popup_clamps_to_bounds_origin() {
        let req = PositionRequest::new(
            rect(100.0, 100.0, 40.0, 20.0),
            size(px(500.0), px(400.0)),
            vp(300.0, 200.0),
        )
        .margin(px(10.0));
        let res = resolve_position(&req);
        assert!(res.clamped);
        assert_eq!(res.origin, point(px(10.0), px(10.0)));
    }

    #[test]
    fn resolved_bounds_and_corner_match_side() {
        let req = PositionRequest::new(
            rect(200.0, 200.0, 60.0, 30.0),
            size(px(100.0), px(50.0)),
            vp(800.0, 600.0),
        );
        let bottom = resolve_position(&req.preferred_side(Side::Bottom));
        assert_eq!(bottom.corner(), Corner::TopLeft);
        assert_eq!(
            bottom.bounds(size(px(100.0), px(50.0))),
            rect(200.0, 230.0, 100.0, 50.0)
        );
        assert_eq!(
            resolve_position(&req.preferred_side(Side::Top)).corner(),
            Corner::BottomLeft
        );
        assert_eq!(
            resolve_position(&req.preferred_side(Side::Left)).corner(),
            Corner::TopRight
        );
        assert_eq!(
            resolve_position(&req.preferred_side(Side::Right)).corner(),
            Corner::TopLeft
        );
    }

    #[test]
    fn side_helpers_opposite_and_is_vertical() {
        assert_eq!(Side::Top.opposite(), Side::Bottom);
        assert_eq!(Side::Bottom.opposite(), Side::Top);
        assert_eq!(Side::Left.opposite(), Side::Right);
        assert_eq!(Side::Right.opposite(), Side::Left);
        assert!(Side::Top.is_vertical());
        assert!(Side::Bottom.is_vertical());
        assert!(!Side::Left.is_vertical());
        assert!(!Side::Right.is_vertical());
    }

    #[gpui::test]
    fn positioned_element_measures_flips_and_reports_resolved_position(cx: &mut TestAppContext) {
        let resolved: Rc<Cell<Option<ResolvedPosition>>> = Rc::new(Cell::new(None));
        let r = resolved.clone();

        struct Host(Rc<Cell<Option<ResolvedPosition>>>);
        impl Render for Host {
            fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let vp_h = f32::from(window.viewport_size().height);
                let anchor =
                    Bounds::new(point(px(40.0), px(vp_h - 40.0)), size(px(80.0), px(28.0)));
                let cb_cell = self.0.clone();
                div().size_full().child(
                    deferred(
                        Positioned::new(anchor)
                            .preferred_side(Side::Bottom)
                            .offset(px(6.0))
                            .margin(px(8.0))
                            .on_position(move |pos| cb_cell.set(Some(pos)))
                            .child(div().w(px(120.0)).h(px(80.0))),
                    )
                    .with_priority(1),
                )
            }
        }

        let (_v, vcx) = open_window(cx, |_, _| Host(r));
        vcx.update(|window, _| window.refresh());
        vcx.run_until_parked();

        let pos = resolved.get().expect("on_position should run in prepaint");
        assert_eq!(pos.side, Side::Top);
        assert!(pos.flipped);
    }
}
