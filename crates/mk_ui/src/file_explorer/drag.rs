//! Drag and drop of [`FileExplorer`](super::FileExplorer) items (engine.ts:847-1061): a press
//! arms a drag, 6 px of travel lifts a card that follows the pointer (`quickTo`, 280 ms
//! `power3.out`) and tilts with its speed; a folder under it is the drop target; releasing flies
//! the card into the folder (or home when there is none) and moves the entries.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Instant;

use gpui::{
    AnyElement, App, Bounds, Corner, DispatchPhase, Entity, FontWeight, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, Point, SharedString, Window,
    anchored, canvas, deferred, div, point, prelude::*, px,
};
use mk_theme::motion::{ease, gsap};
use mk_theme::{Radius, Theme};

use super::anim::{
    DRAG_THRESHOLD_PX, GHOST_APPEAR_DURATION, GHOST_CANCEL_DURATION, GHOST_CANCEL_SCALE,
    GHOST_DROP_DURATION, GHOST_DROP_SCALE, GHOST_FOLLOW_DURATION, GHOST_OFFSET_X, GHOST_OFFSET_Y,
    GHOST_TILT_DURATION, drag_tilt_for_speed,
};
use super::model::{FileChange, FileEntry, can_move_to, find_entry, move_entries_to};
use super::render::item::{GlyphTransform, entry_glyph};
use super::selection::emit_selection;
use super::state::{DropPulse, ExplorerUiState};
use super::{ChangeFn, PathFn, SelectionFn};
use crate::motion::{self, Tween, elevation, progress};

/// Where a drop target lives (the web checks the content, then the tree, then the breadcrumb).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DropWhere {
    Pane,
    Tree,
    Crumbs,
}

/// A folder that can receive dragged entries, with its bounds from the last paint.
#[derive(Clone, Debug)]
pub(crate) struct DropTarget {
    pub(crate) path: SharedString,
    pub(crate) where_at: DropWhere,
    pub(crate) bounds: Bounds<Pixels>,
}

/// What the drag handlers need from the last render (they run outside of it).
#[derive(Clone, Default)]
pub(crate) struct DragContext {
    pub(crate) entries: Vec<FileEntry>,
    pub(crate) selection: Vec<SharedString>,
    pub(crate) on_change: Option<ChangeFn>,
    pub(crate) on_selection_change: Option<SelectionFn>,
    pub(crate) on_select: Option<PathFn>,
}

/// Geometry measured while painting, read by the pointer handlers and the keyboard.
#[derive(Default)]
pub(crate) struct Geometry {
    pub(crate) item_bounds: RefCell<HashMap<SharedString, Bounds<Pixels>>>,
    pub(crate) drop_targets: RefCell<Vec<DropTarget>>,
    pub(crate) pane_bounds: Cell<Option<Bounds<Pixels>>>,
    pub(crate) drag_ctx: RefCell<DragContext>,
}

/// A press armed a drag; it lifts after [`DRAG_THRESHOLD_PX`] of travel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum DragPhase {
    Armed,
    /// The card is up. `appear_at` is `None` under reduced motion (no appear animation).
    Lifted {
        appear_at: Option<Instant>,
    },
}

pub(crate) struct DragState {
    pub(crate) ids: Vec<SharedString>,
    pub(crate) first_entry: FileEntry,
    pub(crate) start_pos: Point<Pixels>,
    pub(crate) last_pos: Point<Pixels>,
    pub(crate) phase: DragPhase,
    pub(crate) origin_bounds: Option<Bounds<Pixels>>,
    pub(crate) ghost_x: Tween<f32>,
    pub(crate) ghost_y: Tween<f32>,
    pub(crate) tilt_deg: Tween<f32>,
    pub(crate) hover_target: Option<DropTarget>,
}

impl DragState {
    pub(crate) fn lifted(&self) -> bool {
        matches!(self.phase, DragPhase::Lifted { .. })
    }
}

/// The card after the release: flying into the folder (`Drop`) or back home (`Cancel`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LandKind {
    Drop,
    Cancel,
}

#[derive(Clone)]
pub(crate) struct GhostLanding {
    pub(crate) first_entry: FileEntry,
    pub(crate) count: usize,
    pub(crate) from: (f32, f32),
    pub(crate) to: (f32, f32),
    pub(crate) from_tilt: f32,
    pub(crate) started_at: Instant,
    pub(crate) kind: LandKind,
}

impl GhostLanding {
    fn new(d: DragState, to: (f32, f32), kind: LandKind, at: Instant) -> Self {
        Self {
            from: (d.ghost_x.value(), d.ghost_y.value()),
            from_tilt: d.tilt_deg.value(),
            count: d.ids.len(),
            first_entry: d.first_entry,
            to,
            started_at: at,
            kind,
        }
    }

    pub(crate) fn duration(&self) -> std::time::Duration {
        match self.kind {
            LandKind::Drop => GHOST_DROP_DURATION,
            LandKind::Cancel => GHOST_CANCEL_DURATION,
        }
    }

    /// The card flies home: to the item it was lifted from (engine.ts:972-975).
    pub(crate) fn home(d: DragState, at: Instant) -> Self {
        let to = d
            .origin_bounds
            .map_or((d.ghost_x.value(), d.ghost_y.value()), |b| {
                (f32::from(b.origin.x), f32::from(b.origin.y))
            });
        Self::new(d, to, LandKind::Cancel, at)
    }
}

/// Arms a drag on mouse down over `path` (the whole selection when `path` is in it).
pub(crate) fn arm_drag(
    st: &mut ExplorerUiState,
    path: &SharedString,
    fallback: &FileEntry,
    ev: &MouseDownEvent,
) {
    if st.drag.is_some() {
        return;
    }
    let ctx = st.geometry.drag_ctx.borrow();
    let ids = if ctx.selection.contains(path) {
        ctx.selection.clone()
    } else {
        vec![path.clone()]
    };
    let first_entry = ids
        .first()
        .and_then(|p| find_entry(&ctx.entries, p.as_ref()))
        .cloned()
        .unwrap_or_else(|| fallback.clone());
    drop(ctx);
    let origin_bounds = st.geometry.item_bounds.borrow().get(path).copied();
    st.drag = Some(DragState {
        ids,
        first_entry,
        start_pos: ev.position,
        last_pos: ev.position,
        phase: DragPhase::Armed,
        origin_bounds,
        ghost_x: Tween::new(f32::from(ev.position.x) + GHOST_OFFSET_X),
        ghost_y: Tween::new(f32::from(ev.position.y) + GHOST_OFFSET_Y),
        tilt_deg: Tween::new(0.0),
        hover_target: None,
    });
}

/// Escape during a drag: the card goes home (engine.ts:1005-1010). Returns whether a drag was
/// cancelled.
pub(crate) fn cancel_drag(st: &mut ExplorerUiState) -> bool {
    let Some(d) = st.drag.take() else {
        return false;
    };
    if !d.lifted() {
        return false;
    }
    st.ghost_land = (!motion::reduced_motion()).then(|| GhostLanding::home(d, motion::now()));
    st.note = Some(SharedString::new_static("Movimiento cancelado"));
    true
}

/// The first drop target under `pos` that can take `ids` (content, then tree, then breadcrumb).
pub(crate) fn hit_test_drop_target(
    pos: Point<Pixels>,
    ids: &[SharedString],
    entries: &[FileEntry],
    pane_bounds: Option<Bounds<Pixels>>,
    targets: &[DropTarget],
) -> Option<DropTarget> {
    for where_kind in [DropWhere::Pane, DropWhere::Tree, DropWhere::Crumbs] {
        for target in targets.iter().filter(|t| t.where_at == where_kind) {
            if !target.bounds.contains(&pos) {
                continue;
            }
            // A row scrolled out of the pane is still laid out: only its visible part counts.
            if where_kind == DropWhere::Pane && pane_bounds.is_some_and(|pb| !pb.contains(&pos)) {
                continue;
            }
            if can_move_to(entries, ids, target.path.as_ref()) {
                return Some(target.clone());
            }
        }
    }
    None
}

/// The card while it is up or landing, if any.
pub(crate) fn ghost_view(
    st: &ExplorerUiState,
    now: Instant,
    window: &Window,
    t: &Theme,
) -> Option<AnyElement> {
    if let Some(d) = &st.drag
        && let DragPhase::Lifted { appear_at } = d.phase
    {
        let x = d.ghost_x.tick(window);
        let y = d.ghost_y.tick(window);
        let tilt_deg = d.tilt_deg.tick(window);
        let p_app = appear_at.map_or(1.0, |a| progress(a, GHOST_APPEAR_DURATION, now));
        if p_app < 1.0 {
            motion::request_frame(window);
        }
        let e_app = gsap::POWER2_OUT.solve(p_app);
        return Some(render_drag_ghost(
            &d.first_entry,
            d.ids.len(),
            DragGhostPose {
                x,
                y,
                tilt_deg,
                scale: 0.85 + 0.15 * e_app,
                opacity: e_app,
            },
            t,
        ));
    }
    let g = st.ghost_land.as_ref()?;
    let raw = progress(g.started_at, g.duration(), now);
    if raw >= 1.0 {
        return None;
    }
    motion::request_frame(window);
    let (eased, end_scale) = match g.kind {
        LandKind::Drop => (gsap::POWER2_IN.solve(raw), GHOST_DROP_SCALE),
        LandKind::Cancel => (ease::SWATCH.solve(raw), GHOST_CANCEL_SCALE),
    };
    Some(render_drag_ghost(
        &g.first_entry,
        g.count,
        DragGhostPose {
            x: g.from.0 + (g.to.0 - g.from.0) * eased,
            y: g.from.1 + (g.to.1 - g.from.1) * eased,
            tilt_deg: g.from_tilt * (1.0 - eased),
            scale: 1.0 + (end_scale - 1.0) * eased,
            opacity: (1.0 - eased).clamp(0.0, 1.0),
        },
        t,
    ))
}

/// Pointer listeners for a drag in progress (window-level, capture phase), mounted only while a
/// drag is armed.
pub(crate) fn drag_listeners(ui_state: Entity<ExplorerUiState>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            let st_move = ui_state.clone();
            window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    on_drag_move(&st_move, ev, window, cx);
                }
            });
            let st_up = ui_state;
            window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && ev.button == MouseButton::Left {
                    on_drag_release(&st_up, ev, window, cx);
                }
            });
        },
    )
    .absolute()
    .size_0()
}

enum MoveOutcome {
    Idle,
    Moved,
    /// Just lifted: the dragged items become the selection (engine.ts:873).
    Lifted(Vec<SharedString>),
}

fn on_drag_move(
    st: &Entity<ExplorerUiState>,
    ev: &MouseMoveEvent,
    window: &mut Window,
    cx: &mut App,
) {
    let outcome = st.update(cx, |st, _| {
        let Some(d) = &mut st.drag else {
            return MoveOutcome::Idle;
        };
        let now = motion::now();
        let reduced = motion::reduced_motion();
        let mut outcome = MoveOutcome::Moved;
        if !d.lifted() {
            let dx = f32::from(ev.position.x - d.start_pos.x);
            let dy = f32::from(ev.position.y - d.start_pos.y);
            if dx.hypot(dy) < DRAG_THRESHOLD_PX {
                return MoveOutcome::Idle;
            }
            d.phase = DragPhase::Lifted {
                appear_at: (!reduced).then_some(now),
            };
            let ctx = st.geometry.drag_ctx.borrow();
            let first_selected = d.ids.first().is_some_and(|f| ctx.selection.contains(f));
            if !first_selected || d.ids.len() == 1 {
                outcome = MoveOutcome::Lifted(d.ids.clone());
            }
        }
        let speed_x = f32::from(ev.position.x - d.last_pos.x);
        d.last_pos = ev.position;
        let x = f32::from(ev.position.x) + GHOST_OFFSET_X;
        let y = f32::from(ev.position.y) + GHOST_OFFSET_Y;
        let tilt = drag_tilt_for_speed(speed_x);
        if reduced {
            d.ghost_x.set(x);
            d.ghost_y.set(y);
            d.tilt_deg.set(0.0);
        } else {
            d.ghost_x
                .to_at(x, GHOST_FOLLOW_DURATION, gsap::POWER3_OUT, now);
            d.ghost_y
                .to_at(y, GHOST_FOLLOW_DURATION, gsap::POWER3_OUT, now);
            d.tilt_deg
                .to_at(tilt, GHOST_TILT_DURATION, gsap::POWER2_OUT, now);
        }
        let ctx = st.geometry.drag_ctx.borrow();
        let targets = st.geometry.drop_targets.borrow();
        d.hover_target = hit_test_drop_target(
            ev.position,
            &d.ids,
            &ctx.entries,
            st.geometry.pane_bounds.get(),
            &targets,
        );
        outcome
    });
    match outcome {
        MoveOutcome::Idle => {}
        MoveOutcome::Moved => window.refresh(),
        MoveOutcome::Lifted(ids) => {
            let ctx = st.read(cx).geometry.drag_ctx.borrow().clone();
            emit_selection(ids, &ctx.on_selection_change, &ctx.on_select, window, cx);
            window.refresh();
        }
    }
}

enum DropOutcome {
    None,
    Landed,
    MoveTo {
        dest: SharedString,
        updated: Vec<FileEntry>,
        ids: Vec<SharedString>,
        ctx: DragContext,
    },
}

fn on_drag_release(
    st: &Entity<ExplorerUiState>,
    ev: &MouseUpEvent,
    window: &mut Window,
    cx: &mut App,
) {
    let outcome = st.update(cx, |st, _| {
        let Some(d) = st.drag.take() else {
            return DropOutcome::None;
        };
        if !d.lifted() {
            return DropOutcome::None;
        }
        // The click that follows the release is not a selection (engine.ts:950).
        st.suppress_next_click = true;
        let now = motion::now();
        let reduced = motion::reduced_motion();
        let ctx = st.geometry.drag_ctx.borrow().clone();
        let target = d.hover_target.clone().or_else(|| {
            let targets = st.geometry.drop_targets.borrow();
            hit_test_drop_target(
                ev.position,
                &d.ids,
                &ctx.entries,
                st.geometry.pane_bounds.get(),
                &targets,
            )
        });
        if let Some(target) = target
            && let Some(updated) = move_entries_to(&ctx.entries, &d.ids, target.path.as_ref())
        {
            st.drop_pulse = Some(DropPulse {
                path: target.path.clone(),
                where_at: target.where_at,
                started_at: now,
            });
            let ids = d.ids.clone();
            st.ghost_land = (!reduced).then(|| {
                // Into the folder's centre (the card is about 160 x 40 px).
                let c = target.bounds.center();
                let to = (f32::from(c.x) - 80.0, f32::from(c.y) - 20.0);
                GhostLanding::new(d, to, LandKind::Drop, now)
            });
            return DropOutcome::MoveTo {
                dest: target.path,
                updated,
                ids,
                ctx,
            };
        }
        st.note = Some(SharedString::new_static("Movimiento cancelado"));
        st.ghost_land = (!reduced).then(|| GhostLanding::home(d, now));
        DropOutcome::Landed
    });
    match outcome {
        DropOutcome::None => {}
        DropOutcome::Landed => window.refresh(),
        DropOutcome::MoveTo {
            dest,
            updated,
            ids,
            ctx,
        } => {
            if let Some(f) = &ctx.on_change {
                f(
                    FileChange::Move {
                        paths: ids,
                        to: dest,
                        entries: updated,
                    },
                    window,
                    cx,
                );
            }
            if let Some(f) = &ctx.on_selection_change {
                f(Vec::new(), window, cx);
            }
            window.refresh();
        }
    }
}

/// Paints the card's surface rotated by `tilt_rad` (gpui cannot rotate a div, so a tilted card is
/// a rotated path with a soft shadow and a hairline border).
fn paint_tilted_card_surface(
    bounds: Bounds<Pixels>,
    tilt_rad: f32,
    opacity: f32,
    t: &Theme,
    window: &mut Window,
) {
    let c = t.colors;
    let center = bounds.center();
    let (cx, cy) = (f32::from(center.x), f32::from(center.y));
    let hw = f32::from(bounds.size.width) * 0.5;
    let hh = f32::from(bounds.size.height) * 0.5;
    let r = Radius::SM.min(hw).min(hh);
    let (sin, cos) = tilt_rad.sin_cos();
    let rot = |lx: f32, ly: f32| -> Point<Pixels> {
        point(px(cx + lx * cos - ly * sin), px(cy + lx * sin + ly * cos))
    };
    let outline = |mut b: PathBuilder, pad: f32, dy: f32| {
        let w = (hw + pad).max(1.0);
        let h = (hh + pad).max(1.0);
        let cr = r.min(w).min(h);
        b.move_to(rot(-w + cr, -h + dy));
        b.line_to(rot(w - cr, -h + dy));
        b.curve_to(rot(w, -h + cr + dy), rot(w, -h + dy));
        b.line_to(rot(w, h - cr + dy));
        b.curve_to(rot(w - cr, h + dy), rot(w, h + dy));
        b.line_to(rot(-w + cr, h + dy));
        b.curve_to(rot(-w, h - cr + dy), rot(-w, h + dy));
        b.line_to(rot(-w, -h + cr + dy));
        b.curve_to(rot(-w + cr, -h + dy), rot(-w, -h + dy));
        b.close();
        b.build()
    };
    let with_alpha = |color: gpui::Rgba, a: f32| gpui::Rgba { a, ..color };

    let shadow_rgb = mk_theme::rgb(t.mk_roles().shadow_color);
    if (shadow_rgb.a > 0.0 || t.mode == mk_theme::Mode::Light)
        && let Ok(path) = outline(PathBuilder::fill(), 1.0, 5.0)
    {
        window.paint_path(path, with_alpha(shadow_rgb, 0.14 * opacity));
    }
    if let Ok(path) = outline(PathBuilder::fill(), 0.0, 0.0) {
        window.paint_path(path, with_alpha(c.surface_1, c.surface_1.a * opacity));
    }
    if let Ok(path) = outline(PathBuilder::stroke(px(1.0)), 0.0, 0.0) {
        window.paint_path(path, with_alpha(c.outline_soft, c.outline_soft.a * opacity));
    }
}

#[derive(Clone, Copy)]
struct DragGhostPose {
    x: f32,
    y: f32,
    tilt_deg: f32,
    scale: f32,
    opacity: f32,
}

/// Size of the card's icon (`[data-mk-fx-ghost] [data-mk-fx-icon] { 1.75rem }`, css:558).
const GHOST_ICON_SLOT: f32 = 28.0;
const GHOST_ICON_PX: f32 = 24.0;

/// The dragged card (css:534-583): surface-1, 12 px radius, soft shadow, icon + name and a count
/// badge on its corner for several items.
fn render_drag_ghost(
    entry: &FileEntry,
    count: usize,
    pose: DragGhostPose,
    t: &Theme,
) -> AnyElement {
    let DragGhostPose {
        x,
        y,
        tilt_deg,
        scale,
        opacity,
    } = pose;
    let c = t.colors;
    let label = if count <= 1 {
        entry.name.clone()
    } else {
        SharedString::from(format!("{} y {} más", entry.name, count - 1))
    };
    let tilt_rad = tilt_deg.to_radians();
    let tilted = tilt_deg.abs() >= 0.05;
    let theme = *t;

    let card = div()
        .id(SharedString::new_static("fe-ghost-card"))
        .debug_selector(|| "fe-ghost-card".to_string())
        .relative()
        .max_w(px(256.0))
        .pl(px(8.0))
        .pr(px(14.0))
        .py(px(8.0))
        .rounded(px(Radius::SM))
        .opacity(opacity)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .text_size(px(14.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c.text)
        .when(!tilted, |d| {
            d.bg(c.surface_1)
                .border_1()
                .border_color(c.outline_soft)
                .shadow(elevation::shadow(&theme))
        })
        .when(tilted, |d| {
            d.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        paint_tilted_card_surface(bounds, tilt_rad, opacity, &theme, window);
                    },
                )
                .absolute()
                .inset_0(),
            )
        })
        .child(entry_glyph(
            entry,
            GHOST_ICON_PX,
            GHOST_ICON_SLOT,
            t,
            GlyphTransform {
                scale,
                rotate_rad: tilt_rad,
                ..GlyphTransform::default()
            },
        ))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(label),
        )
        .when(count > 1, |d| {
            d.child(
                div()
                    .absolute()
                    .top(px(-8.0))
                    .right(px(-8.0))
                    .min_w(px(22.0))
                    .h(px(22.0))
                    .px(px(5.0))
                    .rounded_full()
                    .bg(c.accent)
                    .text_color(c.on_accent)
                    .text_size(px(12.0))
                    .font_weight(FontWeight::BOLD)
                    .whitespace_nowrap()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(format!("{count}")),
            )
        });

    deferred(
        anchored()
            .position(point(px(x), px(y)))
            .anchor(Corner::TopLeft)
            .child(card),
    )
    .with_priority(10)
    .into_any_element()
}
