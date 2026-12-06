//! Bounded page selector (`Pagination`) with `40 px` round buttons on `surface_2`
//! (`pagination.css:5`), ellipsis compression, optional edge (first/last) and compact (`"3 / 12"`)
//! modes, `press_squash`, and full keyboard navigation (`Tab`, `Enter`/`Space`,
//! `ArrowLeft`/`ArrowRight`/`Home`/`End`).
//!
//! Motion (`pagination/engine.ts:86-96`): the selection pill glides in `400 ms` `SWATCH`; new
//! numbers pop `0.6 -> 1` in `300 ms` `POP` (opacity on `e²` in place of the web blur); the arrows
//! lean `4 px` the way they go and settle (`450 ms` `CLICK`). Not yet: the web also slides the
//! numbers that stay to their new place (`350 ms` `SWATCH`) when the window moves; wrapping the
//! row in the FLIP `reflow_container` broke the pill's measurement, so it is pending.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Div, ElementId, FontWeight, IntoElement, KeyDownEvent, ParentElement,
    RenderOnce, Rgba, SharedString, Stateful, Styled, Window, div, prelude::*, px,
};
use mk_icons::{Icon, Rotation, icon_rotated};
use mk_theme::{Radius, Theme, motion::ease};

use crate::button::{finalize_button, is_squashing, press_state};
use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{self, IndicatorMotion, Interaction, SlideIndicator};

type ChangeFn = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;
type ActivateFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// Buttons: `min-width` / `height` `2.5rem` (`pagination.css:5`).
const BTN_SIZE: f32 = 40.0;
const BTN_RADIUS: f32 = Radius::FULL;
const ICON_SIZE: f32 = 14.0;
const ARROW_NUDGE_PX: f32 = 4.0;
const ARROW_NUDGE_DUR: Duration = Duration::from_millis(450);
/// The pill under the current page: `400 ms` `SWATCH` (`pagination/engine.ts:96`).
const PILL_MOTION: IndicatorMotion = IndicatorMotion::Tween {
    duration: Duration::from_millis(400),
    ease: ease::SWATCH,
};
/// New page numbers pop `0.6 -> 1` in `300 ms` `POP` (`pagination/engine.ts:89`).
const POP_DURATION: Duration = Duration::from_millis(300);
const POP_FROM_SCALE: f32 = 0.6;

/// `(scale, opacity)` of a page number that popped in at `started`, at `at`: `0.6 -> 1` on `POP`
/// (overshoot included), opacity on `e²` (the web fades out of a 4 px blur).
fn pop_pose_at(started: Option<Instant>, at: Instant) -> (f32, f32) {
    let Some(t0) = started else {
        return (1.0, 1.0);
    };
    let p = motion::progress(t0, POP_DURATION, at);
    if p >= 1.0 {
        return (1.0, 1.0);
    }
    let e = ease::POP.solve(p);
    let o = e.clamp(0.0, 1.0);
    (POP_FROM_SCALE + (1.0 - POP_FROM_SCALE) * e, o * o)
}

struct PaginationAnimState {
    pill: SlideIndicator,
    mounted: bool,
    prev_pages: Vec<usize>,
    pop_pages: Vec<usize>,
    pop_at: Option<Instant>,
    nudge_first_at: Option<Instant>,
    nudge_prev_at: Option<Instant>,
    nudge_next_at: Option<Instant>,
    nudge_last_at: Option<Instant>,
}

impl Default for PaginationAnimState {
    fn default() -> Self {
        Self {
            pill: SlideIndicator::with_motion(PILL_MOTION),
            mounted: false,
            prev_pages: Vec::new(),
            pop_pages: Vec::new(),
            pop_at: None,
            nudge_first_at: None,
            nudge_prev_at: None,
            nudge_next_at: None,
            nudge_last_at: None,
        }
    }
}

fn arrow_nudge_dx(started: Option<Instant>, dir: f32, at: Instant, window: &Window) -> f32 {
    if motion::reduced_motion() {
        return 0.0;
    }
    let Some(t0) = started else {
        return 0.0;
    };
    let p = motion::progress(t0, ARROW_NUDGE_DUR, at);
    if p >= 1.0 {
        return 0.0;
    }
    motion::request_frame(window);
    dir * ARROW_NUDGE_PX * (1.0 - ease::CLICK.solve(p))
}

/// One slot in the page list returned by [`pagination_items`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageSlot {
    /// A 1-indexed page number.
    Page(usize),
    /// Collapsed gap of two or more omitted pages (`…`).
    Ellipsis,
}

/// Computes the 1-indexed sequence of [`PageSlot`]s for `page` out of `total` with `siblings`
/// neighbors around `page`.
///
/// Always includes page `1`, `total`, and `page ± siblings` (clamped). If `total == 0`, returns
/// `[PageSlot::Page(1)]`. Gaps of 2 or more omitted pages become [`PageSlot::Ellipsis`]; a single
/// omitted intermediate page (such as `2` between `1` and `3`) is shown directly as a number.
///
/// ```
/// use mk_ui::pagination::{PageSlot, pagination_items};
///
/// assert_eq!(
///     pagination_items(1, 5, 1),
///     vec![PageSlot::Page(1), PageSlot::Page(2), PageSlot::Ellipsis, PageSlot::Page(5)]
/// );
/// assert_eq!(
///     pagination_items(4, 12, 1),
///     vec![
///         PageSlot::Page(1),
///         PageSlot::Page(2),
///         PageSlot::Page(3),
///         PageSlot::Page(4),
///         PageSlot::Page(5),
///         PageSlot::Ellipsis,
///         PageSlot::Page(12),
///     ]
/// );
/// ```
pub fn pagination_items(page: usize, total: usize, siblings: usize) -> Vec<PageSlot> {
    if total == 0 {
        return vec![PageSlot::Page(1)];
    }
    let page = page.clamp(1, total);
    if total == 1 {
        return vec![PageSlot::Page(1)];
    }

    let left = page.saturating_sub(siblings).max(1);
    let right = page.saturating_add(siblings).min(total);

    let mut out = Vec::with_capacity(siblings.saturating_mul(2).saturating_add(5).min(total));
    out.push(PageSlot::Page(1));
    let mut last = 1usize;

    let win_start = left.max(2);
    if win_start <= right {
        if win_start - last == 2 {
            out.push(PageSlot::Page(last + 1));
        } else if win_start - last > 2 {
            out.push(PageSlot::Ellipsis);
        }
        for n in win_start..=right {
            out.push(PageSlot::Page(n));
        }
        last = right;
    }

    if total > last {
        if total - last == 2 {
            out.push(PageSlot::Page(last + 1));
        } else if total - last > 2 {
            out.push(PageSlot::Ellipsis);
        }
        out.push(PageSlot::Page(total));
    }

    out
}

fn child_id(parent: &ElementId, suffix: &str) -> ElementId {
    ElementId::from(SharedString::from(format!("{parent}-{suffix}")))
}

fn page_button_id(parent: &ElementId, page: usize) -> ElementId {
    ElementId::from(SharedString::from(format!("{parent}-{page}")))
}

/// Stateless pagination bar with `30×30 px` rounded buttons, active highlight (`selected_fill`),
/// `press_squash`, keyboard focus rings, and optional edge/compact layouts.
///
/// Button IDs follow `{id}-first`, `{id}-prev`, `{id}-{page}`, `{id}-next`, and `{id}-last`.
///
/// ```ignore
/// let entity = cx.entity();
/// Pagination::new("results-pages", &theme, page, 20)
///     .siblings(1)
///     .show_edges(true)
///     .on_change(move |next, _, cx| {
///         entity.update(cx, |this, cx| {
///             this.page = next;
///             cx.notify();
///         });
///     })
/// ```
#[derive(IntoElement)]
pub struct Pagination {
    id: ElementId,
    theme: Theme,
    page: usize,
    total: usize,
    siblings: usize,
    show_edges: bool,
    compact: bool,
    disabled: bool,
    focusable: bool,
    on_change: Option<ChangeFn>,
}

impl Pagination {
    /// Creates a [`Pagination`] bar for `page` (1-indexed, clamped) out of `total` (at least 1).
    pub fn new(id: impl Into<ElementId>, theme: &Theme, page: usize, total: usize) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            page,
            total,
            siblings: 1,
            show_edges: false,
            compact: false,
            disabled: false,
            focusable: true,
            on_change: None,
        }
    }

    /// Number of neighbor pages shown on each side of the active page (default `1`).
    #[must_use]
    pub fn siblings(mut self, siblings: usize) -> Self {
        self.siblings = siblings;
        self
    }

    /// Adds first-page and last-page icon buttons outside previous/next (default `false`).
    #[must_use]
    pub fn show_edges(mut self, show_edges: bool) -> Self {
        self.show_edges = show_edges;
        self
    }

    /// Compact mode: shows `"{page} / {total}"` between previous and next instead of page slots
    /// (default `false`).
    #[must_use]
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    /// Dimmed (`DISABLED_OPACITY`), inert, and not focusable.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus (tab stop + ring per enabled button); on by default.
    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Callback invoked with the new 1-indexed page when changed via click or keyboard.
    #[must_use]
    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

#[allow(clippy::too_many_arguments)]
fn pg_button(
    btn_id: ElementId,
    content: AnyElement,
    square: bool,
    scale: f32,
    bg: Rgba,
    fg: Rgba,
    parent_disabled: bool,
    btn_enabled: bool,
    focusable: bool,
    ring_color: Rgba,
    target_page: Option<usize>,
    on_change: Option<ChangeFn>,
    on_activate: Option<ActivateFn>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let hover_bg = motion::state_layer(fg, bg, Interaction::Hover);
    let press_bg = motion::state_layer(fg, bg, Interaction::Press);
    let ps_entity = press_state(window, cx, &btn_id);
    let ps_val = *ps_entity.read(cx);
    let squashing = is_squashing(ps_val, btn_enabled);
    let focus = (btn_enabled && focusable).then(|| focus::handle(window, cx, &btn_id));

    let mut el: Stateful<Div> = div()
        .id(btn_id.clone())
        .block_mouse_except_scroll()
        .flex_none()
        .when(squashing.is_some(), |d| d.size_full())
        .when(squashing.is_none(), |d| {
            let side = px(BTN_SIZE * scale);
            if square {
                d.size(side)
            } else {
                d.min_w(side).h(side).px(px(6.0 * scale))
            }
        })
        .rounded(px(BTN_RADIUS))
        .bg(bg)
        .text_color(fg)
        .flex()
        .items_center()
        .justify_center()
        .when(!parent_disabled && !btn_enabled, |d| {
            d.opacity(crate::DISABLED_OPACITY)
        })
        .when(btn_enabled, |d| {
            d.cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(press_bg))
        })
        .child(content);

    if btn_enabled && (target_page.is_some() || on_activate.is_some()) {
        el = el.on_click(move |_, window, cx| {
            if let Some(act) = &on_activate {
                act(window, cx);
            }
            if let (Some(next), Some(cb)) = (target_page, &on_change) {
                cb(next, window, cx);
            }
        });
    }

    finalize_button(
        el,
        &btn_id,
        focus,
        BTN_RADIUS,
        ring_color,
        btn_enabled,
        ps_entity,
        ps_val,
        squashing,
        window,
    )
}

impl RenderOnce for Pagination {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let ring = self.theme.focus_ring();
        let selected_bg = self.theme.selected_fill();
        let selected_fg = self.theme.on_selected();

        let id = self.id.clone();
        let total = self.total.max(1);
        let page = self.page.clamp(1, total);
        let at = motion::now();

        let enabled = !self.disabled;
        let focusable = enabled && self.focusable;
        let can_prev = enabled && page > 1;
        let can_next = enabled && page < total;

        let slots = if self.compact {
            Vec::new()
        } else {
            pagination_items(page, total, self.siblings)
        };
        let current_pages: Vec<usize> = slots
            .iter()
            .filter_map(|s| match s {
                PageSlot::Page(n) => Some(*n),
                PageSlot::Ellipsis => None,
            })
            .collect();
        let active_page_ix = current_pages.iter().position(|&n| n == page);

        let anim_key =
            ElementId::NamedChild(Box::new(id.clone()), SharedString::new_static("pg-anim"));
        let anim_entity =
            window.use_keyed_state(anim_key, cx, |_, _| PaginationAnimState::default());

        let (pill, pop_pages, pop_at, dx_first, dx_prev, dx_next, dx_last) =
            anim_entity.update(cx, |st, _| {
                if self.compact {
                    st.pill.select(None);
                    st.prev_pages.clear();
                    st.pop_pages.clear();
                    st.pop_at = None;
                } else {
                    if !st.mounted {
                        st.mounted = true;
                        st.prev_pages = current_pages.clone();
                    } else if st.prev_pages != current_pages {
                        let new_pages: Vec<usize> = current_pages
                            .iter()
                            .copied()
                            .filter(|n| !st.prev_pages.contains(n))
                            .collect();
                        if !new_pages.is_empty() && !motion::reduced_motion() {
                            st.pop_pages = new_pages;
                            st.pop_at = Some(at);
                        } else {
                            st.pop_pages.clear();
                            st.pop_at = None;
                        }
                        st.prev_pages = current_pages.clone();
                    }

                    if let Some(t0) = st.pop_at
                        && (motion::reduced_motion()
                            || at.saturating_duration_since(t0) >= POP_DURATION)
                    {
                        st.pop_at = None;
                        st.pop_pages.clear();
                    }

                    st.pill.truncate_items(current_pages.len());
                    st.pill.select(active_page_ix);
                }

                let dx_first = arrow_nudge_dx(st.nudge_first_at, -1.0, at, window);
                let dx_prev = arrow_nudge_dx(st.nudge_prev_at, -1.0, at, window);
                let dx_next = arrow_nudge_dx(st.nudge_next_at, 1.0, at, window);
                let dx_last = arrow_nudge_dx(st.nudge_last_at, 1.0, at, window);

                if dx_first == 0.0 {
                    st.nudge_first_at = None;
                }
                if dx_prev == 0.0 {
                    st.nudge_prev_at = None;
                }
                if dx_next == 0.0 {
                    st.nudge_next_at = None;
                }
                if dx_last == 0.0 {
                    st.nudge_last_at = None;
                }

                (
                    st.pill.clone(),
                    st.pop_pages.clone(),
                    st.pop_at,
                    dx_first,
                    dx_prev,
                    dx_next,
                    dx_last,
                )
            });

        let wrap_nudge = |btn: AnyElement, dx: f32| -> AnyElement {
            if dx.abs() > 0.001 {
                div().relative().left(px(dx)).child(btn).into_any_element()
            } else {
                btn
            }
        };

        let mut children: Vec<AnyElement> = Vec::new();

        if self.show_edges {
            let anim_first = anim_entity.clone();
            let btn = pg_button(
                child_id(&id, "first"),
                icon_rotated(Icon::ToTop, Rotation::Deg270, ICON_SIZE, c.text).into_any_element(),
                true,
                1.0,
                c.surface_2,
                c.text,
                self.disabled,
                can_prev,
                focusable,
                ring,
                Some(1),
                self.on_change.clone(),
                Some(Rc::new(move |_, cx| {
                    anim_first.update(cx, |st, _| st.nudge_first_at = Some(motion::now()));
                })),
                window,
                cx,
            );
            children.push(wrap_nudge(btn, dx_first));
        }

        let anim_prev = anim_entity.clone();
        let prev_btn = pg_button(
            child_id(&id, "prev"),
            icon_rotated(Icon::ChevronRight, Rotation::Deg180, ICON_SIZE, c.text)
                .into_any_element(),
            true,
            1.0,
            c.surface_2,
            c.text,
            self.disabled,
            can_prev,
            focusable,
            ring,
            Some(page.saturating_sub(1).max(1)),
            self.on_change.clone(),
            Some(Rc::new(move |_, cx| {
                anim_prev.update(cx, |st, _| st.nudge_prev_at = Some(motion::now()));
            })),
            window,
            cx,
        );
        children.push(wrap_nudge(prev_btn, dx_prev));

        if self.compact {
            children.push(
                div()
                    .h(px(BTN_SIZE))
                    .px(px(10.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(ty.ui_size_sm))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.text)
                    .whitespace_nowrap()
                    .child(format!("{page} / {total}"))
                    .into_any_element(),
            );
        } else {
            let mut page_slot_ix = 0usize;
            let mut page_slots_els: Vec<AnyElement> = Vec::with_capacity(slots.len());

            for slot in slots {
                match slot {
                    PageSlot::Page(n) => {
                        let active = n == page;
                        let bg = if active {
                            Rgba {
                                a: 0.0,
                                ..c.surface_2
                            }
                        } else {
                            c.surface_2
                        };
                        let fg = if active { selected_fg } else { c.text };
                        let is_popping =
                            pop_at.is_some() && !motion::reduced_motion() && pop_pages.contains(&n);
                        let (scale, pop_opacity) = if is_popping {
                            pop_pose_at(pop_at, at)
                        } else {
                            (1.0, 1.0)
                        };
                        if scale != 1.0 || pop_opacity < 1.0 {
                            motion::request_frame(window);
                        }
                        let label = div()
                            .text_size(px(ty.ui_size_sm * scale.max(0.1)))
                            .font_weight(FontWeight::MEDIUM)
                            .whitespace_nowrap()
                            .child(n.to_string())
                            .into_any_element();
                        let btn = pg_button(
                            page_button_id(&id, n),
                            label,
                            false,
                            scale,
                            bg,
                            fg,
                            self.disabled,
                            enabled,
                            focusable,
                            ring,
                            (!active).then_some(n),
                            self.on_change.clone(),
                            None,
                            window,
                            cx,
                        );

                        // A popping number keeps its full-size slot (a transform in the web).
                        let btn_el = if is_popping {
                            div()
                                .flex_none()
                                .min_w(px(BTN_SIZE))
                                .h(px(BTN_SIZE))
                                .flex()
                                .items_center()
                                .justify_center()
                                .opacity(pop_opacity)
                                .child(btn)
                                .into_any_element()
                        } else {
                            btn
                        };

                        let slot_el = div()
                            .relative()
                            .flex_none()
                            .child(pill.item(page_slot_ix))
                            .child(btn_el);
                        page_slots_els.push(slot_el.into_any_element());
                        page_slot_ix += 1;
                    }
                    PageSlot::Ellipsis => {
                        let gap = div()
                            .min_w(px(20.0))
                            .h(px(BTN_SIZE))
                            .px(px(2.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(ty.ui_size_sm))
                            .text_color(c.muted)
                            .whitespace_nowrap()
                            .child("…");
                        page_slots_els.push(gap.into_any_element());
                    }
                }
            }

            let pages_row = div()
                .relative()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                // A painted quad does not clamp its radius like a styled div: half the height.
                .child(pill.layer(selected_bg, px(BTN_SIZE / 2.0)))
                .children(page_slots_els)
                .into_any_element();
            children.push(pages_row);
        }

        let anim_next = anim_entity.clone();
        let next_btn = pg_button(
            child_id(&id, "next"),
            icon_rotated(Icon::ChevronRight, Rotation::None, ICON_SIZE, c.text).into_any_element(),
            true,
            1.0,
            c.surface_2,
            c.text,
            self.disabled,
            can_next,
            focusable,
            ring,
            Some(page.saturating_add(1).min(total)),
            self.on_change.clone(),
            Some(Rc::new(move |_, cx| {
                anim_next.update(cx, |st, _| st.nudge_next_at = Some(motion::now()));
            })),
            window,
            cx,
        );
        children.push(wrap_nudge(next_btn, dx_next));

        if self.show_edges {
            let anim_last = anim_entity;
            let btn = pg_button(
                child_id(&id, "last"),
                icon_rotated(Icon::ToTop, Rotation::Deg90, ICON_SIZE, c.text).into_any_element(),
                true,
                1.0,
                c.surface_2,
                c.text,
                self.disabled,
                can_next,
                focusable,
                ring,
                Some(total),
                self.on_change.clone(),
                Some(Rc::new(move |_, cx| {
                    anim_last.update(cx, |st, _| st.nudge_last_at = Some(motion::now()));
                })),
                window,
                cx,
            );
            children.push(wrap_nudge(btn, dx_last));
        }

        let mut root = div()
            .id(id.clone())
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(4.0))
            .font_family(ty.ui_family)
            .when(self.disabled, |d| d.opacity(crate::DISABLED_OPACITY))
            .children(children);

        if enabled {
            let track_page_focus = !self.compact && focusable;
            let left_handle = (track_page_focus && page > 1)
                .then(|| focus::handle(window, cx, &page_button_id(&id, page - 1)));
            let right_handle = (track_page_focus && page < total)
                .then(|| focus::handle(window, cx, &page_button_id(&id, page + 1)));
            let home_handle = (track_page_focus && page > 1)
                .then(|| focus::handle(window, cx, &page_button_id(&id, 1)));
            let end_handle = (track_page_focus && page < total)
                .then(|| focus::handle(window, cx, &page_button_id(&id, total)));
            let on_change = self.on_change;

            root = root.on_key_down(move |ev: &KeyDownEvent, window, cx| {
                let m = ev.keystroke.modifiers;
                if m.control || m.alt || m.platform || m.function {
                    return;
                }
                let (next, target_focus) = match ev.keystroke.key.as_str() {
                    "left" => (Some(page.saturating_sub(1).max(1)), left_handle.as_ref()),
                    "right" => (
                        Some(page.saturating_add(1).min(total)),
                        right_handle.as_ref(),
                    ),
                    "home" => (Some(1), home_handle.as_ref()),
                    "end" => (Some(total), end_handle.as_ref()),
                    _ => (None, None),
                };
                if let Some(next) = next {
                    cx.stop_propagation();
                    if next != page {
                        if let Some(handle) = target_focus {
                            window.focus(handle);
                        }
                        if let Some(cb) = &on_change {
                            cb(next, window, cx);
                        }
                    }
                }
            });
        }

        mark(root, BoxKind::Widget, page.to_string(), false)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{bounds_of, click_id, open_window, press};

    fn pages(slots: Vec<PageSlot>) -> Vec<Option<usize>> {
        slots
            .into_iter()
            .map(|s| match s {
                PageSlot::Page(n) => Some(n),
                PageSlot::Ellipsis => None,
            })
            .collect()
    }

    #[test]
    fn new_numbers_pop_from_0_6_on_pop_in_300ms() {
        let _r = crate::motion::testing::reduced_motion_override(false);
        let t0 = motion::now();
        assert_eq!(pop_pose_at(None, t0), (1.0, 1.0));
        assert_eq!(pop_pose_at(Some(t0), t0), (0.6, 0.0));
        let peak = (0..=30)
            .map(|i| pop_pose_at(Some(t0), t0 + Duration::from_millis(i * 10)).0)
            .fold(f32::MIN, f32::max);
        assert!(peak > 1.0, "POP overshoots");
        assert_eq!(pop_pose_at(Some(t0), t0 + POP_DURATION), (1.0, 1.0));
        assert_eq!(
            PILL_MOTION,
            IndicatorMotion::Tween {
                duration: Duration::from_millis(400),
                ease: ease::SWATCH
            }
        );
    }

    #[test]
    fn pagination_items_few_pages_and_zero_total() {
        assert_eq!(pagination_items(1, 0, 1), vec![PageSlot::Page(1)]);
        assert_eq!(pagination_items(1, 1, 1), vec![PageSlot::Page(1)]);
        assert_eq!(
            pages(pagination_items(1, 3, 1)),
            vec![Some(1), Some(2), Some(3)]
        );
        // Missing only `3` between `2` and `4` -> shows `3` directly instead of `…`.
        assert_eq!(
            pages(pagination_items(1, 4, 1)),
            vec![Some(1), Some(2), Some(3), Some(4)]
        );
        assert_eq!(
            pages(pagination_items(1, 5, 1)),
            vec![Some(1), Some(2), None, Some(5)]
        );
    }

    #[test]
    fn pagination_items_start_middle_end_no_single_digit_ellipsis() {
        assert_eq!(
            pages(pagination_items(1, 12, 1)),
            vec![Some(1), Some(2), None, Some(12)]
        );
        // Page 4 with sibling=1 reaches 3: only `2` is between 1 and 3 -> no ellipsis.
        assert_eq!(
            pages(pagination_items(4, 12, 1)),
            vec![Some(1), Some(2), Some(3), Some(4), Some(5), None, Some(12)]
        );
        // Middle: both sides have >= 2 hidden pages -> two ellipses.
        assert_eq!(
            pages(pagination_items(6, 12, 1)),
            vec![Some(1), None, Some(5), Some(6), Some(7), None, Some(12)]
        );
        // Page 9 with sibling=1 reaches 10: only `11` is between 10 and 12 -> no ellipsis.
        assert_eq!(
            pages(pagination_items(9, 12, 1)),
            vec![
                Some(1),
                None,
                Some(8),
                Some(9),
                Some(10),
                Some(11),
                Some(12)
            ]
        );
        assert_eq!(
            pages(pagination_items(12, 12, 1)),
            vec![Some(1), None, Some(11), Some(12)]
        );
        // Zero siblings still avoids single-digit ellipsis.
        assert_eq!(
            pages(pagination_items(3, 5, 0)),
            vec![Some(1), Some(2), Some(3), Some(4), Some(5)]
        );
        assert_eq!(
            pages(pagination_items(5, 12, 0)),
            vec![Some(1), None, Some(5), None, Some(12)]
        );
        // Clamping out-of-range page and large siblings.
        assert_eq!(
            pages(pagination_items(0, 10, 1)),
            vec![Some(1), Some(2), None, Some(10)]
        );
        assert_eq!(
            pages(pagination_items(99, 10, 1)),
            vec![Some(1), None, Some(9), Some(10)]
        );
        assert_eq!(
            pages(pagination_items(5, 6, usize::MAX)),
            vec![Some(1), Some(2), Some(3), Some(4), Some(5), Some(6)]
        );
    }

    struct Host {
        theme: Theme,
        page: usize,
        total: usize,
        siblings: usize,
        show_edges: bool,
        compact: bool,
        disabled: bool,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let entity = cx.entity();
            let pg = Pagination::new("pg-main", &self.theme, self.page, self.total)
                .siblings(self.siblings)
                .show_edges(self.show_edges)
                .compact(self.compact)
                .disabled(self.disabled)
                .on_change(move |next, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.page = next;
                        cx.notify();
                    });
                });

            mark(
                div().w(px(560.0)).p(px(16.0)).flex().flex_row().child(pg),
                BoxKind::Region,
                "root",
                false,
            )
        }
    }

    #[gpui::test]
    fn clicks_navigate_pages_edges_and_respect_bounds(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            page: 1,
            total: 12,
            siblings: 1,
            show_edges: true,
            compact: false,
            disabled: false,
        });
        assert_idle(vcx);

        let b1 = bounds_of(vcx, "pg-main-1").expect("page 1 bounds");
        assert!((f32::from(b1.size.width) - 40.0).abs() < 0.5);
        assert!((f32::from(b1.size.height) - 40.0).abs() < 0.5);

        // At page 1, prev and first are inert.
        click_id(vcx, "pg-main-prev");
        click_id(vcx, "pg-main-first");
        assert_eq!(view.read_with(vcx, |h, _| h.page), 1);

        // Click next -> page 2.
        click_id(vcx, "pg-main-next");
        assert_eq!(view.read_with(vcx, |h, _| h.page), 2);

        // Click page 12 -> page 12; next and last are now inert.
        click_id(vcx, "pg-main-12");
        assert_eq!(view.read_with(vcx, |h, _| h.page), 12);
        click_id(vcx, "pg-main-next");
        click_id(vcx, "pg-main-last");
        assert_eq!(view.read_with(vcx, |h, _| h.page), 12);

        // Click prev -> page 11, then first -> page 1.
        click_id(vcx, "pg-main-prev");
        assert_eq!(view.read_with(vcx, |h, _| h.page), 11);
        click_id(vcx, "pg-main-first");
        assert_eq!(view.read_with(vcx, |h, _| h.page), 1);

        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn keyboard_arrows_home_end_and_enter_navigate(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            page: 1,
            total: 10,
            siblings: 1,
            show_edges: false,
            compact: false,
            disabled: false,
        });

        // At page 1: Tab lands on page 1 (prev is disabled). Tab again lands on page 2; Enter selects page 2.
        press(vcx, "tab tab enter");
        assert_eq!(view.read_with(vcx, |h, _| h.page), 2);

        // ArrowRight, ArrowLeft, End, Home on the group.
        press(vcx, "right");
        assert_eq!(view.read_with(vcx, |h, _| h.page), 3);
        press(vcx, "left");
        assert_eq!(view.read_with(vcx, |h, _| h.page), 2);
        press(vcx, "end");
        assert_eq!(view.read_with(vcx, |h, _| h.page), 10);
        // Pressing right at the end stays at 10.
        press(vcx, "right");
        assert_eq!(view.read_with(vcx, |h, _| h.page), 10);
        press(vcx, "home");
        assert_eq!(view.read_with(vcx, |h, _| h.page), 1);

        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn disabled_ignores_clicks_and_keyboard_and_is_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::light(),
            page: 4,
            total: 10,
            siblings: 1,
            show_edges: true,
            compact: false,
            disabled: true,
        });

        click_id(vcx, "pg-main-next");
        click_id(vcx, "pg-main-5");
        press(vcx, "tab right left home end enter");
        assert_eq!(view.read_with(vcx, |h, _| h.page), 4);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_changes_page_with_zero_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            page: 2,
            total: 10,
            siblings: 1,
            show_edges: false,
            compact: false,
            disabled: false,
        });
        assert_idle(vcx);

        let probe = FrameProbe::start();
        click_id(vcx, "pg-main-next");
        render_frame(vcx);
        probe.assert_none("Pagination under reduced motion");
        assert_eq!(view.read_with(vcx, |h, _| h.page), 3);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn all_modes_pass_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();

        for (page, total, show_edges, compact) in [
            (1, 20, false, false),
            (10, 20, true, false),
            (100, 120, true, false),
            (3, 12, true, true),
        ] {
            let (_view, vcx) = open_window(cx, move |_, _| Host {
                theme: Theme::light(),
                page,
                total,
                siblings: 1,
                show_edges,
                compact,
                disabled: false,
            });
            let frame = measure(vcx, 560.0, 200.0);
            let mut bad = Vec::new();
            let at = |what: &str| what.to_string();
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "root", &["root"], &mut bad);
            assert!(
                bad.is_empty(),
                "layout_audit failed (page={page}, total={total}, edges={show_edges}, compact={compact}): {bad:?}"
            );
        }
    }

    #[gpui::test]
    fn slide_indicator_arrow_nudge_and_window_pop_animate_and_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            page: 1,
            total: 12,
            siblings: 1,
            show_edges: false,
            compact: false,
            disabled: false,
        });
        assert_idle(vcx);

        // Clicking next triggers SlideIndicator (SWATCH) + arrow nudge (CLICK) + press_squash.
        click_id(vcx, "pg-main-next");
        assert_eq!(view.read_with(vcx, |h, _| h.page), 2);
        let probe = FrameProbe::start();
        crate::motion::testing::advance(Duration::from_millis(80));
        render_frame(vcx);
        assert!(probe.requested() > 0, "slide + nudge should request frames");
        settle(vcx);
        assert_idle(vcx);

        // Jump from page 2 to page 12 (shifts window -> new page numbers pop in), then settle idle.
        click_id(vcx, "pg-main-12");
        assert_eq!(view.read_with(vcx, |h, _| h.page), 12);
        let probe_pop = FrameProbe::start();
        crate::motion::testing::advance(Duration::from_millis(80));
        render_frame(vcx);
        assert!(
            probe_pop.requested() > 0,
            "window shift pop should request frames"
        );
        settle(vcx);
        assert_idle(vcx);
    }
}
