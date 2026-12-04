//! Per-instance UI state of [`FileExplorer`](super::FileExplorer) (kept with
//! `window.use_keyed_state`): selection anchor, cut list, inline rename, running effects and the
//! drag. Each effect is one `Option` holding everything it needs, so a half-set pair (a path
//! without its start instant) cannot exist.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Instant;

use gpui::{AnyElement, Context, Entity, SharedString, Subscription, Window, prelude::*};
use mk_theme::Theme;
use mk_theme::motion::ease;

use super::anim::{
    DROP_ICON_DELAY, DROP_ICON_DURATION, ICON_FLIP_DURATION, ITEM_PRESS_DURATION, NAV_TOTAL,
    REFLOW_POP_DELAY, REFLOW_POP_DURATION, REFLOW_POP_SCALE, REFLOW_POP_STAGGER,
    RENAME_REVEAL_DURATION, VIEW_SWITCH_TOTAL, delete_shrink_at, folder_leaving_at,
};
use super::drag::{DragState, DropWhere, Geometry, GhostLanding, ghost_view};
use super::model::{
    FileChange, FileEntry, FileViewMode, dir_depth, find_entry, parent_dir_of, problem_with_name,
    rename_entry_in,
};
use super::{ChangeFn, FileExplorer, SelectionFn};
use crate::motion::{
    self, PRESS_TOTAL, REFLOW_DURATION, REFLOW_EASE, RING_PULSE_DURATION, ReflowEnter, ReflowState,
    SHAKE_DURATION, progress,
};
use crate::text_field::{TextField, TextFieldEvent};

/// What a rename commit needs, refreshed every render (the field's events arrive later).
#[derive(Clone, Default)]
pub(crate) struct RenameCommitContext {
    pub(crate) entries: Vec<FileEntry>,
    pub(crate) target_path: SharedString,
    pub(crate) parent_dir: SharedString,
    pub(crate) original_name: SharedString,
    pub(crate) on_change: Option<ChangeFn>,
    pub(crate) on_selection_change: Option<SelectionFn>,
}

/// The items of a folder as they were last drawn (the copy that slides out on navigation).
#[derive(Clone)]
pub(crate) struct FolderSnapshot {
    pub(crate) entries: Vec<FileEntry>,
    pub(crate) view_mode: FileViewMode,
    pub(crate) selection: HashSet<SharedString>,
}

#[derive(Clone)]
pub(crate) struct LeavingSnapshot {
    pub(crate) snapshot: FolderSnapshot,
    pub(crate) started_at: Instant,
    pub(crate) forward: bool,
}

/// The entering side of a folder change.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NavTransition {
    pub(crate) started_at: Instant,
    /// Deeper (or sideways) slides from the right; up slides from the left.
    pub(crate) forward: bool,
}

/// Items shrinking out; the change is reported once they are gone.
#[derive(Clone)]
pub(crate) struct DeletingState {
    pub(crate) paths: Vec<SharedString>,
    pub(crate) started_at: Instant,
    pub(crate) updated_entries: Vec<FileEntry>,
    pub(crate) on_change: Option<ChangeFn>,
    pub(crate) on_selection_change: Option<SelectionFn>,
}

/// A time-boxed effect on one item (click press, rename reveal, open press).
#[derive(Clone, Debug)]
pub(crate) struct ItemPulse {
    pub(crate) path: SharedString,
    pub(crate) started_at: Instant,
}

impl ItemPulse {
    pub(crate) fn now(path: SharedString) -> Option<Self> {
        (!motion::reduced_motion()).then(|| Self {
            path,
            started_at: motion::now(),
        })
    }

    /// The start instant if this pulse is on `path`.
    pub(crate) fn on(this: &Option<Self>, path: &SharedString) -> Option<Instant> {
        this.as_ref()
            .filter(|p| &p.path == path)
            .map(|p| p.started_at)
    }
}

/// The folder a card was dropped into: ring pulse + icon pop.
#[derive(Clone, Debug)]
pub(crate) struct DropPulse {
    pub(crate) path: SharedString,
    pub(crate) where_at: DropWhere,
    pub(crate) started_at: Instant,
}

/// An inline rename in progress.
pub(crate) struct RenameSession {
    pub(crate) path: SharedString,
    pub(crate) field: Entity<TextField>,
    pub(crate) shake_at: Option<Instant>,
    _events: Subscription,
}

/// Type-ahead: the prefix typed so far and when the last key came.
pub(crate) struct TypeAhead {
    pub(crate) typed: String,
    pub(crate) at: Instant,
}

/// How an inline rename ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RenameEnd {
    /// Enter: a wrong name shakes and keeps the field open.
    Submit,
    /// Leaving the field keeps a good name and drops a wrong one (engine.ts:750).
    Blur,
}

pub(crate) struct ExplorerUiState {
    pub(crate) anchor: Option<SharedString>,
    pub(crate) cut: Vec<SharedString>,
    pub(crate) last_dir: Option<SharedString>,
    pub(crate) last_view_mode: Option<FileViewMode>,
    pub(crate) last_snapshot: Option<FolderSnapshot>,
    pub(crate) nav: Option<NavTransition>,
    pub(crate) leaving: Option<LeavingSnapshot>,
    pub(crate) view_switch_at: Option<Instant>,
    pub(crate) item_reflow: Rc<RefCell<ReflowState>>,
    pub(crate) icon_reflow: Rc<RefCell<ReflowState>>,
    pub(crate) deleting: Option<DeletingState>,
    pub(crate) rename: Option<RenameSession>,
    pub(crate) rename_ctx: Rc<RefCell<RenameCommitContext>>,
    /// Status-line message (a wrong name, a cancelled move, a paste that cannot happen).
    pub(crate) note: Option<SharedString>,
    pub(crate) press: Option<ItemPulse>,
    pub(crate) open_press: Option<ItemPulse>,
    pub(crate) renamed: Option<ItemPulse>,
    pub(crate) paste_shake_at: Option<Instant>,
    pub(crate) drag: Option<DragState>,
    pub(crate) ghost_land: Option<GhostLanding>,
    pub(crate) drop_pulse: Option<DropPulse>,
    pub(crate) suppress_next_click: bool,
    pub(crate) type_ahead: Option<TypeAhead>,
    pub(crate) geometry: Rc<Geometry>,
}

impl Default for ExplorerUiState {
    fn default() -> Self {
        let mut item_rf = ReflowState::new();
        item_rf.set_travel(REFLOW_DURATION, REFLOW_EASE);
        item_rf.set_enter(ReflowEnter::Pop {
            scale: REFLOW_POP_SCALE,
            duration: REFLOW_POP_DURATION,
            delay: REFLOW_POP_DELAY,
            stagger: REFLOW_POP_STAGGER,
            ease: ease::POP,
        });
        let mut icon_rf = ReflowState::new();
        icon_rf.set_travel(ICON_FLIP_DURATION, REFLOW_EASE);
        icon_rf.set_enter(ReflowEnter::None);
        Self {
            anchor: None,
            cut: Vec::new(),
            last_dir: None,
            last_view_mode: None,
            last_snapshot: None,
            nav: None,
            leaving: None,
            view_switch_at: None,
            item_reflow: Rc::new(RefCell::new(item_rf)),
            icon_reflow: Rc::new(RefCell::new(icon_rf)),
            deleting: None,
            rename: None,
            rename_ctx: Rc::new(RefCell::new(RenameCommitContext::default())),
            note: None,
            press: None,
            open_press: None,
            renamed: None,
            paste_shake_at: None,
            drag: None,
            ghost_land: None,
            drop_pulse: None,
            suppress_next_click: false,
            type_ahead: None,
            geometry: Rc::new(Geometry::default()),
        }
    }
}

/// What one render pass reads from the state (taken in a single `update`).
pub(crate) struct FrameView {
    pub(crate) rename_path: Option<SharedString>,
    pub(crate) rename_field: Option<Entity<TextField>>,
    pub(crate) rename_shake_at: Option<Instant>,
    pub(crate) note: Option<SharedString>,
    pub(crate) cut: HashSet<SharedString>,
    pub(crate) nav: Option<NavTransition>,
    pub(crate) leaving: Option<LeavingSnapshot>,
    pub(crate) view_switch_at: Option<Instant>,
    pub(crate) press: Option<ItemPulse>,
    pub(crate) open_press: Option<ItemPulse>,
    pub(crate) renamed: Option<ItemPulse>,
    pub(crate) paste_shake_at: Option<Instant>,
    pub(crate) item_reflow: Rc<RefCell<ReflowState>>,
    pub(crate) icon_reflow: Rc<RefCell<ReflowState>>,
    /// Items shrinking out now with their `(scale, opacity)`.
    pub(crate) deleting: Option<(HashSet<SharedString>, f32, f32)>,
    /// A shrink-out that just ended: report it.
    pub(crate) completed_delete: Option<DeletingState>,
    pub(crate) dragging: HashSet<SharedString>,
    pub(crate) drop_hover: Option<super::drag::DropTarget>,
    pub(crate) drop_pulse: Option<DropPulse>,
    pub(crate) ghost: Option<AnyElement>,
    pub(crate) drag_armed: bool,
}

/// The visible items of the open folder, as the render computed them.
pub(crate) struct Visible<'a> {
    pub(crate) dir: &'a str,
    pub(crate) entries: &'a [FileEntry],
    pub(crate) selection: &'a HashSet<SharedString>,
}

impl ExplorerUiState {
    /// Starts the inline rename of `path` (currently named `name`).
    pub(crate) fn begin_rename(
        &mut self,
        path: SharedString,
        name: SharedString,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field = cx.new(|cx| TextField::new(theme, cx).bare().with_text(name.as_ref()));
        field.update(cx, |f, cx| {
            f.focus(window);
            f.select_all(cx);
        });
        let events = cx.subscribe_in(
            &field,
            window,
            |st, field, ev: &TextFieldEvent, window, cx| match ev {
                TextFieldEvent::Changed => {
                    if st.note.take().is_some() {
                        field.update(cx, |f, cx| f.set_invalid(false, cx));
                        cx.notify();
                    }
                }
                TextFieldEvent::Submit => st.finish_rename(field, RenameEnd::Submit, window, cx),
                TextFieldEvent::Blur => st.finish_rename(field, RenameEnd::Blur, window, cx),
                TextFieldEvent::Cancel => {
                    st.rename = None;
                    st.note = None;
                    cx.notify();
                }
                _ => {}
            },
        );
        self.rename = Some(RenameSession {
            path,
            field,
            shake_at: None,
            _events: events,
        });
        self.note = None;
    }

    fn finish_rename(
        &mut self,
        field: &Entity<TextField>,
        end: RenameEnd,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let typed = field.read(cx).text().to_string();
        let ctx = self.rename_ctx.borrow().clone();
        let target = self
            .rename
            .as_ref()
            .map_or_else(|| ctx.target_path.clone(), |r| r.path.clone());
        let name = typed.trim();
        let changed = name != ctx.original_name.as_ref();
        let problem = if changed {
            problem_with_name(&ctx.entries, ctx.parent_dir.as_ref(), name, target.as_ref())
        } else {
            None
        };
        if let Some(problem) = problem.clone()
            && end == RenameEnd::Submit
        {
            self.note = Some(problem);
            if let Some(r) = &mut self.rename {
                r.shake_at = Some(motion::now());
            }
            field.update(cx, |f, cx| f.set_invalid(true, cx));
            cx.notify();
            return;
        }
        self.rename = None;
        self.note = None;
        if problem.is_none()
            && changed
            && let Some((new_path, updated)) = rename_entry_in(&ctx.entries, target.as_ref(), name)
        {
            self.renamed = ItemPulse::now(new_path.clone());
            if let Some(f) = &ctx.on_change {
                f(
                    FileChange::Rename {
                        path: target,
                        new_path: new_path.clone(),
                        name: SharedString::from(name.to_string()),
                        entries: updated,
                    },
                    window,
                    cx,
                );
            }
            if let Some(f) = &ctx.on_selection_change {
                f(vec![new_path], window, cx);
            }
        }
        cx.notify();
    }

    /// Drops what a folder change makes stale and starts the push-slide.
    fn on_dir_changed(&mut self, prev: &str, dir: &str, now: Instant) {
        let forward = dir_depth(dir) >= dir_depth(prev);
        if motion::reduced_motion() {
            self.nav = None;
            self.leaving = None;
            self.last_snapshot = None;
        } else {
            self.nav = Some(NavTransition {
                started_at: now,
                forward,
            });
            self.leaving = self
                .last_snapshot
                .take()
                .filter(|s| !s.entries.is_empty())
                .map(|snapshot| LeavingSnapshot {
                    snapshot,
                    started_at: now,
                    forward,
                });
        }
        self.rename = None;
        self.note = None;
        self.view_switch_at = None;
        self.deleting = None;
        self.drag = None;
        self.ghost_land = None;
        self.press = None;
        self.renamed = None;
        self.item_reflow.borrow_mut().reset();
        self.icon_reflow.borrow_mut().reset();
    }

    /// Ends the effects whose time is up (so a settled explorer holds no instants).
    fn expire_effects(&mut self, now: Instant) {
        let done = |start: Instant, dur| progress(start, dur, now) >= 1.0;
        if self.nav.is_some_and(|n| done(n.started_at, NAV_TOTAL)) {
            self.nav = None;
        }
        if self
            .leaving
            .as_ref()
            .is_some_and(|l| folder_leaving_at(Some(l.started_at), l.forward, now).is_none())
        {
            self.leaving = None;
        }
        if self
            .view_switch_at
            .is_some_and(|s| done(s, VIEW_SWITCH_TOTAL))
        {
            self.view_switch_at = None;
        }
        if self
            .press
            .as_ref()
            .is_some_and(|p| done(p.started_at, ITEM_PRESS_DURATION))
        {
            self.press = None;
        }
        if self
            .open_press
            .as_ref()
            .is_some_and(|p| done(p.started_at, PRESS_TOTAL))
        {
            self.open_press = None;
        }
        if self
            .renamed
            .as_ref()
            .is_some_and(|p| done(p.started_at, RENAME_REVEAL_DURATION))
        {
            self.renamed = None;
        }
        if self.paste_shake_at.is_some_and(|s| done(s, SHAKE_DURATION)) {
            self.paste_shake_at = None;
        }
        let pulse_total = RING_PULSE_DURATION.max(DROP_ICON_DELAY + DROP_ICON_DURATION);
        if self
            .drop_pulse
            .as_ref()
            .is_some_and(|p| done(p.started_at, pulse_total))
        {
            self.drop_pulse = None;
        }
        if self
            .ghost_land
            .as_ref()
            .is_some_and(|g| done(g.started_at, g.duration()))
        {
            self.ghost_land = None;
        }
    }

    /// Brings the state up to date with this render's props and returns what the render draws.
    pub(crate) fn sync(
        &mut self,
        props: &FileExplorer,
        visible: &Visible<'_>,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> FrameView {
        let dir = visible.dir;
        let dir_changed = match self.last_dir.as_ref() {
            Some(prev) if prev.as_ref() != dir => {
                let prev = prev.to_string();
                self.on_dir_changed(&prev, dir, now);
                true
            }
            _ => false,
        };
        self.last_dir = Some(SharedString::from(dir.to_string()));

        // List <-> Grid: icons fly, texts fade in again.
        if !dir_changed
            && self
                .last_view_mode
                .is_some_and(|prev| prev != props.view_mode)
        {
            self.view_switch_at = (!motion::reduced_motion()).then_some(now);
            self.item_reflow.borrow_mut().reset();
        }
        self.last_view_mode = Some(props.view_mode);

        self.expire_effects(now);
        let completed_delete = if self
            .deleting
            .as_ref()
            .is_some_and(|d| delete_shrink_at(Some(d.started_at), now).is_none())
        {
            self.deleting.take()
        } else {
            None
        };
        self.cut
            .retain(|p| find_entry(&props.entries, p.as_ref()).is_some());

        // Keep the rename and drag contexts current for the callbacks that run outside render.
        {
            let mut ctx = self.rename_ctx.borrow_mut();
            ctx.entries = props.entries.clone();
            ctx.on_change = props.on_change.clone();
            ctx.on_selection_change = props.on_selection_change.clone();
            if let Some(r) = &self.rename {
                ctx.target_path = r.path.clone();
                ctx.parent_dir = SharedString::from(parent_dir_of(r.path.as_ref()).to_string());
                ctx.original_name = find_entry(&props.entries, r.path.as_ref())
                    .map(|e| e.name.clone())
                    .unwrap_or_default();
            }
        }
        {
            let mut dctx = self.geometry.drag_ctx.borrow_mut();
            dctx.entries = props.entries.clone();
            dctx.selection = props
                .selection
                .iter()
                .filter(|p| visible.selection.contains(*p))
                .cloned()
                .collect();
            dctx.on_change = props.on_change.clone();
            dctx.on_selection_change = props.on_selection_change.clone();
            dctx.on_select = props.on_select.clone();
        }
        if let Some(r) = &self.rename {
            let theme = props.theme;
            r.field.update(cx, |f, cx| f.set_theme(theme, cx));
        }

        // Reflow trackers for this pass: not across a folder change (the content is replaced),
        // and the items do not glide during a view switch (only the icons fly).
        if !dir_changed
            && visible.entries.len() <= super::anim::REFLOW_MAX_ITEMS
            && self.view_switch_at.is_none()
        {
            self.item_reflow.borrow_mut().begin_frame(now);
        }
        if !dir_changed && visible.entries.len() <= super::anim::ICON_FLIP_MAX_ITEMS {
            self.icon_reflow.borrow_mut().begin_frame(now);
        }
        self.last_snapshot = Some(FolderSnapshot {
            entries: visible.entries.to_vec(),
            view_mode: props.view_mode,
            selection: visible.selection.clone(),
        });
        self.geometry.item_bounds.borrow_mut().clear();
        self.geometry.drop_targets.borrow_mut().clear();

        let deleting = self.deleting.as_ref().and_then(|d| {
            delete_shrink_at(Some(d.started_at), now)
                .map(|(sc, op)| (d.paths.iter().cloned().collect::<HashSet<_>>(), sc, op))
        });
        let lifted = self.drag.as_ref().filter(|d| d.lifted());
        let dragging = lifted
            .map(|d| d.ids.iter().cloned().collect())
            .unwrap_or_default();
        let drop_hover = lifted.and_then(|d| d.hover_target.clone());
        let ghost = ghost_view(self, now, window, &props.theme);

        FrameView {
            rename_path: self.rename.as_ref().map(|r| r.path.clone()),
            rename_field: self.rename.as_ref().map(|r| r.field.clone()),
            rename_shake_at: self.rename.as_ref().and_then(|r| r.shake_at),
            note: self.note.clone(),
            cut: self.cut.iter().cloned().collect(),
            nav: self.nav,
            leaving: self.leaving.clone(),
            view_switch_at: self.view_switch_at,
            press: self.press.clone(),
            open_press: self.open_press.clone(),
            renamed: self.renamed.clone(),
            paste_shake_at: self.paste_shake_at,
            item_reflow: self.item_reflow.clone(),
            icon_reflow: self.icon_reflow.clone(),
            deleting,
            completed_delete,
            dragging,
            drop_hover,
            drop_pulse: self.drop_pulse.clone(),
            ghost,
            drag_armed: self.drag.is_some(),
        }
    }
}

impl FrameView {
    /// Whether a container-driven effect is running and needs the next frame. (Effects drawn by
    /// motion primitives, such as the shake, the ring pulse and the reflow, ask for their own.)
    pub(crate) fn needs_frame(&self, visible: &[SharedString]) -> bool {
        if motion::reduced_motion() {
            return false;
        }
        let shown = |p: &ItemPulse| visible.contains(&p.path);
        self.nav.is_some()
            || self.leaving.is_some()
            || self.view_switch_at.is_some()
            || self.deleting.is_some()
            || self.drop_pulse.is_some()
            || self.press.as_ref().is_some_and(shown)
            || self.open_press.as_ref().is_some_and(shown)
            || self.renamed.as_ref().is_some_and(shown)
            || self.paste_shake_at.is_some()
    }
}
