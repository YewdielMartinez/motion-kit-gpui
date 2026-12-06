//! `DrilldownMenu`: a hierarchical action menu that shows one level at a time
//! (`components/drilldown-menu/` on the web).
//!
//! The root is an inline `surface_1` panel (12 px padding, 28 px corners, up to 416 px wide,
//! `drilldown-menu.css:2-17`). The header holds a 36 px round back button and the current level
//! heading (`:20-45`); under it the breadcrumb shows `label / ancestor / current` in muted 12 px
//! text (`:54-78`). One level is live at a time: entering or leaving slides the level in from
//! ±28 px over 360 ms on `SIGNATURE`, the header and breadcrumb drop in from −6 px on `POP` over
//! 300 ms, and the children follow from ±12 px every 35 ms on `SWATCH_LIGHT` after 40 ms
//! (`drilldown-menu/engine.ts:227-229`). The panel's height is tweened over 360 ms on `SIGNATURE`
//! (`:230-233`). GPUI has no per-element blur, so the web's 6 px blur is compensated with opacity
//! on the same curves, and the height starts animating from the measured previous height.
//!
//! The highlight behind the hovered / keyboard row is a [`SlideIndicator`] with `SWATCH` over
//! 350 ms (`engine.ts:124-131`), painted as `surface_3` at `--mk-radius-lg` (24 px) behind the
//! 18 px rows. A highlighted row grows to `--mk-radius-xl` (32 px) on `PLAYFUL` over 300 ms and
//! its chevron nudges 3 px right on `SWATCH` over 350 ms (`drilldown-menu.css:104-120`).
//!
//! # Keyboard & accessibility
//!
//! | Key | Action |
//! |---|---|
//! | `↓` / `↑` | Previous / next enabled item, wrapping |
//! | `Home` / `End` | First / last enabled item |
//! | `Enter` / `Space` | Open a focused branch or choose a leaf action |
//! | `→` | Open a focused branch |
//! | `←` / `Esc` | Return one level and focus the branch you came from |
//!
//! Only the highlighted row (or the first enabled one) is a tab stop (roving tabindex); the back
//! button and every breadcrumb are normal tab stops. An empty or all-disabled level keeps the menu
//! itself focusable so `←` / `Esc` still work (`engine.ts:139-150`, `:292-317`). At the root
//! `←` / `Esc` are not consumed, like the web. Reduced motion shows the final level, height and
//! highlight at once and asks for no animation frames at rest.
//!
//! The web's `open` / `back` / `root` / `setPath` imperative handle maps to controlled state in
//! GPUI: the caller owns [`DrilldownMenu::path`], updates it in [`DrilldownMenu::on_path_change`]
//! and re-renders; an invalid path is truncated to its valid prefix for display. `labels` /
//! `pageIds` / `aria-*` have no GPUI counterpart (this vendored gpui has no accessibility tree),
//! so they are not exposed.
//!
//! ```ignore
//! let menu = DrilldownMenu::new("actions", &theme)
//!     .items(actions)
//!     .path(self.path.clone())
//!     .label("Workspace actions")
//!     .empty_text("No actions available")
//!     .on_path_change({
//!         let this = cx.entity();
//!         move |path, _, cx| this.update(cx, |s, cx| { s.path = path.to_vec(); cx.notify(); })
//!     })
//!     .on_select(|item, path, _, _| println!("{} · {:?}", item.label, path));
//! ```

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ElementId, FocusHandle, FontWeight, IntoElement, RenderOnce, Rgba,
    SharedString, Window, canvas, div, prelude::*, px,
};
use mk_icons::{Icon, Rotation, icon, icon_rotated};
use mk_theme::{Radius, Theme, motion::ease};

use crate::focus;
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{self, IndicatorMotion, SlideIndicator, Tween, ring_pulse};
use crate::press_wiring::{ButtonRoot, Press};

/// Panel padding (`drilldown-menu.css:12`).
const ROOT_PADDING: f32 = 12.0;
/// Panel corner radius (`drilldown-menu.css:4`, `28px`).
const ROOT_RADIUS: f32 = 28.0;
/// Panel maximum width (`drilldown-menu.css:9`, `26rem`).
const MAX_WIDTH: f32 = 416.0;
/// Item / viewport corner radius (`drilldown-menu.css:5`, `18px`).
const ITEM_RADIUS: f32 = 18.0;
/// Gap between rows (`drilldown-menu.css:90`, `gap: 6px`).
const ROW_GAP: f32 = 6.0;
/// Row minimum height (`drilldown-menu.css:97`, `58px`).
const ROW_MIN_HEIGHT: f32 = 58.0;
/// Row padding (`drilldown-menu.css:98`, `13px 15px`).
const ROW_PAD_X: f32 = 15.0;
const ROW_PAD_Y: f32 = 13.0;
/// Row label size (`drilldown-menu.css:104`, `0.9rem`) and line height (`:105`, `1.4`).
const ROW_FONT_SIZE: f32 = 14.4;
const ROW_LINE_HEIGHT: f32 = 20.16;
/// Row description size (`drilldown-menu.css:117`, `0.8rem`).
const DESC_FONT_SIZE: f32 = 12.8;
const DESC_LINE_HEIGHT: f32 = 17.92;
/// Space between the row text and its chevron (`drilldown-menu.css:96`, `gap: 18px`).
const ROW_CONTENT_GAP: f32 = 18.0;
/// Gap between a label and its description (`drilldown-menu.css:116`, `gap: 3px`).
const TEXT_GAP: f32 = 3.0;
/// Muted chevron size (`engine.ts:92`, 18 px SVG).
const CHEVRON_SIZE: f32 = 18.0;
/// Chevron nudge while the row is highlighted (`drilldown-menu.css:120`, `translateX(3px)`).
const CHEVRON_NUDGE: f32 = 3.0;
/// Highlight fill corner radius (`drilldown-menu.css:89`, `--mk-radius-lg`).
const HIGHLIGHT_RADIUS: f32 = Radius::LG;
/// Row corner radius while highlighted (`drilldown-menu.css:112`, `--mk-radius-xl`).
const ROW_RADIUS_ACTIVE: f32 = Radius::XL;
/// Disabled row opacity (`drilldown-menu.css:114`, `0.42`).
const ROW_DISABLED_OPACITY: f32 = 0.42;
/// Text alpha of the row's hover / focus fill (`drilldown-menu.css:112`, `3%`).
const ROW_HOVER_ALPHA: f32 = 0.03;
/// Header minimum height (`drilldown-menu.css:22`, `48px`) and padding (`:24`, `4px 10px`).
const HEADER_MIN_HEIGHT: f32 = 48.0;
const HEADER_PAD_X: f32 = 10.0;
const HEADER_PAD_Y: f32 = 4.0;
/// Header gap (`drilldown-menu.css:21`, `gap: 8px`).
const HEADER_GAP: f32 = 8.0;
/// Back button box (`drilldown-menu.css:41-42`, `36px`).
const BACK_SIZE: f32 = 36.0;
const BACK_ICON: f32 = 18.0;
/// Heading size (`drilldown-menu.css:31`, `1.1rem`).
const HEADING_SIZE: f32 = 17.6;
/// Breadcrumb text size (`drilldown-menu.css:64`, `0.75rem`) and line height (`:65`, `1.5`).
const CRUMB_FONT_SIZE: f32 = 12.0;
const CRUMB_LINE_HEIGHT: f32 = 18.0;
/// Breadcrumb padding (`drilldown-menu.css:62`, `0 12px 12px`) and gap (`:61`, `4px`).
const CRUMB_PAD_X: f32 = 12.0;
const CRUMB_PAD_BOTTOM: f32 = 12.0;
const CRUMB_GAP: f32 = 4.0;
/// Breadcrumb button padding / radius (`drilldown-menu.css:73-74`, `2px`, `4px`).
const CRUMB_RADIUS: f32 = 4.0;
/// Empty level text (`drilldown-menu.css:121`, `0.875rem`, `padding: 24px 16px`).
const EMPTY_FONT_SIZE: f32 = 14.0;
const EMPTY_PAD_X: f32 = 16.0;
const EMPTY_PAD_Y: f32 = 24.0;

/// Level slide: `x ±28` on `SIGNATURE` over 360 ms (`engine.ts:227`).
pub const LEVEL_OFFSET: f32 = 28.0;
pub const LEVEL_DURATION: Duration = Duration::from_millis(360);
/// Header / breadcrumb entrance: `y −6`, opacity .3 → 1, 300 ms `POP` (`engine.ts:228`).
const HEADER_OFFSET: f32 = 6.0;
const HEADER_DURATION: Duration = Duration::from_millis(300);
/// Children: `x ±12`, 300 ms `SWATCH_LIGHT`, staggered 35 ms from 40 ms (`engine.ts:229`).
pub const CHILD_OFFSET: f32 = 12.0;
pub const CHILD_DURATION: Duration = Duration::from_millis(300);
pub const CHILD_STAGGER: Duration = Duration::from_millis(35);
pub const CHILD_DELAY: Duration = Duration::from_millis(40);
/// Animated viewport height: 360 ms `SIGNATURE` (`engine.ts:230-233`).
pub const HEIGHT_DURATION: Duration = Duration::from_millis(360);
/// Sliding highlight: 350 ms `SWATCH` (`engine.ts:130`).
pub const HIGHLIGHT_DURATION: Duration = Duration::from_millis(350);
/// Highlight row radius: 300 ms `PLAYFUL` (`drilldown-menu.css:106`).
const ROW_RADIUS_DURATION: Duration = Duration::from_millis(300);
/// Highlight chevron nudge: 350 ms `SWATCH` (`drilldown-menu.css:119`).
const CHEVRON_DURATION: Duration = Duration::from_millis(350);

type PathFn = Rc<dyn Fn(&[SharedString], &mut Window, &mut App) + 'static>;
type SelectFn = Rc<dyn Fn(&DrilldownItem, &[SharedString], &mut Window, &mut App) + 'static>;

/// One entry of a [`DrilldownMenu`]. A `children` list (even an empty one) marks a branch; an item
/// without children is an action (`drilldown-menu/engine.ts:6-15`). IDs are unique among siblings.
#[derive(Clone, Debug, PartialEq)]
pub struct DrilldownItem {
    /// Unique among siblings; IDs form the navigation path.
    pub id: SharedString,
    pub label: SharedString,
    pub description: Option<SharedString>,
    pub disabled: bool,
    /// `Some` marks a branch; `Some(vec![])` opens an empty level.
    pub children: Option<Vec<DrilldownItem>>,
}

impl DrilldownItem {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            disabled: false,
            children: None,
        }
    }

    /// Secondary muted line under the label.
    #[must_use]
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Turns the item into a branch. An empty iterator makes an empty level.
    #[must_use]
    pub fn children(mut self, children: impl IntoIterator<Item = DrilldownItem>) -> Self {
        self.children = Some(children.into_iter().collect());
        self
    }

    fn is_branch(&self) -> bool {
        self.children.is_some()
    }
}

#[derive(Clone, Debug, Default)]
struct Level {
    path: Vec<SharedString>,
    /// Labels of the branches on the path (root excluded).
    ancestors: Vec<SharedString>,
    items: Vec<DrilldownItem>,
}

/// Truncates `requested` to the first valid branch path and returns that level
/// (`engine.ts:110-121`: missing, disabled and leaf IDs stop the walk).
fn resolve_level(items: &[DrilldownItem], requested: &[SharedString]) -> Level {
    let mut valid = Vec::with_capacity(requested.len());
    let mut ancestors = Vec::with_capacity(requested.len());
    let mut current = items;
    for id in requested {
        let Some(item) = current.iter().find(|item| item.id == *id) else {
            break;
        };
        if item.disabled {
            break;
        }
        let Some(children) = &item.children else {
            break;
        };
        valid.push(id.clone());
        ancestors.push(item.label.clone());
        current = children;
    }
    Level {
        path: valid,
        ancestors,
        items: current.to_vec(),
    }
}

#[derive(Clone, Copy, Debug)]
struct LevelAnim {
    start: Instant,
    direction: f32,
}

impl LevelAnim {
    /// `(x offset, opacity)` of the live level (`engine.ts:227`; opacity stands in for the blur).
    fn level_pose_at(self, at: Instant) -> (f32, f32) {
        let p = motion::progress(self.start, LEVEL_DURATION, at);
        let e = ease::SIGNATURE.solve(p).clamp(0.0, 1.0);
        (LEVEL_OFFSET * self.direction * (1.0 - e), e)
    }

    /// `(y offset, opacity)` of the header and breadcrumb (`engine.ts:228`).
    fn header_pose_at(self, at: Instant) -> (f32, f32) {
        let p = motion::progress(self.start, HEADER_DURATION, at);
        let e = ease::POP.solve(p);
        (-HEADER_OFFSET * (1.0 - e), (0.3 + 0.7 * e).clamp(0.0, 1.0))
    }

    /// `(x offset, opacity)` of child `index` (`engine.ts:229`): starts at `CHILD_DELAY` and
    /// every following child starts `CHILD_STAGGER` later.
    fn child_pose_at(self, index: usize, at: Instant) -> (f32, f32) {
        let delay = CHILD_DELAY + CHILD_STAGGER * index as u32;
        let start = self.start + delay;
        if at <= start {
            return (CHILD_OFFSET * self.direction, 0.0);
        }
        let p = motion::progress(start, CHILD_DURATION, at);
        let e = ease::SWATCH_LIGHT.solve(p).clamp(0.0, 1.0);
        (CHILD_OFFSET * self.direction * (1.0 - e), e)
    }

    fn running_at(self, len: usize, at: Instant) -> bool {
        let children = if len == 0 {
            Duration::ZERO
        } else {
            CHILD_DELAY + CHILD_STAGGER * (len.saturating_sub(1) as u32) + CHILD_DURATION
        };
        let total = LEVEL_DURATION.max(HEADER_DURATION).max(children);
        at.saturating_duration_since(self.start) < total
    }
}

struct DrilldownState {
    initialized: bool,
    last_path: Vec<SharedString>,
    last_items: Vec<DrilldownItem>,
    anim: Option<LevelAnim>,
    height: Tween<f32>,
    height_ready: bool,
    height_pending: bool,
    highlight: Option<SharedString>,
    chosen: Option<SharedString>,
    ring_at: Option<Instant>,
    arrow: Tween<f32>,
    row_radius: Tween<f32>,
    pending_focus: Option<Option<SharedString>>,
    indicator: SlideIndicator,
}

impl DrilldownState {
    fn new() -> Self {
        Self {
            initialized: false,
            last_path: Vec::new(),
            last_items: Vec::new(),
            anim: None,
            height: Tween::new(0.0),
            height_ready: false,
            height_pending: true,
            highlight: None,
            chosen: None,
            ring_at: None,
            arrow: Tween::new(0.0),
            row_radius: Tween::new(ITEM_RADIUS),
            pending_focus: None,
            indicator: SlideIndicator::with_motion(IndicatorMotion::Tween {
                duration: HIGHLIGHT_DURATION,
                ease: ease::SWATCH,
            }),
        }
    }
}

/// A hierarchical action menu. See the [module docs](crate::drilldown_menu).
#[derive(IntoElement)]
pub struct DrilldownMenu {
    id: SharedString,
    theme: Theme,
    items: Vec<DrilldownItem>,
    path: Vec<SharedString>,
    label: SharedString,
    empty_text: SharedString,
    width: Option<f32>,
    on_path_change: Option<PathFn>,
    on_select: Option<SelectFn>,
}

impl DrilldownMenu {
    pub fn new(id: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            items: Vec::new(),
            path: Vec::new(),
            label: "Actions".into(),
            empty_text: "No actions available".into(),
            width: None,
            on_path_change: None,
            on_select: None,
        }
    }

    /// Root items (`drilldown-menu.ts` `items`, default empty).
    pub fn items(mut self, items: impl IntoIterator<Item = DrilldownItem>) -> Self {
        self.items = items.into_iter().collect();
        self
    }

    /// Branch path from the root; the caller owns it and updates it in
    /// [`DrilldownMenu::on_path_change`]. Invalid prefixes are truncated for display.
    pub fn path(mut self, path: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.path = path.into_iter().map(Into::into).collect();
        self
    }

    /// Root heading / accessible name (`label`, default `"Actions"`).
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    /// Text of an empty level (`emptyText`, default `"No actions available"`).
    pub fn empty_text(mut self, text: impl Into<SharedString>) -> Self {
        self.empty_text = text.into();
        self
    }

    /// Fixed width in px (clamped to the web's 416 px maximum). Without it the panel fills its
    /// parent up to that maximum.
    #[must_use]
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width.clamp(0.0, MAX_WIDTH));
        self
    }

    /// Called with the next branch path after a navigation (`engine.ts:240-264`).
    pub fn on_path_change(
        mut self,
        f: impl Fn(&[SharedString], &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_path_change = Some(Rc::new(f));
        self
    }

    /// Called with a chosen leaf action and its full path (including the leaf).
    pub fn on_select(
        mut self,
        f: impl Fn(&DrilldownItem, &[SharedString], &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    fn row_id(&self, item: &DrilldownItem) -> ElementId {
        ElementId::Name(SharedString::from(format!("{}-item-{}", self.id, item.id)))
    }
}

fn named(id: &SharedString, suffix: &str) -> ElementId {
    ElementId::Name(SharedString::from(format!("{id}-{suffix}")))
}

fn branch_path(path: &[SharedString], id: &SharedString) -> Vec<SharedString> {
    let mut next = path.to_vec();
    next.push(id.clone());
    next
}

fn path_without_last(path: &[SharedString]) -> Vec<SharedString> {
    path.get(..path.len().saturating_sub(1))
        .map_or_else(Vec::new, <[SharedString]>::to_vec)
}

impl RenderOnce for DrilldownMenu {
    #[allow(clippy::too_many_lines)]
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let theme = self.theme;
        let c = theme.colors;
        let ty = theme.typography;
        let ring = theme.focus_ring();
        let at = motion::now();
        let level = resolve_level(&self.items, &self.path);
        let count = level.items.len();
        let enabled_ids: Vec<SharedString> = level
            .items
            .iter()
            .filter(|item| !item.disabled)
            .map(|item| item.id.clone())
            .collect();
        let first_enabled = enabled_ids.first().cloned();

        let state_id = named(&self.id, "state");
        let state: gpui::Entity<DrilldownState> =
            window.use_keyed_state(state_id, cx, |_, _| DrilldownState::new());

        // Level / data transition, plus the focus requested by the previous keyboard navigation.
        let pending_focus = state.update(cx, |st, _| {
            let path_changed = st.initialized && st.last_path != level.path;
            let items_changed = st.initialized && st.last_items != level.items;
            if !st.initialized {
                st.initialized = true;
                st.height_pending = true;
            } else if path_changed || items_changed {
                if path_changed {
                    let direction = if level.path.len() > st.last_path.len() {
                        1.0
                    } else {
                        -1.0
                    };
                    st.anim = if motion::reduced_motion() {
                        None
                    } else {
                        Some(LevelAnim {
                            start: at,
                            direction,
                        })
                    };
                    st.highlight = None;
                    st.chosen = None;
                    st.ring_at = None;
                }
                st.height_pending = true;
            }
            st.last_path = level.path.clone();
            st.last_items = level.items.clone();
            st.pending_focus.take()
        });

        // Resolve the row (or the menu itself) that should take focus after keyboard navigation.
        let mut focus_row = None;
        let mut focus_menu = false;
        let mut requested_highlight = None;
        if let Some(preferred) = pending_focus {
            let target = preferred
                .filter(|id| enabled_ids.contains(id))
                .or_else(|| first_enabled.clone());
            if let Some(id) = target {
                if let Some(ix) = level.items.iter().position(|item| item.id == id) {
                    focus_row = Some(ix);
                    requested_highlight = Some(id);
                }
            } else {
                focus_menu = true;
            }
        }

        let (
            highlight_id,
            highlight_ix,
            arrow_dx,
            row_radius,
            height,
            height_ready,
            level_pose,
            header_pose,
            child_poses,
            frame_running,
        ) = state.update(cx, |st, _| {
            if requested_highlight.is_some() {
                st.highlight = requested_highlight;
            }
            if let Some(id) = &st.highlight
                && !enabled_ids.contains(id)
            {
                st.highlight = None;
            }
            let highlight_ix = st
                .highlight
                .as_ref()
                .and_then(|id| level.items.iter().position(|item| item.id == *id));
            st.indicator.truncate_items(count);
            st.indicator.select(highlight_ix);

            let active = highlight_ix.is_some();
            st.arrow.to_at(
                if active { CHEVRON_NUDGE } else { 0.0 },
                CHEVRON_DURATION,
                ease::SWATCH,
                at,
            );
            st.row_radius.to_at(
                if active {
                    ROW_RADIUS_ACTIVE
                } else {
                    ITEM_RADIUS
                },
                ROW_RADIUS_DURATION,
                ease::PLAYFUL,
                at,
            );

            let level_pose = st
                .anim
                .map(|anim| anim.level_pose_at(at))
                .unwrap_or((0.0, 1.0));
            let header_pose = st
                .anim
                .map(|anim| anim.header_pose_at(at))
                .unwrap_or((0.0, 1.0));
            let child_poses: Vec<(f32, f32)> = match st.anim {
                Some(anim) => (0..count).map(|ix| anim.child_pose_at(ix, at)).collect(),
                None => vec![(0.0, 1.0); count],
            };
            let frame_running = st.anim.is_some_and(|anim| anim.running_at(count, at))
                || st.height.is_running_at(at)
                || st.arrow.is_running_at(at)
                || st.row_radius.is_running_at(at);
            (
                st.highlight.clone(),
                highlight_ix,
                st.arrow.value_at(at),
                st.row_radius.value_at(at),
                st.height.value_at(at),
                st.height_ready,
                level_pose,
                header_pose,
                child_poses,
                frame_running,
            )
        });

        if frame_running && !motion::reduced_motion() {
            motion::request_frame(window);
        }

        let root_id = self.id.clone();
        let path = level.path.clone();
        let path_cb = self.on_path_change.clone();
        let select_cb = self.on_select.clone();
        let mut handles: Vec<Option<FocusHandle>> = Vec::with_capacity(count);
        let mut rows: Vec<AnyElement> = Vec::with_capacity(count);
        let tab_ix = highlight_ix.or_else(|| level.items.iter().position(|item| !item.disabled));

        for (ix, item) in level.items.iter().enumerate() {
            let row_id = self.row_id(item);
            let enabled = !item.disabled;
            let (child_dx, child_opacity) = child_poses.get(ix).copied().unwrap_or((0.0, 1.0));
            let is_highlighted = highlight_id.as_ref() == Some(&item.id);
            let chosen = state.read(cx).chosen.as_ref() == Some(&item.id);
            let ring_at = state.read(cx).ring_at;
            let handle = if enabled {
                let handle = focus::handle(window, cx, &row_id);
                handle.clone().tab_stop(tab_ix == Some(ix));
                Some(handle.clone())
            } else {
                None
            };
            handles.push(handle.clone());

            let mut text = div()
                .flex()
                .flex_col()
                .gap(px(TEXT_GAP))
                .min_w(px(0.0))
                .flex_1()
                .child(
                    div()
                        .text_size(px(ROW_FONT_SIZE))
                        .line_height(px(ROW_LINE_HEIGHT))
                        .font_weight(FontWeight::MEDIUM)
                        .child(item.label.clone()),
                );
            if let Some(description) = &item.description {
                text = text.child(
                    div()
                        .text_size(px(DESC_FONT_SIZE))
                        .line_height(px(DESC_LINE_HEIGHT))
                        .text_color(c.muted)
                        .child(description.clone()),
                );
            }

            let mut row = div()
                .id(row_id.clone())
                .relative()
                .w_full()
                .min_h(px(ROW_MIN_HEIGHT))
                .px(px(ROW_PAD_X))
                .py(px(ROW_PAD_Y))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(ROW_CONTENT_GAP))
                .rounded(px(if is_highlighted {
                    row_radius
                } else {
                    ITEM_RADIUS
                }))
                .text_color(c.text)
                .relative()
                .left(px(child_dx))
                .opacity(child_opacity)
                .when(enabled, |row| row.cursor_pointer())
                .when(!enabled, |row| {
                    row.opacity(child_opacity * ROW_DISABLED_OPACITY)
                })
                .when(is_highlighted, |row| {
                    row.bg(Rgba {
                        a: ROW_HOVER_ALPHA,
                        ..c.text
                    })
                })
                .child(state.read(cx).indicator.item(ix))
                .child(text);

            if chosen {
                row = row
                    .child(
                        div()
                            .flex_none()
                            .size(px(26.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(c.accent)
                            .child(icon(Icon::Check, 14.0, c.on_accent)),
                    )
                    .child(ring_pulse(ring_at, theme.selected_fill()).rounded(px(ITEM_RADIUS)));
            } else if item.is_branch() {
                row = row.child(
                    div()
                        .relative()
                        .left(px(if is_highlighted { arrow_dx } else { 0.0 }))
                        .flex_none()
                        .text_color(c.muted)
                        .child(icon(Icon::ChevronRight, CHEVRON_SIZE, c.muted)),
                );
            }

            if enabled {
                let hover_state = state.clone();
                let hover_id = item.id.clone();
                row = row.on_hover(move |inside, window, cx| {
                    if *inside {
                        let changed = hover_state.update(cx, |st, _| {
                            if st.highlight.as_ref() == Some(&hover_id) {
                                false
                            } else {
                                st.highlight = Some(hover_id.clone());
                                true
                            }
                        });
                        if changed {
                            window.refresh();
                        }
                    }
                });
            }

            if enabled {
                let next_path = branch_path(&path, &item.id);
                let item_id = item.id.clone();
                let is_branch = item.is_branch();
                let cb_path = path_cb.clone();
                let cb_select = select_cb.clone();
                let click_state = state.clone();
                let chosen_item = item.clone();
                let click_handle = handle.clone();
                row = row.on_click(move |_, window, cx| {
                    if is_branch {
                        // Opening a branch intentionally focuses the new level (`README`: "opening a
                        // branch intentionally focuses the new action").
                        click_state.update(cx, |st, _| {
                            st.pending_focus = Some(None);
                        });
                        if let Some(cb) = &cb_path {
                            cb(&next_path, window, cx);
                        }
                    } else {
                        if let Some(handle) = &click_handle {
                            window.focus(handle);
                        }
                        click_state.update(cx, |st, _| {
                            st.chosen = Some(item_id.clone());
                            st.ring_at = Some(motion::now());
                        });
                        if let Some(cb) = &cb_select {
                            cb(&chosen_item, &next_path, window, cx);
                        }
                        window.refresh();
                    }
                });
            }

            let press = Press::new(window, cx, &row_id, enabled);
            rows.push(press.finish(
                row,
                ButtonRoot {
                    id: &row_id,
                    focus: handle,
                    ring_radius: ITEM_RADIUS,
                    ring_color: ring,
                },
                window,
            ));
        }

        if let Some(ix) = focus_row
            && let Some(Some(handle)) = handles.get(ix)
        {
            window.focus(handle);
        }

        let root_handle = focus::handle(window, cx, &ElementId::Name(root_id.clone()));
        root_handle.clone().tab_stop(rows.is_empty());
        if focus_menu {
            window.focus(&root_handle);
        }

        // Header: back button + current heading, both with the small drop-in pose.
        let back_id = named(&self.id, "back");
        let mut header = div()
            .flex()
            .items_center()
            .gap(px(HEADER_GAP))
            .min_h(px(HEADER_MIN_HEIGHT))
            .px(px(HEADER_PAD_X))
            .py(px(HEADER_PAD_Y))
            .relative()
            .top(px(header_pose.0))
            .opacity(header_pose.1);
        if !path.is_empty() {
            let back_handle = focus::handle(window, cx, &back_id);
            let back_state = state.clone();
            let cb_path = path_cb.clone();
            let back_path = path_without_last(&path);
            let preferred = path.last().cloned();
            let back = div()
                .id(back_id.clone())
                .size(px(BACK_SIZE))
                .flex_none()
                .rounded_full()
                .bg(c.surface_3)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(icon_rotated(
                    Icon::ChevronRight,
                    Rotation::Deg180,
                    BACK_ICON,
                    c.text,
                ))
                .on_click(move |_, window, cx| {
                    let preferred = preferred.clone();
                    back_state.update(cx, |st, _| {
                        st.pending_focus = Some(preferred);
                    });
                    if let Some(cb) = &cb_path {
                        cb(&back_path, window, cx);
                    }
                });
            let press = Press::new(window, cx, &back_id, true);
            header = header.child(press.finish(
                back,
                ButtonRoot {
                    id: &back_id,
                    focus: Some(back_handle),
                    ring_radius: Radius::FULL,
                    ring_color: ring,
                },
                window,
            ));
        }
        let heading = level
            .ancestors
            .last()
            .cloned()
            .unwrap_or_else(|| self.label.clone());
        header = header.child(
            div()
                .min_w(px(0.0))
                .text_size(px(HEADING_SIZE))
                .font_weight(FontWeight::SEMIBOLD)
                .child(heading),
        );

        // Breadcrumb: root label, each ancestor, then the current level (not a button).
        let breadcrumb = if path.is_empty() {
            None
        } else {
            let mut labels = Vec::with_capacity(level.ancestors.len() + 1);
            labels.push(self.label.clone());
            labels.extend(level.ancestors.iter().cloned());
            let mut crumbs: Vec<AnyElement> = Vec::with_capacity(labels.len());
            let last_index = labels.len() - 1;
            for (index, label) in labels.iter().enumerate() {
                if index > 0 {
                    crumbs.push(
                        div()
                            .opacity(0.5)
                            .child(SharedString::new_static("/"))
                            .into_any_element(),
                    );
                }
                if index == last_index {
                    crumbs.push(
                        div()
                            .text_color(c.text)
                            .child(label.clone())
                            .into_any_element(),
                    );
                } else {
                    let crumb_id = named(&self.id, &format!("crumb-{index}"));
                    let crumb_handle = focus::handle(window, cx, &crumb_id);
                    let cb_path = path_cb.clone();
                    let next = path
                        .get(..index)
                        .map_or_else(Vec::new, <[SharedString]>::to_vec);
                    let crumb_state = state.clone();
                    let preferred = path.get(index).cloned();
                    let crumb = div()
                        .id(crumb_id.clone())
                        .px(px(2.0))
                        .py(px(2.0))
                        .rounded(px(CRUMB_RADIUS))
                        .cursor_pointer()
                        .child(label.clone())
                        .on_click(move |_, window, cx| {
                            let preferred = preferred.clone();
                            crumb_state.update(cx, |st, _| {
                                st.pending_focus = Some(preferred);
                            });
                            if let Some(cb) = &cb_path {
                                cb(&next, window, cx);
                            }
                        });
                    crumbs.push(
                        focus::wire(crumb, Some(crumb_handle), &crumb_id, CRUMB_RADIUS, ring)
                            .into_any_element(),
                    );
                }
            }
            Some(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(CRUMB_GAP))
                    .pl(px(CRUMB_PAD_X))
                    .pr(px(CRUMB_PAD_X))
                    .pb(px(CRUMB_PAD_BOTTOM))
                    .text_size(px(CRUMB_FONT_SIZE))
                    .line_height(px(CRUMB_LINE_HEIGHT))
                    .text_color(c.muted)
                    .relative()
                    .top(px(header_pose.0))
                    .opacity(header_pose.1)
                    .children(crumbs),
            )
        };

        let level_body = if rows.is_empty() {
            div()
                .flex()
                .flex_col()
                .px(px(EMPTY_PAD_X))
                .py(px(EMPTY_PAD_Y))
                .text_size(px(EMPTY_FONT_SIZE))
                .text_color(c.muted)
                .child(self.empty_text.clone())
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(ROW_GAP))
                .children(rows)
                .into_any_element()
        };

        let measure = {
            let measure_state = state.clone();
            canvas(
                move |bounds, window, cx| {
                    let measured = f32::from(bounds.size.height);
                    measure_state.update(cx, |st, _| {
                        let now = motion::now();
                        if !st.height_ready {
                            st.height.set(measured);
                            st.height_ready = true;
                            st.height_pending = false;
                            motion::request_frame(window);
                        } else if st.height_pending {
                            st.height_pending = false;
                            let from = st.height.value_at(now);
                            if (from - measured).abs() <= 0.5 {
                                st.height.set(measured);
                            } else {
                                st.height
                                    .to_at(measured, HEIGHT_DURATION, ease::SIGNATURE, now);
                                motion::request_frame(window);
                            }
                        } else if !st.height.is_running_at(now)
                            && (st.height.value_at(now) - measured).abs() > 0.5
                        {
                            st.height.set(measured);
                            motion::request_frame(window);
                        }
                    });
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
        };

        let mut viewport = div()
            .id(named(&self.id, "viewport"))
            .relative()
            .overflow_hidden()
            .rounded(px(ITEM_RADIUS))
            .on_hover({
                let hover_state = state.clone();
                let hover_handles = handles.clone();
                move |inside, window, cx| {
                    if !*inside
                        && !hover_handles
                            .iter()
                            .flatten()
                            .any(|handle| handle.is_focused(window))
                    {
                        let changed = hover_state.update(cx, |st, _| st.highlight.take().is_some());
                        if changed {
                            window.refresh();
                        }
                    }
                }
            })
            .child(
                state
                    .read(cx)
                    .indicator
                    .layer(c.surface_3, px(HIGHLIGHT_RADIUS)),
            )
            .child(
                div()
                    .relative()
                    .left(px(level_pose.0))
                    .opacity(level_pose.1)
                    .child(measure)
                    .child(level_body),
            );
        if height_ready {
            viewport = viewport.h(px(height));
        }

        let mut root = div()
            .id(ElementId::Name(root_id))
            .w_full()
            .max_w(px(MAX_WIDTH))
            .p(px(ROOT_PADDING))
            .rounded(px(ROOT_RADIUS))
            .bg(c.surface_1)
            .text_color(c.text)
            .font_family(ty.ui_family)
            .flex()
            .flex_col()
            .child(header)
            .when_some(breadcrumb, |root, crumbs| root.child(crumbs))
            .child(viewport);
        if let Some(width) = self.width {
            root = root.w(px(width)).max_w(px(MAX_WIDTH)).flex_none();
        }

        root = root
            .track_focus(&root_handle)
            .on_action(|_: &focus::FocusNext, window, _| window.focus_next())
            .on_action(|_: &focus::FocusPrev, window, _| window.focus_prev());

        let key_state = state.clone();
        let key_path = path;
        let key_cb = path_cb.clone();
        let key_handles = handles;
        let key_ids: Vec<SharedString> = level.items.iter().map(|item| item.id.clone()).collect();
        let key_disabled: Vec<bool> = level.items.iter().map(|item| item.disabled).collect();
        let key_branches: Vec<bool> = level.items.iter().map(DrilldownItem::is_branch).collect();
        let key_items = level.items.clone();
        root = root.on_key_down(move |ev: &gpui::KeyDownEvent, window, cx| {
            let m = ev.keystroke.modifiers;
            if m.control || m.alt || m.platform || m.function {
                return;
            }
            let key = ev.keystroke.key.as_str();
            if (key == "left" || key == "escape") && !key_path.is_empty() {
                cx.stop_propagation();
                let preferred = key_path.last().cloned();
                key_state.update(cx, |st, _| {
                    st.pending_focus = Some(preferred);
                });
                if let Some(cb) = &key_cb {
                    cb(&path_without_last(&key_path), window, cx);
                }
                return;
            }
            if key_path.is_empty() && (key == "left" || key == "escape") {
                return;
            }

            let current = key_handles
                .iter()
                .enumerate()
                .find_map(|(ix, handle)| {
                    handle
                        .as_ref()
                        .filter(|handle| handle.is_focused(window))
                        .map(|_| ix)
                })
                .or_else(|| {
                    key_state
                        .read(cx)
                        .highlight
                        .as_ref()
                        .and_then(|id| key_items.iter().position(|item| item.id == *id))
                });

            if key == "right" {
                if let Some(ix) = current
                    && key_branches.get(ix).copied().unwrap_or(false)
                    && !key_disabled.get(ix).copied().unwrap_or(true)
                {
                    cx.stop_propagation();
                    let next = branch_path(&key_path, &key_ids[ix]);
                    key_state.update(cx, |st, _| st.pending_focus = Some(None));
                    if let Some(cb) = &key_cb {
                        cb(&next, window, cx);
                    }
                }
                return;
            }

            if matches!(key, "down" | "up" | "home" | "end") {
                let enabled: Vec<usize> = key_disabled
                    .iter()
                    .enumerate()
                    .filter_map(|(ix, disabled)| (!disabled).then_some(ix))
                    .collect();
                if enabled.is_empty() {
                    return;
                }
                cx.stop_propagation();
                let target = match key {
                    "home" => enabled[0],
                    "end" => enabled[enabled.len() - 1],
                    "down" => {
                        let pos = current.and_then(|ix| enabled.iter().position(|&e| e == ix));
                        enabled[match pos {
                            Some(pos) => (pos + 1) % enabled.len(),
                            None => 0,
                        }]
                    }
                    _ => {
                        let pos = current.and_then(|ix| enabled.iter().position(|&e| e == ix));
                        enabled[match pos {
                            Some(pos) => (pos + enabled.len() - 1) % enabled.len(),
                            None => enabled.len() - 1,
                        }]
                    }
                };
                if let Some(Some(handle)) = key_handles.get(target) {
                    window.focus(handle);
                }
                let id = key_ids[target].clone();
                key_state.update(cx, |st, _| st.highlight = Some(id));
                window.refresh();
            }
        });

        mark(root, BoxKind::Widget, "drilldown-menu", false)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::time::Duration;

    use gpui::{Context, Entity, Render, TestAppContext, Window};

    use super::*;
    use crate::motion::testing::{
        assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{click_id, open_window, press};

    const MS: fn(u64) -> Duration = Duration::from_millis;

    fn items() -> Vec<DrilldownItem> {
        vec![
            DrilldownItem::new("project", "Proyecto")
                .description("Compartir, exportar y organizar")
                .children([
                    DrilldownItem::new("share", "Compartir")
                        .description("Elige cómo invitar a tu equipo")
                        .children([
                            DrilldownItem::new("link", "Copiar enlace")
                                .description("Acceso de lectura al proyecto"),
                            DrilldownItem::new("invite", "Invitar por correo")
                                .description("Envía una invitación al equipo"),
                            DrilldownItem::new("public", "Publicar en la web")
                                .description("Disponible en el plan Pro")
                                .disabled(true),
                        ]),
                    DrilldownItem::new("export", "Exportar").children([
                        DrilldownItem::new("pdf", "Documento PDF"),
                        DrilldownItem::new("images", "Imágenes PNG"),
                    ]),
                    DrilldownItem::new("templates", "Plantillas guardadas")
                        .description("Un nivel vacío también se puede visitar")
                        .children([]),
                ]),
            DrilldownItem::new("workspace", "Espacio de trabajo").children([
                DrilldownItem::new("appearance", "Apariencia").children([
                    DrilldownItem::new("light", "Tema claro"),
                    DrilldownItem::new("dark", "Tema oscuro"),
                ]),
                DrilldownItem::new("members", "Administrar miembros"),
            ]),
            DrilldownItem::new("help", "Abrir ayuda").description("Guías y atajos de teclado"),
        ]
    }

    #[test]
    fn resolve_truncates_missing_disabled_and_leaf_ids() {
        let items = items();
        let root = resolve_level(&items, &[]);
        assert!(root.path.is_empty() && root.ancestors.is_empty());
        assert_eq!(root.items.len(), 3);

        let project = resolve_level(&items, &[SharedString::from("project")]);
        assert_eq!(project.path, vec![SharedString::from("project")]);
        assert_eq!(project.ancestors, vec![SharedString::from("Proyecto")]);
        assert_eq!(project.items.len(), 3);

        let share = resolve_level(
            &items,
            &[SharedString::from("project"), SharedString::from("share")],
        );
        assert_eq!(share.path.len(), 2);
        assert_eq!(
            share.ancestors,
            vec![
                SharedString::from("Proyecto"),
                SharedString::from("Compartir")
            ]
        );
        assert_eq!(share.items.len(), 3);

        assert_eq!(
            resolve_level(&items, &[SharedString::from("nope")]).path,
            Vec::<SharedString>::new()
        );
        assert_eq!(
            resolve_level(
                &items,
                &[SharedString::from("project"), SharedString::from("nope")]
            )
            .path,
            vec![SharedString::from("project")]
        );
        // `templates` has `children: []`, so it is a valid (empty) branch, not a leaf.
        let empty = resolve_level(
            &items,
            &[
                SharedString::from("project"),
                SharedString::from("templates"),
            ],
        );
        assert_eq!(
            empty.path,
            vec![
                SharedString::from("project"),
                SharedString::from("templates"),
            ]
        );
        assert!(empty.items.is_empty());
        // A leaf stops the walk before itself.
        assert_eq!(
            resolve_level(
                &items,
                &[
                    SharedString::from("project"),
                    SharedString::from("share"),
                    SharedString::from("link"),
                    SharedString::from("beyond"),
                ]
            )
            .path,
            vec![SharedString::from("project"), SharedString::from("share")]
        );
        let disabled_branch = vec![
            DrilldownItem::new("off", "Off")
                .disabled(true)
                .children([DrilldownItem::new("child", "Child")]),
        ];
        assert!(
            resolve_level(&disabled_branch, &[SharedString::from("off")])
                .path
                .is_empty()
        );
    }

    #[test]
    fn motion_matches_the_web() {
        assert_eq!(LEVEL_DURATION, MS(360));
        assert_eq!(LEVEL_OFFSET, 28.0);
        assert_eq!(CHILD_DURATION, MS(300));
        assert_eq!(CHILD_OFFSET, 12.0);
        assert_eq!(CHILD_STAGGER, MS(35));
        assert_eq!(CHILD_DELAY, MS(40));
        assert_eq!(HEIGHT_DURATION, MS(360));
        assert_eq!(HIGHLIGHT_DURATION, MS(350));
        assert_eq!(ITEM_RADIUS, 18.0);
        assert_eq!(ROOT_RADIUS, 28.0);
        assert_eq!(MAX_WIDTH, 416.0);

        let _r = reduced_motion_override(false);
        let t0 = motion::now();
        let anim = LevelAnim {
            start: t0,
            direction: 1.0,
        };
        let start = anim.level_pose_at(t0);
        assert_eq!(start, (28.0, 0.0));
        let mid = anim.level_pose_at(t0 + MS(120));
        assert!(mid.0 > 0.0 && mid.0 < 28.0, "{mid:?}");
        assert!(mid.1 > 0.0 && mid.1 < 1.0, "{mid:?}");
        let end = anim.level_pose_at(t0 + LEVEL_DURATION);
        assert!(
            (end.0).abs() < 1e-3 && (end.1 - 1.0).abs() < 1e-3,
            "{end:?}"
        );

        let header = anim.header_pose_at(t0);
        assert!((header.0 + 6.0).abs() < 1e-3 && (header.1 - 0.3).abs() < 1e-3);
        let header_end = anim.header_pose_at(t0 + HEADER_DURATION);
        assert!((header_end.0).abs() < 1e-3 && (header_end.1 - 1.0).abs() < 1e-3);

        let first = anim.child_pose_at(0, t0 + CHILD_DELAY);
        assert_eq!(first, (12.0, 0.0));
        let second = anim.child_pose_at(1, t0 + CHILD_DELAY);
        assert_eq!(second, (12.0, 0.0), "the second child has not started");
        let first_end = anim.child_pose_at(0, t0 + CHILD_DELAY + CHILD_DURATION);
        assert!((first_end.0).abs() < 1e-3 && (first_end.1 - 1.0).abs() < 1e-3);
        assert!(anim.running_at(3, t0 + MS(200)));
        assert!(!anim.running_at(3, t0 + MS(600)));

        let back = LevelAnim {
            start: t0,
            direction: -1.0,
        };
        assert_eq!(back.level_pose_at(t0), (-28.0, 0.0));
        assert_eq!(back.child_pose_at(0, t0), (-12.0, 0.0));
    }

    struct Host {
        theme: Theme,
        path: Vec<SharedString>,
        status: SharedString,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let entity = cx.entity();
            let path_entity = entity.clone();
            let select_entity = entity;
            DrilldownMenu::new("dd", &self.theme)
                .items(items())
                .path(self.path.clone())
                .label("Todas las acciones")
                .empty_text("Aún no hay plantillas guardadas")
                .width(380.0)
                .on_path_change(move |path, _, cx| {
                    path_entity.update(cx, |this, cx| {
                        this.path = path.to_vec();
                        cx.notify();
                    });
                })
                .on_select(move |item, path, _, cx| {
                    let labels: Vec<String> = path.iter().map(ToString::to_string).collect();
                    select_entity.update(cx, |this, cx| {
                        this.status = format!("{} · {}", item.label, labels.join(" / ")).into();
                        cx.notify();
                    });
                })
        }
    }

    fn open(cx: &mut TestAppContext) -> (Entity<Host>, &mut gpui::VisualTestContext) {
        open_window(cx, |_, _| Host {
            theme: Theme::dark(),
            path: Vec::new(),
            status: "Elige una acción.".into(),
        })
    }

    fn path_of(view: &Entity<Host>, cx: &gpui::VisualTestContext) -> Vec<String> {
        view.read_with(cx, |host, _| {
            host.path.iter().map(ToString::to_string).collect()
        })
    }

    #[gpui::test]
    fn click_and_keyboard_walk_the_levels_and_focus_the_new_one(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open(cx);
        assert_idle(vcx);

        click_id(vcx, "dd-item-project");
        assert_eq!(path_of(&view, vcx), vec!["project"]);
        settle(vcx);
        assert_idle(vcx);

        // Opening a branch focuses its first action: `→` goes one level deeper.
        press(vcx, "right");
        assert_eq!(path_of(&view, vcx), vec!["project", "share"]);
        settle(vcx);
        assert_idle(vcx);

        // Enter chooses the focused leaf and reports the full path.
        press(vcx, "enter");
        assert_eq!(
            view.read_with(vcx, |host, _| host.status.clone()),
            SharedString::from("Copiar enlace · project / share / link")
        );

        // ↓ moves to the next enabled row (the disabled "Publicar" is skipped by → clicks).
        press(vcx, "down");
        press(vcx, "enter");
        assert_eq!(
            view.read_with(vcx, |host, _| host.status.clone()),
            SharedString::from("Invitar por correo · project / share / invite")
        );

        // ← returns and restores focus to the branch we came from.
        press(vcx, "left");
        assert_eq!(path_of(&view, vcx), vec!["project"]);
        settle(vcx);
        assert_idle(vcx);

        // End focuses the empty branch; → opens it and focus falls back to the menu itself.
        press(vcx, "end");
        press(vcx, "right");
        assert_eq!(path_of(&view, vcx), vec!["project", "templates"]);
        settle(vcx);
        assert_idle(vcx);

        // Escape still works on the empty level, back to the branch that was opened.
        press(vcx, "escape");
        assert_eq!(path_of(&view, vcx), vec!["project"]);
        settle(vcx);
        press(vcx, "escape");
        assert!(path_of(&view, vcx).is_empty());
        // At the root Left/Escape are left to the containing surface.
        press(vcx, "left");
        assert!(path_of(&view, vcx).is_empty());
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_arrives_without_animation_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx) = open(cx);
        click_id(vcx, "dd-item-project");
        assert_eq!(path_of(&view, vcx), vec!["project"]);
        render_frame(vcx);
        settle(vcx);
        assert_idle(vcx);
        press(vcx, "right");
        assert_eq!(path_of(&view, vcx), vec!["project", "share"]);
        settle(vcx);
        assert_idle(vcx);
    }
}
