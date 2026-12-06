//! `ReflowList`: the high-level way to animate a list or a strip of tabs when items are added,
//! removed or reordered (the web `layout.ts` FLIP, with the exit it lacked).
//!
//! * **Reorder / the rest closes up**: every keyed item glides from where it was to where it is
//!   now ([`ReflowState`] FLIP, 620 ms).
//! * **Enter**: a new key grows in (`ReflowEnter`, `Grow` by default).
//! * **Exit**: a key that disappears fades out in 250 ms in the place it had (a ghost laid over
//!   the list, out of the flow, so the others already glide into the gap). The ghost is drawn by the
//!   render closure of the *previous* frame, so removed data does not have to stay in your model.
//!   Needs [`ReflowList::render`]; with [`ReflowList::items`] (elements, no closure) removed items
//!   just disappear and the others close the gap.
//!
//! Layout is never absolute: the items keep the normal flow. Bounds are measured relative to the
//! list, so scrolling a `ScrollArea` around it never triggers motion. At rest (and under reduced
//! motion) it asks for no frames.
//!
//! Not for [`VirtualList`](crate::VirtualList): its rows exist only while visible, so a row
//! scrolling in would look new. Use `VirtualList::enter_from` for rows appended at the end; animate
//! reorder/removal in lists short enough to render whole (inside a `ScrollArea`).
//!
//! ```ignore
//! // Rows built from a render closure (exit supported):
//! let rows = Rc::new(self.threads.clone());           // captured: the ghost of a removed row still has its data
//! ReflowList::new("threads")
//!     .gap(px(2.0))
//!     .render(self.threads.iter().map(|t| t.id.clone()), move |ix, _key, _w, _cx| {
//!         ThreadRow::new(&rows[ix]).into_any_element()
//!     })
//!
//! // A horizontal strip of tabs:
//! ReflowList::new("tabs").horizontal().flex_none_items().render(keys, render_tab)
//! ```

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Div, ElementId, IntoElement, ParentElement, Pixels, RenderOnce, SharedString,
    Styled, Window, div, px,
};
use mk_theme::motion::Ease;

use super::internal::power2_in;
use super::reflow::{ReflowEnter, ReflowState, reflow_container, reflow_item};
use super::{now, reduced_motion, request_frame};

/// How long a removed item takes to fade out (250 ms).
pub const REFLOW_EXIT_DURATION: Duration = Duration::from_millis(250);

type RenderFn = Rc<dyn Fn(usize, &SharedString, &mut Window, &mut App) -> AnyElement + 'static>;

struct Ghost {
    key: SharedString,
    index: usize,
    bounds: gpui::Bounds<Pixels>,
    started_at: Instant,
    render: RenderFn,
}

struct ListState {
    reflow: Rc<RefCell<ReflowState>>,
    configured: bool,
    prev_keys: Vec<SharedString>,
    prev_render: Option<RenderFn>,
    ghosts: Vec<Ghost>,
}

/// Opacity of an exit ghost `elapsed` after it started: `1.0 -> 0.0` on `power2.in` over
/// [`REFLOW_EXIT_DURATION`]; `None` once it is gone.
///
/// ```
/// use std::time::Duration;
/// use mk_ui::motion::reflow_exit_opacity;
/// assert_eq!(reflow_exit_opacity(Duration::ZERO), Some(1.0));
/// assert_eq!(reflow_exit_opacity(Duration::from_millis(250)), None);
/// ```
pub fn reflow_exit_opacity(elapsed: Duration) -> Option<f32> {
    if elapsed >= REFLOW_EXIT_DURATION {
        return None;
    }
    let p = elapsed.as_secs_f32() / REFLOW_EXIT_DURATION.as_secs_f32();
    Some(1.0 - power2_in(p))
}

/// A list or strip whose items glide, enter and leave (see the [module docs](self)).
#[derive(IntoElement)]
pub struct ReflowList {
    id: ElementId,
    base: Div,
    horizontal: bool,
    gap: Pixels,
    items: Vec<(SharedString, AnyElement)>,
    keys: Vec<SharedString>,
    render: Option<RenderFn>,
    enter: Option<ReflowEnter>,
    travel: Option<(Duration, Ease)>,
    exit: bool,
    flex_none_items: bool,
}

impl ReflowList {
    /// A vertical list with no items yet.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            base: div(),
            horizontal: false,
            gap: px(0.0),
            items: Vec::new(),
            keys: Vec::new(),
            render: None,
            enter: None,
            travel: None,
            exit: true,
            flex_none_items: false,
        }
    }

    /// Lay the items out in a row (a strip of tabs) instead of a column.
    pub fn horizontal(mut self) -> Self {
        self.horizontal = true;
        self
    }

    /// Gap between items.
    pub fn gap(mut self, gap: Pixels) -> Self {
        self.gap = gap;
        self
    }

    /// Items never shrink below their size (tab strips that scroll or clip instead of squeezing).
    pub fn flex_none_items(mut self) -> Self {
        self.flex_none_items = true;
        self
    }

    /// The items as `(key, element)` pairs. Keys must be unique and stable. Removed items vanish
    /// at once and the rest glide into the gap; use [`render`](Self::render) for a fade-out.
    pub fn items(
        mut self,
        items: impl IntoIterator<Item = (impl Into<SharedString>, impl IntoElement)>,
    ) -> Self {
        self.items.extend(
            items
                .into_iter()
                .map(|(k, e)| (k.into(), e.into_any_element())),
        );
        self
    }

    /// The items as keys plus a closure that builds the element for `(index, key)`. Enables the
    /// exit: the closure of the previous frame draws the ghost of a removed key, so it must own
    /// (clone or `Rc`) the data it shows.
    pub fn render(
        mut self,
        keys: impl IntoIterator<Item = impl Into<SharedString>>,
        render: impl Fn(usize, &SharedString, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.keys = keys.into_iter().map(Into::into).collect();
        self.render = Some(Rc::new(render));
        self
    }

    /// How new items enter (default `ReflowEnter::Grow`).
    pub fn enter(mut self, enter: ReflowEnter) -> Self {
        self.enter = Some(enter);
        self
    }

    /// Travel time and curve of the glide (default 620 ms, the web layout curve).
    pub fn travel(mut self, duration: Duration, ease: Ease) -> Self {
        self.travel = Some((duration, ease));
        self
    }

    /// Fade removed items out (`true` by default; only with [`render`](Self::render)).
    pub fn exit(mut self, exit: bool) -> Self {
        self.exit = exit;
        self
    }
}

impl Styled for ReflowList {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for ReflowList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let at = now();
        let list_state = window.use_keyed_state(
            ElementId::NamedChild(Box::new(self.id.clone()), "reflow-list".into()),
            cx,
            |_, _| ListState {
                reflow: Rc::new(RefCell::new(ReflowState::new())),
                configured: false,
                prev_keys: Vec::new(),
                prev_render: None,
                ghosts: Vec::new(),
            },
        );

        let keys: Vec<SharedString> = if self.render.is_some() {
            self.keys.clone()
        } else {
            self.items.iter().map(|(k, _)| k.clone()).collect()
        };
        let (enter, travel, exit_on, render) =
            (self.enter, self.travel, self.exit, self.render.clone());

        let (reflow, ghosts) = list_state.update(cx, |s, _| {
            if !s.configured {
                s.configured = true;
                let mut r = s.reflow.borrow_mut();
                if let Some(e) = enter {
                    r.set_enter(e);
                }
                if let Some((d, e)) = travel {
                    r.set_travel(d, e);
                }
            }
            s.reflow.borrow_mut().begin_frame(at);
            if reduced_motion() || !exit_on {
                s.ghosts.clear();
            } else {
                if let Some(prev) = s.prev_render.clone() {
                    for (ix, k) in s.prev_keys.iter().enumerate() {
                        if keys.contains(k) || s.ghosts.iter().any(|g| &g.key == k) {
                            continue;
                        }
                        let bounds = s.reflow.borrow().last_bounds(k);
                        if let Some(bounds) = bounds {
                            s.ghosts.push(Ghost {
                                key: k.clone(),
                                index: ix,
                                bounds,
                                started_at: at,
                                render: prev.clone(),
                            });
                        }
                    }
                }
                s.ghosts.retain(|g| {
                    !keys.contains(&g.key)
                        && reflow_exit_opacity(at.saturating_duration_since(g.started_at)).is_some()
                });
            }
            s.prev_keys.clone_from(&keys);
            if render.is_some() {
                s.prev_render = render;
            }
            let ghosts: Vec<(SharedString, usize, gpui::Bounds<Pixels>, Instant, RenderFn)> = s
                .ghosts
                .iter()
                .map(|g| {
                    (
                        g.key.clone(),
                        g.index,
                        g.bounds,
                        g.started_at,
                        g.render.clone(),
                    )
                })
                .collect();
            (s.reflow.clone(), ghosts)
        });

        let horizontal = self.horizontal;
        let flex_none = self.flex_none_items;
        let mut elements: Vec<(SharedString, AnyElement)> = Vec::with_capacity(keys.len());
        if let Some(render) = &self.render {
            for (ix, k) in keys.iter().enumerate() {
                elements.push((k.clone(), render(ix, k, window, cx)));
            }
        } else {
            elements = self.items;
        }

        let mut rows = div().relative().flex().gap(self.gap);
        rows = if horizontal {
            rows.flex_row().items_center()
        } else {
            rows.flex_col().w_full()
        };
        let rows = rows.children(elements.into_iter().enumerate().map(|(ix, (k, el))| {
            let el = if horizontal {
                el
            } else {
                div().w_full().child(el).into_any_element()
            };
            let item = reflow_item(&reflow, k, ix, el);
            if flex_none { item.flex_none() } else { item }
        }));

        let mut any_ghost = false;
        let mut ghost_els = Vec::new();
        for (key, index, b, started, render) in ghosts {
            let Some(opacity) = reflow_exit_opacity(at.saturating_duration_since(started)) else {
                continue;
            };
            any_ghost = true;
            ghost_els.push(
                div()
                    .absolute()
                    .left(b.origin.x)
                    .top(b.origin.y)
                    .w(b.size.width)
                    .h(b.size.height)
                    .opacity(opacity)
                    .child(render(index, &key, window, cx)),
            );
        }
        if any_ghost {
            request_frame(window);
        }

        let rows = rows.children(ghost_els);
        let mut base = self.base;
        base = base.flex();
        if horizontal {
            base.flex_row().child(reflow_container(reflow, rows))
        } else {
            base.flex_col().child(reflow_container(reflow, rows))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{Context, Render, TestAppContext, prelude::*};

    use super::*;
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::scroll_area::ScrollArea;
    use crate::testing::{bounds_of, open_window};
    use mk_theme::Theme;

    struct Host {
        keys: Vec<&'static str>,
        horizontal: bool,
        scroll: bool,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let keys = self.keys.clone();
            let mut list = ReflowList::new("rl").gap(px(4.0));
            if self.horizontal {
                list = list.horizontal().flex_none_items();
            }
            let list = list.render(keys.clone(), move |_, key, _, _| {
                let sel = format!("rl-{key}");
                div()
                    .id(SharedString::from(sel.clone()))
                    .debug_selector(move || sel)
                    .w(px(80.0))
                    .h(px(28.0))
                    .child(key.clone())
                    .into_any_element()
            });
            if self.scroll {
                let t = Theme::dark();
                div()
                    .size_full()
                    .child(ScrollArea::new("rl-scroll", &t).h(px(120.0)).child(list))
                    .into_any_element()
            } else {
                div().size_full().child(list).into_any_element()
            }
        }
    }

    fn host(keys: &[&'static str], horizontal: bool, scroll: bool) -> Host {
        Host {
            keys: keys.to_vec(),
            horizontal,
            scroll,
        }
    }

    #[test]
    fn exit_opacity_runs_from_one_to_none() {
        assert_eq!(reflow_exit_opacity(Duration::ZERO), Some(1.0));
        let mid = reflow_exit_opacity(Duration::from_millis(125)).unwrap();
        assert!(mid > 0.0 && mid < 1.0);
        assert_eq!(reflow_exit_opacity(REFLOW_EXIT_DURATION), None);
    }

    #[gpui::test]
    fn removing_an_item_fades_a_ghost_and_the_rest_close_the_gap(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| host(&["a", "b", "c"], false, false));
        assert_idle(vcx);
        let c_before = bounds_of(vcx, "rl-c").unwrap();

        view.update(vcx, |h, cx| {
            h.keys = vec!["a", "c"];
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "exit + glide ask for frames");
        let c_now = bounds_of(vcx, "rl-c").unwrap();
        assert!(
            f32::from(c_now.origin.y) <= f32::from(c_before.origin.y) + 1.0,
            "c starts at its old slot"
        );
        settle(vcx);
        let c_end = bounds_of(vcx, "rl-c").unwrap();
        assert!(
            (f32::from(c_end.origin.y) - (f32::from(c_before.origin.y) - 32.0)).abs() <= 1.0,
            "c closed the gap: {c_before:?} -> {c_end:?}"
        );
        assert_idle(vcx);
    }

    #[gpui::test]
    fn the_last_item_leaving_is_only_a_ghost_fade_that_ends_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| host(&["a", "b", "c"], false, false));
        assert_idle(vcx);
        view.update(vcx, |h, cx| {
            h.keys = vec!["a", "b"];
            cx.notify();
        });
        // Nothing moves (c was last), so any frame asked for is the ghost's fade.
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "the ghost of c is fading");
        advance(REFLOW_EXIT_DURATION / 2);
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "still fading half way");
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn adding_and_reordering_animate_and_a_tab_strip_works(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| host(&["a", "b"], true, false));
        assert_idle(vcx);
        let a0 = bounds_of(vcx, "rl-a").unwrap();
        let b0 = bounds_of(vcx, "rl-b").unwrap();
        assert!(b0.origin.x > a0.origin.x, "horizontal strip");

        view.update(vcx, |h, cx| {
            h.keys = vec!["b", "a", "n"];
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);
        settle(vcx);
        assert_idle(vcx);
        let a1 = bounds_of(vcx, "rl-a").unwrap();
        let b1 = bounds_of(vcx, "rl-b").unwrap();
        assert!(b1.origin.x < a1.origin.x, "reordered");
        assert!(bounds_of(vcx, "rl-n").is_some(), "new tab is there");
    }

    #[gpui::test]
    fn reduced_motion_has_no_ghost_and_no_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = open_window(cx, |_, _| host(&["a", "b", "c"], false, false));
        view.update(vcx, |h, cx| {
            h.keys = vec!["a", "c"];
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert_eq!(probe.requested(), 0);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn inside_a_scroll_area_scrolling_is_not_motion_but_removal_still_is(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let keys = ["a", "b", "c", "d", "e", "f", "g", "h"];
        let (view, vcx) = open_window(cx, move |_, _| host(&keys, false, true));
        assert_idle(vcx);
        // Scroll the area by wheel: the list does not move relative to itself.
        let b = bounds_of(vcx, "rl-a").unwrap();
        crate::testing::wheel_at(vcx, b.center(), -40.0);
        settle(vcx); // the scrollbar fades in and out: that is the area's, not the list's
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert_eq!(probe.requested(), 0, "scrolling must not trigger reflow");

        view.update(vcx, |h, cx| {
            h.keys = vec!["a", "b", "d", "e", "f", "g", "h"];
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);
        settle(vcx);
        assert_idle(vcx);
    }
}
