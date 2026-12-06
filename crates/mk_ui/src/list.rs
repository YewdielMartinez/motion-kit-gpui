//! Lists: `VirtualList` (renders only the visible rows), `ListRow` (thread / job / project
//! row) and the status glyphs, including the working spinner.

use std::ops::Range;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Div, ElementId, Entity, FontWeight, IntoElement,
    ParentElement, Pixels, Point, RenderOnce, SharedString, StyleRefinement, Styled, Task,
    UniformListDecoration, Window, canvas, div, fill, point, prelude::*, px, size, uniform_list,
};
use mk_theme::motion::gsap;
use mk_theme::{Radius, Rgba, Theme, rgb};

use crate::button::ClickFn;
use crate::focus;
use crate::motion::{self, Enter, RollingText, Stagger, elevation, reduced_motion, request_frame};
use crate::scroll_area::Scrollbar;
use mk_icons::{Icon, icon, icon_at};

pub use gpui::UniformListScrollHandle;

// ---------------------------------------------------------------------------------------------
// VirtualList
// ---------------------------------------------------------------------------------------------

/// The position pill enters from `x 8` in `250 ms` `power2.out` (`virtual-list/engine.ts:358`).
const PILL_ENTER_DURATION: Duration = Duration::from_millis(250);
/// It hides `900 ms` after the last scroll (`virtual-list/engine.ts:362`).
const PILL_HOLD_DURATION: Duration = Duration::from_millis(900);
/// It leaves to `x 8` in `300 ms` `power2.in` (`virtual-list/engine.ts:345`).
const PILL_EXIT_DURATION: Duration = Duration::from_millis(300);
const PILL_WAKEUP_DURATION: Duration = Duration::from_millis(950);
/// Horizontal travel of the pill's entrance and exit, px.
const PILL_SHIFT_PX: f32 = 8.0;
/// The pill shows only for lists of at least 40 items (`virtual-list/engine.ts:350`).
const PILL_MIN_ITEMS: usize = 40;
/// Approximate pill height (11 px text, 4 px padding, 1 px border) for its scroll-track room.
const PILL_HEIGHT_PX: f32 = 24.0;
const DEFAULT_END_LABEL: &str = "No hay más elementos";

type RowRenderer = Box<dyn Fn(Range<usize>, &mut Window, &mut App) -> Vec<AnyElement> + 'static>;
type EndReachedFn = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

fn resolve_list_theme(explicit: Option<Theme>, window: &Window) -> Theme {
    if let Some(t) = explicit {
        return t;
    }
    if window.text_style().color.l < 0.5 {
        Theme::light()
    } else {
        Theme::dark()
    }
}

/// Where the floating position pill is at `at`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PillPose {
    /// Horizontal offset from its place, px (positive: to the right).
    x: f32,
    opacity: f32,
    /// Whether it is entering or leaving (frames needed).
    running: bool,
    /// Whether it is leaving.
    exiting: bool,
}

/// The position pill's pose at `at`, or `None` when it is hidden: it enters from `x 8` in
/// `250 ms` `power2.out`, holds `900 ms` after the last scroll and leaves to `x 8` in `300 ms`
/// `power2.in` (`virtual-list/engine.ts:338-363`; opacity on `e²` where the web clears a blur).
/// Under reduced motion it shows and hides at once.
fn pill_pose_at(
    last_scroll_at: Option<Instant>,
    entered_at: Option<Instant>,
    at: Instant,
) -> Option<PillPose> {
    let scrolled = last_scroll_at?;
    let elapsed = at.saturating_duration_since(scrolled);
    if reduced_motion() {
        return (elapsed < PILL_HOLD_DURATION).then_some(PillPose {
            x: 0.0,
            opacity: 1.0,
            running: false,
            exiting: false,
        });
    }
    if elapsed < PILL_HOLD_DURATION {
        let p = entered_at.map_or(1.0, |t0| motion::progress(t0, PILL_ENTER_DURATION, at));
        let e = gsap::POWER2_OUT.solve(p).clamp(0.0, 1.0);
        return Some(PillPose {
            x: PILL_SHIFT_PX * (1.0 - e),
            opacity: e * e,
            running: p < 1.0,
            exiting: false,
        });
    }
    let exit_elapsed = elapsed - PILL_HOLD_DURATION;
    if exit_elapsed >= PILL_EXIT_DURATION {
        return None;
    }
    let p = exit_elapsed.as_secs_f32() / PILL_EXIT_DURATION.as_secs_f32();
    let e = gsap::POWER2_IN.solve(p).clamp(0.0, 1.0);
    Some(PillPose {
        x: PILL_SHIFT_PX * e,
        opacity: 1.0 - e,
        running: true,
        exiting: true,
    })
}

struct VirtualListUiState {
    last_offset: Option<Point<Pixels>>,
    last_scroll_at: Option<Instant>,
    entered_at: Option<Instant>,
    rolling_top: RollingText,
    hide_gen: u64,
    hide_task: Option<Task<()>>,
    notified_end_count: Option<usize>,
    last_data_count: usize,
}

impl Default for VirtualListUiState {
    fn default() -> Self {
        Self {
            last_offset: None,
            last_scroll_at: None,
            entered_at: None,
            rolling_top: RollingText::new("1")
                .duration(Duration::from_millis(220))
                .stagger(Duration::from_millis(20)),
            hide_gen: 0,
            hide_task: None,
            notified_end_count: None,
            last_data_count: 0,
        }
    }
}

struct VirtualListOverlayDecoration {
    list_id: ElementId,
    state: Entity<VirtualListUiState>,
    theme: Theme,
    data_count: usize,
    show_position_pill: bool,
    loading_more: bool,
    has_more: bool,
    on_end_reached: Option<EndReachedFn>,
}

impl UniformListDecoration for VirtualListOverlayDecoration {
    fn compute(
        &self,
        visible_range: Range<usize>,
        bounds: Bounds<Pixels>,
        scroll_offset: Point<Pixels>,
        item_height: Pixels,
        item_count: usize,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let data_count = self.data_count;

        // Infinite pagination trigger when reaching the last 2 items.
        let end_cb = if self.on_end_reached.is_some()
            && !self.loading_more
            && self.has_more
            && data_count > 0
            && visible_range.end >= data_count.saturating_sub(2)
        {
            self.on_end_reached.clone()
        } else {
            None
        };

        let mut trigger_cb: Option<EndReachedFn> = None;
        let mut pill_el: Option<AnyElement> = None;
        let pill_selector = format!("{}-position-pill", self.list_id);

        let now = motion::now();
        self.state.update(cx, |st, cx| {
            if st.last_data_count != data_count || visible_range.end < data_count.saturating_sub(3)
            {
                st.notified_end_count = None;
            }
            st.last_data_count = data_count;

            if let Some(cb) = end_cb
                && st.notified_end_count != Some(data_count)
            {
                st.notified_end_count = Some(data_count);
                trigger_cb = Some(cb);
            }

            if !self.show_position_pill || data_count < PILL_MIN_ITEMS {
                st.last_offset = Some(scroll_offset);
                #[cfg(test)]
                crate::render_log::note(&pill_selector, false);
                return;
            }

            let top_ix = (visible_range.start + 1).min(data_count);

            let offset_changed = match st.last_offset {
                None => {
                    st.last_offset = Some(scroll_offset);
                    false
                }
                Some(prev) => {
                    let dx = (f32::from(scroll_offset.x) - f32::from(prev.x)).abs();
                    let dy = (f32::from(scroll_offset.y) - f32::from(prev.y)).abs();
                    if dx > 0.5 || dy > 0.5 {
                        st.last_offset = Some(scroll_offset);
                        true
                    } else {
                        false
                    }
                }
            };

            if offset_changed {
                let before = pill_pose_at(st.last_scroll_at, st.entered_at, now);
                st.last_scroll_at = Some(now);
                match before {
                    None => {
                        st.entered_at = Some(now);
                        st.rolling_top.jump_to(top_ix.to_string());
                    }
                    // Scrolling again while it leaves brings it back at once (`engine.ts:359`).
                    Some(pose) if pose.exiting => {
                        st.entered_at = None;
                        st.rolling_top.set(top_ix.to_string());
                    }
                    Some(_) => {
                        st.rolling_top.set(top_ix.to_string());
                    }
                }

                st.hide_gen = st.hide_gen.wrapping_add(1);
                let epoch = st.hide_gen;
                st.hide_task = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(PILL_WAKEUP_DURATION).await;
                    let _ = this.update(cx, |state, cx| {
                        if state.hide_gen == epoch {
                            cx.notify();
                        }
                    });
                }));
            }

            let Some(pose) = pill_pose_at(st.last_scroll_at, st.entered_at, now) else {
                if st.last_scroll_at.is_some() {
                    st.last_scroll_at = None;
                    st.entered_at = None;
                }
                #[cfg(test)]
                crate::render_log::note(&pill_selector, false);
                return;
            };

            // Keep the displayed index fresh while visible.
            st.rolling_top.set(top_ix.to_string());

            let c = self.theme.colors;
            let ty = self.theme.typography;
            let rolling = st
                .rolling_top
                .clone()
                .font_family(ty.ui_family)
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.text)
                .element(window);

            let suffix = format!(" de {data_count}");
            let pill_id = ElementId::NamedChild(
                Box::new(self.list_id.clone()),
                SharedString::new_static("position-pill"),
            );
            let pill_dbg = pill_selector.clone();
            #[cfg(test)]
            crate::render_log::note(&pill_selector, true);

            let card = div()
                .id(pill_id)
                .debug_selector(move || pill_dbg)
                .px(px(10.0))
                .py(px(4.0))
                .rounded(px(Radius::PILL))
                .bg(Rgba {
                    a: 0.94,
                    ..c.surface_2
                })
                .border_1()
                .border_color(c.outline_soft)
                .shadow(elevation::shadow_soft(&self.theme))
                .flex()
                .flex_row()
                .items_center()
                .font_family(ty.ui_family)
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.text)
                .whitespace_nowrap()
                .child(rolling)
                .child(div().whitespace_nowrap().child(suffix));

            if pose.running {
                request_frame(window);
            }
            // It rides down the viewport like a scrollbar thumb (`engine.ts:354-356`).
            let viewport_h = f32::from(bounds.size.height);
            let max_scroll = (item_count as f32 * f32::from(item_height) - viewport_h).max(0.0);
            let room = (viewport_h - PILL_HEIGHT_PX - 16.0).max(0.0);
            let frac = if max_scroll > 0.0 {
                (-f32::from(scroll_offset.y) / max_scroll).clamp(0.0, 1.0)
            } else {
                0.0
            };
            pill_el = Some(
                div()
                    .relative()
                    .left(px(pose.x))
                    .top(px(frac * room))
                    .opacity(pose.opacity)
                    .child(card)
                    .into_any_element(),
            );
        });

        if let Some(cb) = trigger_cb {
            window.defer(cx, move |window, cx| cb(window, cx));
        }

        match pill_el {
            Some(pill) => div()
                .relative()
                .size_full()
                .child(
                    div()
                        .absolute()
                        .top(px(8.0) - scroll_offset.y)
                        .right(px(10.0) + scroll_offset.x)
                        .child(pill),
                )
                .into_any_element(),
            None => div().into_any_element(),
        }
    }
}

/// A scrolling list of `count` rows of one fixed height. Only the rows inside the viewport (plus
/// the scroll offset) are built each frame, so 10 000 rows cost the same as 20. It is `Styled`:
/// give it a definite height (`.h(px(..))` or `.flex_1().min_h_0()`).
///
/// ```ignore
/// VirtualList::new("threads", items.len(), ListRow::HEIGHT, move |range, _, _| {
///     range.map(|ix| ListRow::new(("thread", ix), &theme).title(items[ix].clone()).into_any_element()).collect()
/// })
/// .flex_1()
/// ```
#[derive(IntoElement)]
pub struct VirtualList {
    base: Div,
    id: ElementId,
    count: usize,
    row_height: f32,
    render: RowRenderer,
    scroll: Option<UniformListScrollHandle>,
    enter_from: usize,
    enter_started: Option<Instant>,
    enter_stagger: Stagger,
    theme: Option<Theme>,
    show_position_pill: bool,
    loading_more: bool,
    has_more: bool,
    end_label: Option<SharedString>,
    on_end_reached: Option<EndReachedFn>,
    scrollbar: bool,
}

impl VirtualList {
    pub fn new(
        id: impl Into<ElementId>,
        count: usize,
        row_height: f32,
        render: impl Fn(Range<usize>, &mut Window, &mut App) -> Vec<AnyElement> + 'static,
    ) -> Self {
        Self {
            base: div().min_h_0(),
            id: id.into(),
            count,
            row_height,
            render: Box::new(render),
            scroll: None,
            enter_from: 0,
            enter_started: None,
            enter_stagger: Stagger::FLOW,
            theme: None,
            show_position_pill: false,
            loading_more: false,
            has_more: true,
            end_label: None,
            on_end_reached: None,
            scrollbar: true,
        }
    }

    /// Keeps the scroll position in `handle` (also lets the caller `scroll_to_item`).
    pub fn track_scroll(mut self, handle: UniformListScrollHandle) -> Self {
        self.scroll = Some(handle);
        self
    }

    /// Animates rows from `from_ix` onward with a staggered [`Enter::Rise`] starting at
    /// `started`. With `None` (the default) all rows render statically with 0 frames.
    ///
    /// ```
    /// use gpui::{IntoElement, ParentElement, div};
    /// use mk_ui::{ListRow, VirtualList, motion::now};
    ///
    /// let list = VirtualList::new("rows", 5, ListRow::HEIGHT, |range, _, _| {
    ///     range.map(|ix| div().child(format!("Row {ix}")).into_any_element()).collect()
    /// })
    /// .enter_from(3, Some(now()));
    /// # let _ = list;
    /// ```
    pub fn enter_from(mut self, from_ix: usize, started: Option<Instant>) -> Self {
        self.enter_from = from_ix;
        self.enter_started = started;
        self
    }

    /// Timing of the staggered entrance of new rows (defaults to [`Stagger::FLOW`]).
    pub fn enter_stagger(mut self, stagger: Stagger) -> Self {
        self.enter_stagger = stagger;
        self
    }

    /// Shows the same overlay scrollbar as `ScrollArea` (rails, thumb, drag, track click; it fades
    /// in on hover). `true` by default; `false` for a bare list.
    pub fn scrollbar(mut self, show: bool) -> Self {
        self.scrollbar = show;
        self
    }

    /// Optional [`Theme`] used by the floating position pill and pagination footer.
    pub fn theme(mut self, theme: &Theme) -> Self {
        self.theme = Some(*theme);
        self
    }

    /// Shows a compact floating position pill (`"12 – 20 de 200"`) at the top-right while
    /// scrolling (`false` by default).
    pub fn show_position_pill(mut self, show: bool) -> Self {
        self.show_position_pill = show;
        self
    }

    /// Shows a discrete `"Cargando…"` footer row with [`Spinner`] at the end of the list.
    pub fn loading_more(mut self, loading: bool) -> Self {
        self.loading_more = loading;
        self
    }

    /// Whether more items can be loaded (`true` by default). When `false` (and not loading),
    /// renders [`end_label`](Self::end_label) (`"No hay más elementos"`) at the end of the list.
    pub fn has_more(mut self, has_more: bool) -> Self {
        self.has_more = has_more;
        self
    }

    /// Custom label shown at the end of the list when [`has_more(false)`](Self::has_more).
    pub fn end_label(mut self, label: impl Into<SharedString>) -> Self {
        self.end_label = Some(label.into());
        self
    }

    /// Called when scrolling within 2 items of the end while [`has_more`](Self::has_more) is
    /// `true` and [`loading_more`](Self::loading_more) is `false`.
    pub fn on_end_reached(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_end_reached = Some(Rc::new(f));
        self
    }
}

impl Styled for VirtualList {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for VirtualList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let row_h = self.row_height;
        let render = self.render;
        let enter_from = self.enter_from;
        let enter_started = self.enter_started;
        let enter_stagger = self.enter_stagger;
        let data_count = self.count;
        let show_loading = self.loading_more;
        let end_text = self
            .end_label
            .unwrap_or_else(|| SharedString::new_static(DEFAULT_END_LABEL));
        let show_end = !show_loading && !self.has_more && data_count > 0 && !end_text.is_empty();
        let has_footer = show_loading || show_end;
        let total_count = data_count + usize::from(has_footer);
        let theme = resolve_list_theme(self.theme, window);
        let list_id = self.id.clone();
        let bar_id = self.id.clone();
        let show_scrollbar = self.scrollbar;

        let needs_overlay = self.show_position_pill || self.on_end_reached.is_some();
        let ui_state = needs_overlay.then(|| {
            let state_key = ElementId::NamedChild(
                Box::new(list_id.clone()),
                SharedString::new_static("vl-ui-state"),
            );
            window.use_keyed_state(state_key, cx, |_, _| VirtualListUiState::default())
        });

        if let Some(st_entity) = &ui_state
            && data_count == 0
            && !self.loading_more
            && self.has_more
            && let Some(cb) = self.on_end_reached.clone()
        {
            let should_fire = st_entity.update(cx, |st, _| {
                if st.notified_end_count != Some(0) {
                    st.notified_end_count = Some(0);
                    true
                } else {
                    false
                }
            });
            if should_fire {
                window.defer(cx, move |window, cx| cb(window, cx));
            }
        }

        let footer_id = list_id.clone();
        let footer_end_text = end_text;
        let mut list = uniform_list(self.id, total_count, move |range, window, cx| {
            let start_ix = range.start;
            let active_start = enter_started.filter(|_| !reduced_motion());
            let now_ts = active_start.map(|_| motion::now());
            let data_end = range.end.min(data_count);
            let mut out = if range.start < data_end {
                render(range.start..data_end, window, cx)
                    .into_iter()
                    .enumerate()
                    // Every row gets exactly `row_h`, whatever the caller built.
                    .map(|(offset, row)| {
                        let ix = start_ix + offset;
                        if let (Some(started), Some(now_ts)) = (active_start, now_ts)
                            && ix >= enter_from
                        {
                            let rel = ix - enter_from;
                            let elapsed = now_ts.saturating_duration_since(started);
                            if !enter_stagger.is_done(elapsed, rel + 1) {
                                return motion::enter_with(
                                    row,
                                    Enter::Rise,
                                    None,
                                    rel,
                                    enter_stagger,
                                    Some(started),
                                )
                                .w_full()
                                .h(px(row_h))
                                .flex_none();
                            }
                        }
                        div().w_full().h(px(row_h)).flex_none().child(row)
                    })
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            };

            if has_footer && range.end > data_count {
                let c = theme.colors;
                let ty = theme.typography;
                let footer_row = if show_loading {
                    let sel = format!("{footer_id}-loading-more");
                    div()
                        .id(ElementId::NamedChild(
                            Box::new(footer_id.clone()),
                            SharedString::new_static("loading-more"),
                        ))
                        .debug_selector(move || sel)
                        .w_full()
                        .h(px(row_h))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .gap(px(8.0))
                        .font_family(ty.ui_family)
                        .text_size(px(ty.ui_size_sm))
                        .text_color(c.muted)
                        .child(Spinner::new(c.accent))
                        .child(div().whitespace_nowrap().child("Cargando…"))
                } else {
                    let sel = format!("{footer_id}-end-label");
                    div()
                        .id(ElementId::NamedChild(
                            Box::new(footer_id.clone()),
                            SharedString::new_static("end-label"),
                        ))
                        .debug_selector(move || sel)
                        .w_full()
                        .h(px(row_h))
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(ty.ui_family)
                        .text_size(px(ty.ui_size_sm))
                        .text_color(c.muted)
                        .child(div().whitespace_nowrap().child(footer_end_text.clone()))
                };
                out.push(div().w_full().h(px(row_h)).flex_none().child(footer_row));
            }

            out
        })
        .size_full();

        if let Some(state) = ui_state {
            list = list.with_decoration(VirtualListOverlayDecoration {
                list_id,
                state,
                theme,
                data_count,
                show_position_pill: self.show_position_pill,
                loading_more: self.loading_more,
                has_more: self.has_more,
                on_end_reached: self.on_end_reached,
            });
        }

        let scroll_handle = match self.scroll {
            Some(h) => h,
            None => {
                let key = ElementId::NamedChild(
                    Box::new(bar_id.clone()),
                    SharedString::new_static("vl-scroll-handle"),
                );
                window
                    .use_keyed_state(key, cx, |_, _| UniformListScrollHandle::new())
                    .read(cx)
                    .clone()
            }
        };
        let bar = show_scrollbar.then(|| {
            Scrollbar::new(
                ElementId::NamedChild(Box::new(bar_id), SharedString::new_static("vl-scrollbar")),
                &theme,
                scroll_handle.0.borrow().base_handle.clone(),
            )
        });
        let list = list.track_scroll(scroll_handle);
        self.base.relative().child(list).children(bar)
    }
}

// ---------------------------------------------------------------------------------------------
// Status
// ---------------------------------------------------------------------------------------------

/// Lifecycle of a row (a job, a thread, a task), drawn by [`StatusGlyph`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowStatus {
    /// Running: animated bars (accent, it is progress).
    Working,
    /// Needs the user: amber dots.
    Waiting,
    /// Finished fine: check.
    Done,
    /// Failed: alert mark in `error`.
    Error,
}

/// The 16 px status mark of a row.
///
/// ```ignore
/// StatusGlyph::new(&theme, RowStatus::Done)
/// ```
#[derive(IntoElement)]
pub struct StatusGlyph {
    theme: Theme,
    status: RowStatus,
}

impl StatusGlyph {
    pub fn new(theme: &Theme, status: RowStatus) -> Self {
        Self {
            theme: *theme,
            status,
        }
    }
}

impl RenderOnce for StatusGlyph {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let t = self.theme;
        match self.status {
            RowStatus::Working => Spinner::new(t.colors.accent).into_any_element(),
            RowStatus::Waiting => {
                icon(Icon::Dots, 16.0, rgb(t.terminal.ansi[3])).into_any_element()
            }
            RowStatus::Done => icon(Icon::Check, 16.0, rgb(t.terminal.ansi[2])).into_any_element(),
            RowStatus::Error => icon(Icon::Alert, 16.0, t.colors.error).into_any_element(),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Spinner
// ---------------------------------------------------------------------------------------------

const SPIN_FRAME_MS: u64 = 110;
/// Bar heights (px) of the wave; each bar reads the pattern at a different phase.
const WAVE: [f32; 6] = [3.0, 5.0, 8.0, 12.0, 8.0, 5.0];

/// One shared start for every spinner, so they ripple in step.
static SPIN_EPOCH: OnceLock<Instant> = OnceLock::new();

/// Wave frame of the spinners at `at` (one every 110 ms).
fn spinner_frame_at(at: Instant) -> u64 {
    let epoch = *SPIN_EPOCH.get_or_init(|| at);
    at.saturating_duration_since(epoch).as_millis() as u64 / SPIN_FRAME_MS
}

/// Heights (px) of the five bars at animation `frame`.
pub(crate) fn spinner_heights(frame: u64) -> [f32; 5] {
    let mut out = [0.0; 5];
    for (i, h) in out.iter_mut().enumerate() {
        *h = WAVE[(frame as usize + i) % WAVE.len()];
    }
    out
}

/// "Shark bars" spinner: five vertical bars of different height that ripple, like the logo.
///
/// It only animates while it is actually painted: each paint asks for the next frame through
/// [`motion::request_frame`] (counted), so a spinner that scrolls out of a [`VirtualList`], sits
/// in a hidden tab or in a minimised window stops costing anything by itself. Time comes from
/// [`motion::now`]. With reduced motion it shows one still frame and asks for nothing.
///
/// ```ignore
/// Spinner::new(theme.colors.accent)
/// ```
#[derive(IntoElement)]
pub struct Spinner {
    color: Rgba,
}

impl Spinner {
    pub fn new(color: Rgba) -> Self {
        Self { color }
    }
}

impl RenderOnce for Spinner {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let color = self.color;
        div().size(px(16.0)).flex_none().child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    let animate = !reduced_motion();
                    let frame = if animate {
                        spinner_frame_at(motion::now())
                    } else {
                        3
                    };
                    // 5 bars x 2 px + 4 gaps x 1 px = 14 px, centered in 16.
                    let x0 = bounds.origin.x + px(1.0);
                    let cy = bounds.origin.y + bounds.size.height / 2.0;
                    for (i, h) in spinner_heights(frame).into_iter().enumerate() {
                        let x = x0 + px(3.0 * i as f32);
                        let top = cy - px(h / 2.0).floor();
                        window.paint_quad(fill(
                            gpui::Bounds::new(point(x, top), size(px(2.0), px(h))),
                            color,
                        ));
                    }
                    if animate {
                        request_frame(window);
                    }
                },
            )
            .size_full(),
        )
    }
}

// ---------------------------------------------------------------------------------------------
// ListRow
// ---------------------------------------------------------------------------------------------

/// A row of a thread / job / project list: leading icon or status, title with an optional
/// subtitle, and trailing meta ("opus-5.5 49m").
///
/// ```ignore
/// ListRow::new(("job", 0), &theme)
///     .title("Refactor del parser")
///     .subtitle("kit · feat/lists")
///     .meta("opus-5.5 49m")
///     .status(RowStatus::Working)
///     .selected(true)
/// ```
type HoverFn = Box<dyn Fn(bool, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct ListRow {
    id: ElementId,
    theme: Theme,
    icon: Option<Icon>,
    brand: Option<SharedString>,
    title: SharedString,
    subtitle: Option<SharedString>,
    meta: Option<SharedString>,
    status: Option<RowStatus>,
    selected: bool,
    glass: bool,
    focusable: bool,
    on_click: Option<ClickFn>,
    on_hover: Option<HoverFn>,
}

impl ListRow {
    /// Fixed row height in px; pass it to [`VirtualList::new`].
    pub const HEIGHT: f32 = 44.0;

    pub fn new(id: impl Into<ElementId>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            icon: None,
            brand: None,
            title: SharedString::default(),
            subtitle: None,
            meta: None,
            status: None,
            selected: false,
            glass: false,
            focusable: true,
            on_click: None,
            on_hover: None,
        }
    }

    /// Keyboard focus (tab stop + ring; `Enter` / `Space` click it). On by default; a row
    /// without `on_click` is never focusable.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// The pointer entered (`true`) or left (`false`) the row. Drive hover-only affordances from
    /// state set here rather than from group-hover styles.
    pub fn on_hover(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Some(Box::new(f));
        self
    }

    /// The row sits on a glass surface: hover / selected pills are translucent (white 8 / 12 %)
    /// so the blurred backdrop shows through.
    pub fn glass(mut self, glass: bool) -> Self {
        self.glass = glass;
        self
    }

    /// Leading brand mark: the asset path of any 16 px svg your `AssetSource` serves, for example
    /// `"icons/brands/rust.svg"` (replaces [`ListRow::icon`]).
    pub fn brand(mut self, asset_path: impl Into<SharedString>) -> Self {
        self.brand = Some(asset_path.into());
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = title.into();
        self
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Right-aligned muted text.
    pub fn meta(mut self, meta: impl Into<SharedString>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    /// Status glyph; replaces the icon when both are set.
    pub fn status(mut self, status: RowStatus) -> Self {
        self.status = Some(status);
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }
}

impl RenderOnce for ListRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let theme = self.theme;
        let fg_title = if self.selected && !self.glass {
            theme.on_selected()
        } else {
            c.text
        };
        let fg_muted = if self.selected && !self.glass {
            theme.on_selected()
        } else {
            c.muted
        };
        let lead: Option<AnyElement> = match (self.status, self.brand, self.icon) {
            (Some(s), _, _) => Some(StatusGlyph::new(&theme, s).into_any_element()),
            (None, Some(path), _) => Some(icon_at(path, 16.0, fg_muted).into_any_element()),
            (None, None, Some(i)) => Some(icon(i, 16.0, fg_muted).into_any_element()),
            (None, None, None) => None,
        };
        let focus = (self.focusable && self.on_click.is_some())
            .then(|| focus::handle(window, cx, &self.id));
        let id = self.id;
        let mut el = div()
            .id(id.clone())
            .block_mouse_except_scroll()
            .w_full()
            .h(px(Self::HEIGHT - 4.0))
            .my(px(2.0))
            .px(px(10.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .rounded(px(Radius::PILL))
            .font_family(ty.ui_family)
            .when(self.selected, |d| {
                d.bg(if self.glass {
                    crate::glass_selected(&theme)
                } else {
                    theme.selected_fill().into()
                })
            })
            .when(!self.selected, |d| {
                let hover: gpui::Hsla = if self.glass {
                    crate::glass_hover(&theme)
                } else {
                    crate::state_layer(c.text, c.surface_0, crate::Interaction::Hover).into()
                };
                d.hover(move |s| s.bg(hover))
            })
            .when_some(lead, |d, l| d.child(l))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_size(px(ty.ui_size_md))
                            .text_color(fg_title)
                            .child(self.title),
                    )
                    .when_some(self.subtitle, |d, s| {
                        d.child(
                            div()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .text_size(px(ty.ui_size_sm))
                                .text_color(fg_muted)
                                .child(s),
                        )
                    }),
            )
            .when_some(self.meta, |d, m| {
                d.child(
                    div()
                        .flex_none()
                        .text_size(px(ty.ui_size_sm))
                        .text_color(fg_muted)
                        .child(m),
                )
            });
        if let Some(f) = self.on_hover {
            el = el.on_hover(move |h, w, cx| f(*h, w, cx));
        }
        if let Some(f) = self.on_click {
            el = el.cursor_pointer().on_click(move |e, w, cx| f(e, w, cx));
        }
        focus::wire(el, focus, &id, Radius::PILL, self.theme.focus_ring())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gpui::{Context, Render, ScrollStrategy, TestAppContext};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{self, BoxKind};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{bounds_of, open_window};

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn position_pill_slides_in_from_8px_and_out_with_the_web_timings() {
        let _r = reduced_motion_override(false);
        let t0 = Instant::now();
        assert_eq!(pill_pose_at(None, None, t0), None);
        let start = pill_pose_at(Some(t0), Some(t0), t0).expect("shown");
        assert_eq!((start.x, start.opacity, start.running), (8.0, 0.0, true));
        let held = pill_pose_at(Some(t0), Some(t0), t0 + PILL_ENTER_DURATION).expect("shown");
        assert_eq!((held.x, held.opacity, held.running), (0.0, 1.0, false));
        let leaving =
            pill_pose_at(Some(t0), Some(t0), t0 + Duration::from_millis(1050)).expect("leaving");
        assert!(leaving.exiting && leaving.x > 0.0 && leaving.opacity < 1.0);
        assert_eq!(
            pill_pose_at(Some(t0), Some(t0), t0 + Duration::from_millis(1200)),
            None
        );
        assert_eq!(PILL_ENTER_DURATION.as_millis(), 250);
        assert_eq!(PILL_EXIT_DURATION.as_millis(), 300);

        let _reduced = reduced_motion_override(true);
        let still = pill_pose_at(Some(t0), Some(t0), t0).expect("shown");
        assert!(!still.running && still.opacity == 1.0);
        assert_eq!(
            pill_pose_at(Some(t0), Some(t0), t0 + PILL_HOLD_DURATION),
            None
        );
    }

    #[test]
    fn spinner_frames_step_every_110ms_from_one_epoch() {
        let _ = spinner_frame_at(Instant::now());
        // Well after the shared epoch, whichever test set it.
        let t0 = Instant::now() + Duration::from_secs(10);
        let base = spinner_frame_at(t0);
        let later = spinner_frame_at(t0 + Duration::from_millis(330));
        assert!(later >= base + 3);
    }

    #[test]
    fn spinner_wave_cycles() {
        assert_eq!(spinner_heights(0), spinner_heights(WAVE.len() as u64));
        assert_ne!(spinner_heights(0), spinner_heights(1));
        for f in 0..12 {
            for h in spinner_heights(f) {
                assert!((1.0..=16.0).contains(&h));
            }
        }
    }

    struct ListHost {
        theme: Theme,
        count: usize,
        enter_from: usize,
        enter_started: Option<Instant>,
    }

    impl Render for ListHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let theme = self.theme;
            div().w(px(320.0)).h(px(360.0)).child(
                VirtualList::new(
                    "vl-test",
                    self.count,
                    ListRow::HEIGHT,
                    move |range, _, _| {
                        range
                            .map(|ix| {
                                ListRow::new(("vl-row", ix), &theme)
                                    .title(format!("Row {ix}"))
                                    .into_any_element()
                            })
                            .collect()
                    },
                )
                .enter_from(self.enter_from, self.enter_started)
                .h(px(ListRow::HEIGHT * 6.0)),
            )
        }
    }

    #[gpui::test]
    fn virtual_list_idle_without_enter_from(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_view, vcx) = open_window(cx, |_, _| ListHost {
            theme: Theme::dark(),
            count: 5,
            enter_from: 0,
            enter_started: None,
        });
        assert_idle(vcx);
    }

    #[gpui::test]
    fn virtual_list_new_rows_animate_and_settle_to_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| ListHost {
            theme: Theme::dark(),
            count: 2,
            enter_from: 0,
            enter_started: None,
        });
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.enter_from = h.count;
            h.count += 3;
            h.enter_started = Some(motion::now());
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn virtual_list_reduced_motion_is_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| ListHost {
            theme: Theme::dark(),
            count: 2,
            enter_from: 0,
            enter_started: None,
        });
        assert_idle(vcx);

        view.update(vcx, |h, cx| {
            h.enter_from = h.count;
            h.count += 3;
            h.enter_started = Some(motion::now());
            cx.notify();
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        probe.assert_none("VirtualList under reduced motion");
        assert_idle(vcx);
    }

    struct PillListHost {
        id: &'static str,
        theme: Theme,
        count: usize,
        scroll: UniformListScrollHandle,
        loading_more: bool,
        has_more: bool,
        end_label: Option<SharedString>,
        end_hits: Rc<Cell<usize>>,
        audit_root: bool,
    }

    impl Render for PillListHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let theme = self.theme;
            let hits = self.end_hits.clone();
            let mut vl =
                VirtualList::new(self.id, self.count, ListRow::HEIGHT, move |range, _, _| {
                    range
                        .map(|ix| {
                            ListRow::new(("pill-row", ix), &theme)
                                .title(format!("Elemento {ix}"))
                                .meta(format!("#{ix}"))
                                .into_any_element()
                        })
                        .collect()
                })
                .theme(&theme)
                .track_scroll(self.scroll.clone())
                .show_position_pill(true)
                .loading_more(self.loading_more)
                .has_more(self.has_more)
                .on_end_reached(move |_, _| {
                    hits.set(hits.get() + 1);
                })
                .h(px(ListRow::HEIGHT * 6.0));
            if let Some(label) = &self.end_label {
                vl = vl.end_label(label.clone());
            }
            let box_el = div().w(px(360.0)).h(px(320.0)).p(px(12.0)).child(vl);
            if self.audit_root {
                layout_probe::mark(box_el, BoxKind::Region, "root", false).into_any_element()
            } else {
                box_el.into_any_element()
            }
        }
    }

    #[gpui::test]
    fn position_pill_appears_on_scroll_and_settles_to_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let scroll = UniformListScrollHandle::new();
        let (_view, vcx) = open_window(cx, |_, _| PillListHost {
            id: "vl-pill",
            theme: Theme::dark(),
            count: 200,
            scroll: scroll.clone(),
            loading_more: false,
            has_more: true,
            end_label: None,
            end_hits: Rc::new(Cell::new(0)),
            audit_root: false,
        });

        // Initially hidden and idle.
        assert!(!crate::render_log::visible("vl-pill-position-pill"));
        assert_idle(vcx);

        // Scroll down via scroll_handle: pill slides in from x 8 (250 ms) + RollingText.
        scroll.scroll_to_item(40, ScrollStrategy::Top);
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "pill entrance should request frames");
        assert!(crate::render_log::visible("vl-pill-position-pill"));
        let pill_bounds =
            bounds_of(vcx, "vl-pill-position-pill").expect("position pill should appear on scroll");
        assert!(f32::from(pill_bounds.right()) > 200.0);
        // Scrolled 40 of 200 rows: it has ridden down the track like a scrollbar thumb, inside
        // the list (`virtual-list/engine.ts:354-356`).
        let top = f32::from(pill_bounds.top());
        assert!(top > 12.0 + 8.0 + 1.0, "top={top}");
        assert!(top + 24.0 < 12.0 + ListRow::HEIGHT * 6.0, "top={top}");

        // Settle entrance + RollingText (~300 ms): pill holds quietly with 0 frames.
        settle(vcx);
        assert!(crate::render_log::visible("vl-pill-position-pill"));
        assert_idle(vcx);

        // Wake-up timer fires at 950 ms (settle already advanced ~300 ms) and fades opacity to 0.
        advance(ms(650));
        vcx.executor().advance_clock(ms(950));
        vcx.run_until_parked();
        let exit_probe = FrameProbe::start();
        render_frame(vcx);
        assert!(exit_probe.requested() > 0, "pill fade-out should animate");
        settle(vcx);
        assert!(
            !crate::render_log::visible("vl-pill-position-pill"),
            "pill should hide after exit fade"
        );
        assert_idle(vcx);
    }

    #[gpui::test]
    fn position_pill_reduced_motion_requests_zero_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let scroll = UniformListScrollHandle::new();
        let (_view, vcx) = open_window(cx, |_, _| PillListHost {
            id: "vl-pill-rm",
            theme: Theme::dark(),
            count: 200,
            scroll: scroll.clone(),
            loading_more: false,
            has_more: true,
            end_label: None,
            end_hits: Rc::new(Cell::new(0)),
            audit_root: false,
        });
        assert!(!crate::render_log::visible("vl-pill-rm-position-pill"));
        assert_idle(vcx);

        scroll.scroll_to_item(30, ScrollStrategy::Top);
        let probe = FrameProbe::start();
        render_frame(vcx);
        probe.assert_none("position pill under reduced motion");
        assert!(crate::render_log::visible("vl-pill-rm-position-pill"));
        assert_idle(vcx);

        advance(ms(950));
        vcx.executor().advance_clock(ms(950));
        vcx.run_until_parked();
        let hide_probe = FrameProbe::start();
        render_frame(vcx);
        hide_probe.assert_none("position pill hide under reduced motion");
        assert!(!crate::render_log::visible("vl-pill-rm-position-pill"));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn infinite_pagination_notifies_on_end_and_renders_footer_states(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let scroll = UniformListScrollHandle::new();
        let hits = Rc::new(Cell::new(0));
        let (view, vcx) = open_window(cx, |_, _| PillListHost {
            id: "vl-page",
            theme: Theme::dark(),
            count: 20,
            scroll: scroll.clone(),
            loading_more: false,
            has_more: true,
            end_label: None,
            end_hits: hits.clone(),
            audit_root: false,
        });
        assert_eq!(hits.get(), 0);

        // Scroll to the bottom: notifies once.
        scroll.scroll_to_item(19, ScrollStrategy::Bottom);
        render_frame(vcx);
        assert_eq!(hits.get(), 1);
        render_frame(vcx);
        assert_eq!(hits.get(), 1, "must not spam on_end_reached on same count");

        // Loading state shows discrete "Cargando…" footer row.
        view.update(vcx, |h, cx| {
            h.loading_more = true;
            cx.notify();
        });
        render_frame(vcx);
        scroll.scroll_to_item(20, ScrollStrategy::Bottom);
        render_frame(vcx);
        assert!(bounds_of(vcx, "vl-page-loading-more").is_some());

        // End of list shows end_label and settles cleanly to 0 frames.
        view.update(vcx, |h, cx| {
            h.loading_more = false;
            h.has_more = false;
            h.end_label = Some(SharedString::new_static("Fin del catálogo"));
            cx.notify();
        });
        render_frame(vcx);
        scroll.scroll_to_item(20, ScrollStrategy::Bottom);
        render_frame(vcx);
        assert!(bounds_of(vcx, "vl-page-end-label").is_some());
        assert_idle(vcx);
    }

    #[gpui::test]
    fn virtual_list_pill_and_end_label_pass_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let scroll = UniformListScrollHandle::new();
        let (_view, vcx) = open_window(cx, |_, _| PillListHost {
            id: "vl-audit",
            theme: Theme::dark(),
            // The pill shows only for 40 items or more (`virtual-list/engine.ts:350`).
            count: 60,
            scroll: scroll.clone(),
            loading_more: false,
            has_more: false,
            end_label: None,
            end_hits: Rc::new(Cell::new(0)),
            audit_root: true,
        });

        scroll.scroll_to_item(59, ScrollStrategy::Bottom);
        render_frame(vcx);
        settle(vcx);

        let at = |s: &str| s.to_string();
        // While the floating pill is visible, verify all text boxes (digits, suffix, rows, end label).
        assert!(crate::render_log::visible("vl-audit-position-pill"));
        let pill_frame = measure(vcx, 480.0, 380.0);
        let mut pill_bad = Vec::new();
        check_texts(&at, &pill_frame.texts, true, &mut pill_bad);
        assert!(
            pill_bad.is_empty(),
            "VirtualList pill text issues: {pill_bad:?}"
        );

        // Once the overlay pill fades away, the resting list + end_label passes full scene audit.
        advance(ms(1000));
        settle(vcx);
        assert!(!crate::render_log::visible("vl-audit-position-pill"));
        assert_idle(vcx);

        let frame = measure(vcx, 480.0, 380.0);
        let mut bad = Vec::new();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &[], &mut bad);
        assert!(bad.is_empty(), "VirtualList layout issues: {bad:?}");
    }
}
