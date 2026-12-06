//! `BranchNav`: docs-style tree navigation with a painted rail, trunks and curved branches, the
//! web `branch-nav` component (`packages/motion-kit/src/components/branch-nav/`).
//!
//! The web draws the rail, each section's trunk and one rounded branch per child with solid SVG
//! strokes, so joints never darken (`branch-nav/README.md`, `engine.ts:11-24`). Here the same
//! geometry is painted on a GPUI `canvas` (`PathBuilder::stroke` + [`motion::trim_polyline`]), and
//! the rows are ordinary focusable divs on top:
//!
//! - **The accent travels.** Choosing another child retracts the accent from the old branch to the
//!   point where the two routes part, then draws it into the new one in `400 ms` `EASE.inOut`
//!   (`drawDuration`, `engine.ts:630-676`; the default is `400`, `engine.ts:76`). It can be
//!   interrupted; the next trip starts from wherever the lit head is.
//! - **The rail marker glides** to the active section in `max(0.3 s, drawDuration)` `EASE.swatch`
//!   and stretches with the distance halfway through (`engine.ts:584-599`); on first show it grows
//!   from zero in `350 ms` `EASE.pop` (`engine.ts:564-578`).
//! - **The arriving icon pops:** scale `1 -> 1.22` in `120 ms` `power2.out`, back to `1` in `450 ms`
//!   `EASE.click` (`engine.ts:603-612`).
//! - **Sections fold** in `300 ms` (`foldDuration`, `engine.ts:79,685-741`): the rows fade (GPUI
//!   has no per-element blur, so the web's `blur(6px)` becomes opacity + a small `x` shift) while
//!   the group height and the painted lines retract; opening grows both back with `EASE.signature`.
//! - **Hover / focus** light the child's label and tint its branch; the chevron only shows on
//!   hover or focus and stays at 55 % while folded (`branch-nav.css:203-247,295-305`). The chevron
//!   turns in `350 ms` `EASE.swatch` (`branch-nav.css:215`).
//! - **Keyboard** follows the web (`engine.ts:852-902`): `↑`/`↓`/`Home`/`End` move through the
//!   visible rows, `←` folds or goes to the section header, `→` unfolds or enters, `Enter`/`Space`
//!   activate. Every visible row is its own `Tab` stop (the web keeps all rows in `Tab` order).
//! - **Zero frames at rest**: frames are asked only while the accent, marker, chevron, fold, icon
//!   or a shake runs. Under [`motion::reduced_motion`] every change lands at once.
//!
//! ```ignore
//! BranchNav::new("docs", &theme, items)
//!     .open([0, 1])
//!     .active("instalacion")
//!     .on_select(cx.listener(|this, value, _, cx| { this.active = value; cx.notify(); }))
//!     .on_toggle(cx.listener(|this, index, open, _, cx| { /* update this.open */ }))
//! ```

use std::collections::{HashMap, HashSet};
use std::f32::consts::{FRAC_PI_2, PI};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ClickEvent, Div, ElementId, FontWeight, Hsla, IntoElement, KeyDownEvent,
    ParentElement, PathBuilder, Pixels, RenderOnce, Rgba, SharedString, StyleRefinement, Styled,
    Transformation, Window, canvas, div, fill, point, prelude::*, px, radians, size,
};
use mk_icons::{Icon, IconSet, icon_in};
use mk_theme::{Radius, Theme};

use crate::focus;
use crate::motion::{self, Lerp, SHAKE_DURATION, shake_offset_at, trim_polyline};

/// Default time for the accent to travel between branches (`drawDuration: 400`,
/// `branch-nav/engine.ts:76`).
pub const BRANCH_NAV_DRAW_DURATION: Duration = Duration::from_millis(400);
/// Default fold time (`foldDuration: 300`, `branch-nav/engine.ts:79`).
pub const BRANCH_NAV_FOLD_DURATION: Duration = Duration::from_millis(300);
/// The rail marker never moves faster than this (`Math.max(0.3, drawDuration)`,
/// `branch-nav/engine.ts:586`).
pub const BRANCH_NAV_MARKER_MIN_DURATION: Duration = Duration::from_millis(300);
/// The marker grows from zero on first show in `0.35 s` `EASE.pop` (`branch-nav/engine.ts:569`).
pub const BRANCH_NAV_MARKER_GROW_DURATION: Duration = Duration::from_millis(350);
/// The new icon scales up in `0.12 s` (`branch-nav/engine.ts:609`).
pub const BRANCH_NAV_ICON_UP: Duration = Duration::from_millis(120);
/// ...and back in `0.45 s` `EASE.click` (`branch-nav/engine.ts:610`).
pub const BRANCH_NAV_ICON_DOWN: Duration = Duration::from_millis(450);
/// The chevron turns in `0.35 s` `--mk-ease-swatch` (`branch-nav.css:215`).
pub const BRANCH_NAV_CHEVRON_DURATION: Duration = Duration::from_millis(350);
/// Line thickness in px (`lineWidth: 1.5`, `branch-nav/engine.ts:75`).
pub const BRANCH_NAV_LINE_WIDTH: f32 = 1.5;
/// Space between the end of a branch and the row's content (`GAP = 7`, `branch-nav/engine.ts:120`).
pub const BRANCH_NAV_GAP: f32 = 7.0;
/// The rows reach this far left of their content (`PAD = 6`, `branch-nav/engine.ts:122`).
pub const BRANCH_NAV_PAD: f32 = 6.0;
/// Distance of the rail from the text (`--mk-branch-nav-gutter: 12px`, `branch-nav.css:20`).
pub const BRANCH_NAV_GUTTER: f32 = 12.0;

/// One selectable child of a section.
#[derive(Clone, Debug)]
pub struct BranchNavChild {
    pub value: SharedString,
    pub label: SharedString,
    pub icon: Option<Icon>,
    pub href: Option<SharedString>,
    pub disabled: bool,
}

impl BranchNavChild {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            icon: None,
            href: None,
            disabled: false,
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn href(mut self, href: impl Into<SharedString>) -> Self {
        self.href = Some(href.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// A section of the tree. With `children` it folds; without them it is a leaf that selects.
#[derive(Clone, Debug)]
pub struct BranchNavItem {
    pub label: SharedString,
    pub value: Option<SharedString>,
    pub href: Option<SharedString>,
    pub disabled: bool,
    pub children: Vec<BranchNavChild>,
}

impl BranchNavItem {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            value: None,
            href: None,
            disabled: false,
            children: Vec::new(),
        }
    }

    pub fn children(mut self, children: Vec<BranchNavChild>) -> Self {
        self.children = children;
        self
    }

    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub fn href(mut self, href: impl Into<SharedString>) -> Self {
        self.href = Some(href.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

type SelectFn = Rc<dyn Fn(SharedString, &mut Window, &mut App) + 'static>;
type ToggleFn = Rc<dyn Fn(usize, bool, &mut Window, &mut App) + 'static>;

/// Navigation in a tree with a painted rail, trunks and curved branches.
#[derive(IntoElement)]
pub struct BranchNav {
    base: Div,
    id: ElementId,
    theme: Theme,
    items: Vec<BranchNavItem>,
    active: Option<SharedString>,
    open: HashSet<usize>,
    row_height: f32,
    indent: f32,
    trunk: f32,
    radius: f32,
    line_width: f32,
    font_size: f32,
    draw_duration: Duration,
    fold_duration: Duration,
    empty_text: SharedString,
    focusable: bool,
    on_select: Option<SelectFn>,
    on_toggle: Option<ToggleFn>,
}

impl BranchNav {
    /// `id` scopes the keyed animation state; `items` are the sections (the web `items`).
    pub fn new(id: impl Into<ElementId>, theme: &Theme, items: Vec<BranchNavItem>) -> Self {
        Self {
            base: div().flex().flex_col().min_h_0().w_full(),
            id: id.into(),
            theme: *theme,
            items,
            active: None,
            // The web `defaultOpen` is section `0` (`branch-nav/engine.ts:78`).
            open: HashSet::from([0]),
            row_height: 36.0,
            indent: 40.0,
            trunk: 14.0,
            radius: 10.0,
            line_width: BRANCH_NAV_LINE_WIDTH,
            font_size: 14.0,
            draw_duration: BRANCH_NAV_DRAW_DURATION,
            fold_duration: BRANCH_NAV_FOLD_DURATION,
            empty_text: "Sin secciones".into(),
            focusable: true,
            on_select: None,
            on_toggle: None,
        }
    }

    /// Active value (the web `defaultActive` / `select()`); the caller owns it and updates it in
    /// [`BranchNav::on_select`].
    pub fn active(mut self, value: impl Into<SharedString>) -> Self {
        self.active = Some(value.into());
        self
    }

    /// Indexes of the open sections (the web `defaultOpen`).
    pub fn open(mut self, open: impl IntoIterator<Item = usize>) -> Self {
        self.open = open.into_iter().collect();
        self
    }

    /// Row height in px (`rowHeight`, `branch-nav/engine.ts:65`).
    pub fn row_height(mut self, height: f32) -> Self {
        self.row_height = height;
        self
    }

    /// x of the children's content, from the header's text (`indent`, `engine.ts:68`).
    pub fn indent(mut self, indent: f32) -> Self {
        self.indent = indent;
        self
    }

    /// x of the trunk, from the header's text (`trunk`, `engine.ts:70`).
    pub fn trunk(mut self, trunk: f32) -> Self {
        self.trunk = trunk;
        self
    }

    /// Corner radius of each branch (`radius`, `engine.ts:72`).
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// Line thickness in px (`lineWidth`, `engine.ts:75`).
    pub fn line_width(mut self, width: f32) -> Self {
        self.line_width = width;
        self
    }

    /// Rows in px; headers are 1 px larger (`fontSize`, `engine.ts:78`).
    pub fn font_size(mut self, font_size: f32) -> Self {
        self.font_size = font_size;
        self
    }

    /// The web `drawDuration` (`engine.ts:609`, default 400 ms).
    pub fn draw_duration(mut self, duration: Duration) -> Self {
        self.draw_duration = duration;
        self
    }

    /// The web `foldDuration` (`engine.ts:691`, default 300 ms).
    pub fn fold_duration(mut self, duration: Duration) -> Self {
        self.fold_duration = duration;
        self
    }

    pub fn empty_text(mut self, text: impl Into<SharedString>) -> Self {
        self.empty_text = text.into();
        self
    }

    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn on_select(mut self, f: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn on_toggle(mut self, f: impl Fn(usize, bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }
}

impl Styled for BranchNav {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

// ── Geometry ────────────────────────────────────────────────────────────────

/// x / length values of one child's branch and of the section trunk, in px from the group's left.
#[derive(Clone, Copy, Debug, PartialEq)]
struct BranchMetrics {
    /// y where the curve leaves the trunk.
    start: f32,
    /// Length of the curved part + the horizontal tail.
    elbow_len: f32,
    /// Length of the whole route from the trunk's top to the branch's end.
    length: f32,
    /// Length of the section trunk (down to the last child's `start`).
    trunk_len: f32,
    /// Length of the longest child route.
    longest: f32,
}

fn branch_metrics(
    row: f32,
    trunk_x: f32,
    content_x: f32,
    radius: f32,
    count: usize,
) -> Vec<BranchMetrics> {
    let end = trunk_x.max(0.0) + (content_x - BRANCH_NAV_GAP - trunk_x).max(radius + 2.0);
    let tail = (end - trunk_x - radius).max(0.0);
    let arc = FRAC_PI_2 * radius;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let cy = i as f32 * row + row / 2.0;
        let start = (cy - radius).max(0.0);
        let elbow_len = arc + tail;
        out.push(BranchMetrics {
            start,
            elbow_len,
            length: start + elbow_len,
            trunk_len: 0.0,
            longest: 0.0,
        });
    }
    let last_start = out.last().map(|m| m.start).unwrap_or(0.0);
    let longest = out.last().map(|m| m.length).unwrap_or(0.0);
    for m in &mut out {
        m.trunk_len = last_start;
        m.longest = longest;
    }
    out
}

fn slug(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut dash = false;
    for ch in text.chars() {
        let ch = ch.to_ascii_lowercase();
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

// ── Model ───────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ChildRef {
    section: usize,
    index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum RowRef {
    Header(usize),
    Child(usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ActiveRef {
    section: usize,
    child: Option<usize>,
}

#[derive(Clone, Debug)]
struct ChildGeom {
    value: SharedString,
    label: SharedString,
    icon: Option<Icon>,
    disabled: bool,
    metrics: BranchMetrics,
}

#[derive(Clone, Debug)]
struct SectionGeom {
    label: SharedString,
    value: Option<SharedString>,
    disabled: bool,
    children: Vec<ChildGeom>,
}

impl SectionGeom {
    fn has_children(&self) -> bool {
        !self.children.is_empty()
    }

    fn leaf_value(&self) -> Option<SharedString> {
        if self.has_children() {
            return None;
        }
        Some(
            self.value
                .clone()
                .unwrap_or_else(|| SharedString::from(slug(&self.label))),
        )
    }
}

struct Model {
    sections: Vec<SectionGeom>,
    values: HashMap<SharedString, ActiveRef>,
    row: f32,
    trunk_x: f32,
    content_x: f32,
    radius: f32,
}

impl Model {
    fn build(items: &[BranchNavItem], row: f32, indent: f32, trunk: f32, radius: f32) -> Self {
        let text_x = BRANCH_NAV_GUTTER + BRANCH_NAV_PAD;
        let trunk_x = text_x + trunk.max(0.0);
        let content_x = text_x + indent.max(12.0);
        let radius = radius
            .max(0.0)
            .min(row / 2.0)
            .min((content_x - BRANCH_NAV_GAP - trunk_x).max(0.0));
        let mut sections = Vec::with_capacity(items.len());
        let mut values = HashMap::new();
        for (si, item) in items.iter().enumerate() {
            let metrics = branch_metrics(row, trunk_x, content_x, radius, item.children.len());
            let children = item
                .children
                .iter()
                .zip(metrics)
                .enumerate()
                .map(|(ci, (child, metrics))| {
                    values.insert(
                        child.value.clone(),
                        ActiveRef {
                            section: si,
                            child: Some(ci),
                        },
                    );
                    ChildGeom {
                        value: child.value.clone(),
                        label: child.label.clone(),
                        icon: child.icon,
                        disabled: child.disabled,
                        metrics,
                    }
                })
                .collect();
            let section = SectionGeom {
                label: item.label.clone(),
                value: item.value.clone().or_else(|| item.href.clone()),
                disabled: item.disabled,
                children,
            };
            if let Some(value) = section.leaf_value() {
                values.insert(
                    value,
                    ActiveRef {
                        section: si,
                        child: None,
                    },
                );
            }
            sections.push(section);
        }
        Self {
            sections,
            values,
            row,
            trunk_x,
            content_x,
            radius,
        }
    }

    fn locate(&self, value: &str) -> Option<ActiveRef> {
        self.values.get(value).copied()
    }

    fn child(&self, child: ChildRef) -> Option<&ChildGeom> {
        self.sections
            .get(child.section)
            .and_then(|s| s.children.get(child.index))
    }
}

// ── Animation state ─────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug)]
struct Travel {
    from: Option<ChildRef>,
    from_v: f32,
    to: Option<ChildRef>,
    meet: f32,
    back: f32,
    forth: f32,
    start: Instant,
    dur: Duration,
    dest: Option<ActiveRef>,
}

#[derive(Clone, Copy, Debug)]
struct Fold {
    start: Instant,
    open: bool,
    from: f32,
}

#[derive(Clone, Copy, Debug)]
struct Chevron {
    start: Instant,
    from: f32,
    target: f32,
}

#[derive(Clone, Copy, Debug)]
struct Glide {
    from: f32,
    start: Instant,
    dur: Duration,
}

#[derive(Clone, Copy, Debug, Default)]
struct Marker {
    y: f32,
    shown: bool,
    section: Option<usize>,
    glide: Option<Glide>,
    grow: Option<Instant>,
}

#[derive(Default)]
struct BranchNavState {
    initialized: bool,
    last_open: HashSet<usize>,
    last_active: Option<SharedString>,
    settled: Option<ActiveRef>,
    travel: Option<Travel>,
    folds: HashMap<usize, Fold>,
    chevrons: HashMap<usize, Chevron>,
    marker: Marker,
    icon_pop: Option<(ChildRef, Instant)>,
    shakes: HashMap<RowRef, Instant>,
    hovered: Option<RowRef>,
}

/// How far a child's accent is lit, `0..=length`, during or after a trip.
fn travel_lit_at(travel: &Travel, at: Instant) -> (f32, f32) {
    let p = motion::progress(travel.start, travel.dur, at).clamp(0.0, 1.0);
    let e = motion::ease::IN_OUT.solve(p).clamp(0.0, 1.0);
    let d = (travel.back + travel.forth) * e;
    if d <= travel.back {
        ((travel.from_v - d).max(0.0), 0.0)
    } else {
        let from = if travel.from == travel.to {
            travel.from_v
        } else {
            0.0
        };
        (from, travel.meet + (d - travel.back))
    }
}

/// Openness (`0` closed, `1` open) of a fold at `at`, on `EASE.signature` / `power2.inOut`
/// (`branch-nav/engine.ts:719-728`).
fn fold_openness_at(fold: Fold, duration: Duration, at: Instant, reduced: bool) -> f32 {
    let target = if fold.open { 1.0 } else { 0.0 };
    if reduced || duration.is_zero() {
        return target;
    }
    let t = motion::progress(fold.start, duration, at).clamp(0.0, 1.0);
    let e = if fold.open {
        motion::ease::SIGNATURE.solve(t)
    } else {
        motion::gsap::POWER2_IN_OUT.solve(t)
    };
    (fold.from + (target - fold.from) * e).clamp(0.0, 1.0)
}

fn chevron_openness_at(chevron: Chevron, at: Instant, reduced: bool) -> f32 {
    if reduced {
        return chevron.target;
    }
    let t = motion::progress(chevron.start, BRANCH_NAV_CHEVRON_DURATION, at).clamp(0.0, 1.0);
    let e = motion::ease::SWATCH.solve(t).clamp(0.0, 1.0);
    (chevron.from + (chevron.target - chevron.from) * e).clamp(0.0, 1.0)
}

/// The marker's top and `scaleY` while it glides: `EASE.swatch` in `max(0.3 s, drawDuration)`, with
/// the stretch peaking halfway (`branch-nav/engine.ts:584-599`).
fn marker_glide_at(from: f32, to: f32, start: Instant, dur: Duration, at: Instant) -> (f32, f32) {
    let p = motion::progress(start, dur, at).clamp(0.0, 1.0);
    let e = motion::ease::SWATCH.solve(p).clamp(0.0, 1.0);
    let reach = ((to - from).abs() / 70.0).min(1.1);
    let stretch = 1.0 + reach * (PI * p).sin();
    (from + (to - from) * e, stretch)
}

/// The icon pop after the accent arrives: `1 -> 1.22` in `120 ms` `power2.out`, then back to `1` in
/// `450 ms` `EASE.click` (`branch-nav/engine.ts:603-612`).
fn icon_pop_scale(elapsed: f32) -> f32 {
    let up = BRANCH_NAV_ICON_UP.as_secs_f32();
    let down = BRANCH_NAV_ICON_DOWN.as_secs_f32();
    if elapsed < up {
        let p = (elapsed / up).clamp(0.0, 1.0);
        1.0 + 0.22 * motion::gsap::POWER2_OUT.solve(p)
    } else {
        let p = ((elapsed - up) / down).clamp(0.0, 1.0);
        1.22 + (1.0 - 1.22) * motion::ease::CLICK.solve(p)
    }
}

#[derive(Clone, Copy, Debug)]
struct FoldVisual {
    p: f32,
    open: bool,
}

#[derive(Clone, Copy, Debug)]
struct MarkerVisual {
    y: f32,
    stretch: f32,
    grow: f32,
    opacity: f32,
}

struct Snapshot {
    folds: HashMap<usize, FoldVisual>,
    lit: HashMap<ChildRef, f32>,
    marker: MarkerVisual,
    icon_pop: Option<(ChildRef, f32)>,
    hovered: Option<RowRef>,
    shakes: HashMap<RowRef, Instant>,
    running: bool,
}

impl BranchNavState {
    fn fold_openness(
        &self,
        index: usize,
        open: &HashSet<usize>,
        duration: Duration,
        at: Instant,
        reduced: bool,
    ) -> f32 {
        match self.folds.get(&index) {
            Some(fold) => fold_openness_at(*fold, duration, at, reduced),
            None => {
                if open.contains(&index) {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    fn chevron_openness(
        &self,
        index: usize,
        open: &HashSet<usize>,
        at: Instant,
        reduced: bool,
    ) -> f32 {
        match self.chevrons.get(&index) {
            Some(chevron) => chevron_openness_at(*chevron, at, reduced),
            None => {
                if open.contains(&index) {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    fn current_head(&self, model: &Model, at: Instant) -> Option<(ChildRef, f32)> {
        if let Some(travel) = &self.travel {
            let (from_lit, to_lit) = travel_lit_at(travel, at);
            if to_lit > 0.01
                && let Some(to) = travel.to
            {
                return Some((to, to_lit));
            }
            if from_lit > 0.01
                && let Some(from) = travel.from
            {
                return Some((from, from_lit));
            }
            None
        } else {
            self.settled.and_then(|active| {
                active.child.map(|ci| {
                    let child = ChildRef {
                        section: active.section,
                        index: ci,
                    };
                    let len = model.child(child).map(|c| c.metrics.length).unwrap_or(0.0);
                    (child, len)
                })
            })
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn sync(
        &mut self,
        model: &Model,
        active: Option<&SharedString>,
        open: &HashSet<usize>,
        draw_duration: Duration,
        fold_duration: Duration,
        marker_height: f32,
        gap: f32,
        at: Instant,
        animate: bool,
        reduced: bool,
    ) -> Snapshot {
        let active_ref = active.and_then(|value| model.locate(value));

        if !self.initialized {
            self.initialized = true;
            self.last_open = open.clone();
            self.last_active = active.cloned();
            self.settled = active_ref;
            self.marker.shown = active_ref.is_some();
            self.marker.section = active_ref.map(|r| r.section);
        } else {
            // Folds and chevrons start where they are, so retargeting never jumps.
            let last_open = self.last_open.clone();
            for index in last_open.symmetric_difference(open).copied() {
                let is_open = open.contains(&index);
                let from = self.fold_openness(index, open, fold_duration, at, reduced);
                let chevron_from = self.chevron_openness(index, open, at, reduced);
                if reduced || fold_duration.is_zero() {
                    self.folds.remove(&index);
                    self.chevrons.remove(&index);
                } else {
                    self.folds.insert(
                        index,
                        Fold {
                            start: at,
                            open: is_open,
                            from,
                        },
                    );
                    self.chevrons.insert(
                        index,
                        Chevron {
                            start: at,
                            from: chevron_from,
                            target: if is_open { 1.0 } else { 0.0 },
                        },
                    );
                }
            }
            self.last_open = open.clone();

            if self.last_active.as_ref() != active {
                let (from, from_v) = self
                    .current_head(model, at)
                    .map(|(child, v)| (Some(child), v))
                    .unwrap_or((None, 0.0));
                let to = active_ref.and_then(|r| {
                    r.child.map(|ci| ChildRef {
                        section: r.section,
                        index: ci,
                    })
                });
                let meet = match (from, to) {
                    (Some(a), Some(b)) if a.section == b.section => {
                        let a_start = model.child(a).map(|c| c.metrics.start).unwrap_or(0.0);
                        let b_start = model.child(b).map(|c| c.metrics.start).unwrap_or(0.0);
                        from_v.min(a_start).min(b_start)
                    }
                    _ => 0.0,
                };
                let back = from.map(|_| (from_v - meet).max(0.0)).unwrap_or(0.0);
                let forth = to
                    .and_then(|child| model.child(child))
                    .map(|c| (c.metrics.length - meet).max(0.0))
                    .unwrap_or(0.0);
                if reduced || draw_duration.is_zero() || back + forth < 0.5 {
                    self.travel = None;
                    self.settled = active_ref;
                } else {
                    self.travel = Some(Travel {
                        from,
                        from_v,
                        to,
                        meet,
                        back,
                        forth,
                        start: at,
                        dur: draw_duration,
                        dest: active_ref,
                    });
                }

                let section = active_ref.map(|r| r.section);
                if self.marker.section != section {
                    if self.marker.shown && animate && !reduced {
                        self.marker.glide = Some(Glide {
                            from: self.marker.y,
                            start: at,
                            dur: draw_duration.max(BRANCH_NAV_MARKER_MIN_DURATION),
                        });
                    }
                    self.marker.section = section;
                }
                if !self.marker.shown && active_ref.is_some() {
                    self.marker.shown = true;
                    if animate && !reduced {
                        self.marker.grow = Some(at);
                    }
                }
                if active_ref.is_none() {
                    self.marker.shown = false;
                    self.marker.glide = None;
                    self.marker.grow = None;
                }
                self.last_active = active.cloned();
            }
        }

        // Finish trips: settle the route and pop the arriving icon.
        if let Some(travel) = self.travel
            && motion::progress(travel.start, travel.dur, at) >= 1.0
        {
            if let Some(child) = travel.to
                && model.child(child).is_some_and(|c| c.icon.is_some())
                && !reduced
            {
                self.icon_pop = Some((child, at));
            }
            self.settled = travel.dest;
            self.travel = None;
        }

        // Fold / chevron visuals and pruning.
        let mut folds = HashMap::new();
        let mut remove_folds = Vec::new();
        for (index, fold) in &self.folds {
            let p = fold_openness_at(*fold, fold_duration, at, reduced);
            let done = if fold.open { p >= 1.0 } else { p <= 0.0 };
            folds.insert(*index, FoldVisual { p, open: fold.open });
            if done || reduced {
                remove_folds.push(*index);
            }
        }
        for index in remove_folds {
            self.folds.remove(&index);
        }
        let mut chevrons_running = false;
        let mut remove_chevrons = Vec::new();
        for (index, chevron) in &self.chevrons {
            let p = motion::progress(chevron.start, BRANCH_NAV_CHEVRON_DURATION, at);
            if p >= 1.0 || reduced {
                remove_chevrons.push(*index);
            } else {
                chevrons_running = true;
            }
        }
        for index in remove_chevrons {
            self.chevrons.remove(&index);
        }

        // Section tops (what the marker and the canvas measure against).
        let mut tops = vec![0.0; model.sections.len()];
        let mut y = 0.0;
        for (index, section) in model.sections.iter().enumerate() {
            tops[index] = y;
            let p = folds
                .get(&index)
                .map(|v| v.p)
                .unwrap_or(if open.contains(&index) { 1.0 } else { 0.0 });
            y += model.row;
            if section.has_children() {
                y += section.children.len() as f32 * model.row * p;
            }
            if index + 1 < model.sections.len() {
                y += gap;
            }
        }

        // Marker.
        let target = active_ref.map(|r| {
            tops.get(r.section).copied().unwrap_or(0.0) + (model.row - marker_height) / 2.0
        });
        let mut glide_running = false;
        let mut stretch = 1.0;
        if let Some(target) = target {
            if let Some(glide) = self.marker.glide {
                let p = motion::progress(glide.start, glide.dur, at);
                if p >= 1.0 || reduced {
                    self.marker.glide = None;
                    self.marker.y = target;
                } else {
                    let (y, current) =
                        marker_glide_at(glide.from, target, glide.start, glide.dur, at);
                    self.marker.y = y;
                    stretch = current;
                    glide_running = true;
                }
            } else {
                self.marker.y = target;
            }
        } else {
            self.marker.shown = false;
        }
        let mut grow_running = false;
        let mut grow = 1.0;
        if let Some(start) = self.marker.grow {
            let p = motion::progress(start, BRANCH_NAV_MARKER_GROW_DURATION, at);
            if p >= 1.0 || reduced {
                self.marker.grow = None;
            } else {
                grow = motion::ease::POP.solve(p).max(0.001);
                grow_running = true;
            }
        }
        let marker = MarkerVisual {
            y: self.marker.y,
            stretch,
            grow,
            opacity: if self.marker.shown { 1.0 } else { 0.0 },
        };

        // Icon pop.
        let mut icon_pop_running = false;
        let mut icon_pop = None;
        if let Some((child, start)) = self.icon_pop {
            let elapsed = at.saturating_duration_since(start).as_secs_f32();
            let total = (BRANCH_NAV_ICON_UP + BRANCH_NAV_ICON_DOWN).as_secs_f32();
            if elapsed >= total || reduced {
                self.icon_pop = None;
            } else {
                icon_pop = Some((child, icon_pop_scale(elapsed)));
                icon_pop_running = true;
            }
        }

        // Shakes.
        let mut running_shake = false;
        self.shakes.retain(|_, start| {
            let p = motion::progress(*start, SHAKE_DURATION, at);
            if p < 1.0 && !reduced {
                running_shake = true;
                true
            } else {
                false
            }
        });

        let lit = if let Some(travel) = &self.travel {
            let (from_lit, to_lit) = travel_lit_at(travel, at);
            let mut map = HashMap::new();
            if let Some(from) = travel.from {
                map.insert(from, from_lit);
            }
            if let Some(to) = travel.to {
                map.insert(to, to_lit);
            }
            map
        } else if let Some(active) = self.settled {
            match active.child {
                Some(index) => {
                    let child = ChildRef {
                        section: active.section,
                        index,
                    };
                    let len = model.child(child).map(|c| c.metrics.length).unwrap_or(0.0);
                    HashMap::from([(child, len)])
                }
                None => HashMap::new(),
            }
        } else {
            HashMap::new()
        };

        let travel_running = self
            .travel
            .is_some_and(|travel| motion::progress(travel.start, travel.dur, at) < 1.0 && !reduced);
        let folds_running = !self.folds.is_empty() && !reduced;
        let running = travel_running
            || folds_running
            || chevrons_running
            || glide_running
            || grow_running
            || icon_pop_running
            || running_shake;

        Snapshot {
            folds,
            lit,
            marker,
            icon_pop,
            hovered: self.hovered,
            shakes: self.shakes.clone(),
            running,
        }
    }
}

// ── Row actions and keyboard ────────────────────────────────────────────────

#[derive(Clone)]
enum RowAction {
    Toggle { index: usize, open: bool },
    Select { value: SharedString, disabled: bool },
}

struct SectionNav {
    has_children: bool,
    open: bool,
}

struct NavSignals {
    state: gpui::Entity<BranchNavState>,
    actions: HashMap<RowRef, RowAction>,
    visible: Vec<RowRef>,
    handles: HashMap<RowRef, gpui::FocusHandle>,
    sections: Vec<SectionNav>,
    on_select: Option<SelectFn>,
    on_toggle: Option<ToggleFn>,
}

impl NavSignals {
    fn activate(&self, row: RowRef, window: &mut Window, cx: &mut App) {
        let Some(action) = self.actions.get(&row) else {
            return;
        };
        match action.clone() {
            RowAction::Toggle { index, open } => {
                if !open {
                    // A section that closes under the focus gives it back to its header.
                    let header = RowRef::Header(index);
                    let header_handle = self.handles.get(&header);
                    let had_child_focus = self.visible.iter().any(|r| {
                        matches!(r, RowRef::Child(s, _) if *s == index)
                            && self.handles.get(r).is_some_and(|h| h.is_focused(window))
                    });
                    if had_child_focus && let Some(handle) = header_handle {
                        window.focus(handle);
                    }
                }
                if let Some(callback) = &self.on_toggle {
                    callback(index, open, window, cx);
                }
            }
            RowAction::Select { value, disabled } => {
                if disabled {
                    let start = motion::now();
                    self.state.update(cx, |state, _| {
                        state.shakes.insert(row, start);
                    });
                    window.refresh();
                } else if let Some(callback) = &self.on_select {
                    callback(value, window, cx);
                }
            }
        }
    }

    fn key(&self, row: RowRef, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        let Some(position) = self.visible.iter().position(|r| *r == row) else {
            return;
        };
        let focus_at = |index: usize, window: &mut Window| {
            if let Some(target) = self.visible.get(index)
                && let Some(handle) = self.handles.get(target)
            {
                window.focus(handle);
            }
        };
        match event.keystroke.key.as_str() {
            "down" => focus_at(
                (position + 1).min(self.visible.len().saturating_sub(1)),
                window,
            ),
            "up" => focus_at(position.saturating_sub(1), window),
            "home" => focus_at(0, window),
            "end" => focus_at(self.visible.len().saturating_sub(1), window),
            "right" => match row {
                RowRef::Header(index) => {
                    let Some(section) = self.sections.get(index) else {
                        return;
                    };
                    if !section.has_children {
                        return;
                    }
                    if !section.open {
                        self.activate(row, window, cx);
                    } else if let Some(RowRef::Child(child_section, _)) =
                        self.visible.get(position + 1)
                        && *child_section == index
                    {
                        focus_at(position + 1, window);
                    } else {
                        return;
                    }
                }
                RowRef::Child(_, _) => return,
            },
            "left" => match row {
                RowRef::Header(index) => {
                    let Some(section) = self.sections.get(index) else {
                        return;
                    };
                    if section.has_children && section.open {
                        self.activate(row, window, cx);
                    } else {
                        return;
                    }
                }
                RowRef::Child(section, _) => {
                    if let Some(handle) = self.handles.get(&RowRef::Header(section)) {
                        window.focus(handle);
                    } else {
                        return;
                    }
                }
            },
            _ => return,
        }
        cx.stop_propagation();
    }
}

// ── Painting ────────────────────────────────────────────────────────────────

struct ChildPaint {
    start: f32,
    elbow_len: f32,
    lit: f32,
    tinted: bool,
}

struct SectionPaint {
    trunk_x: f32,
    trunk_len: f32,
    reveal: f32,
    width: f32,
    line: Rgba,
    tint: Rgba,
    accent: Rgba,
    children: Vec<ChildPaint>,
}

fn push_elbow(points: &mut Vec<[f32; 2]>, x: f32, start: f32, radius: f32, end: f32) {
    points.clear();
    points.push([x, start]);
    if radius > 0.01 {
        const SEGMENTS: usize = 16;
        let cx = x + radius;
        for k in 1..=SEGMENTS {
            let theta = PI - FRAC_PI_2 * (k as f32 / SEGMENTS as f32);
            points.push([cx + radius * theta.cos(), start + radius * theta.sin()]);
        }
    }
    points.push([end, start + radius]);
}

fn push_route(points: &mut Vec<[f32; 2]>, x: f32, start: f32, radius: f32, end: f32) {
    points.clear();
    points.push([x, 0.0]);
    if radius > 0.01 {
        const SEGMENTS: usize = 16;
        let cx = x + radius;
        points.push([x, start]);
        for k in 1..=SEGMENTS {
            let theta = PI - FRAC_PI_2 * (k as f32 / SEGMENTS as f32);
            points.push([cx + radius * theta.cos(), start + radius * theta.sin()]);
        }
    } else {
        points.push([x, start]);
    }
    points.push([end, start + radius]);
}

fn paint_polyline(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    points: &[[f32; 2]],
    visible: f32,
    width: f32,
    color: Rgba,
) {
    if visible <= 0.01 || points.len() < 2 {
        return;
    }
    let mut builder = PathBuilder::stroke(px(width));
    let mut first = true;
    trim_polyline(points, visible, |p| {
        let mapped = point(bounds.origin.x + px(p[0]), bounds.origin.y + px(p[1]));
        if first {
            builder.move_to(mapped);
            first = false;
        } else {
            builder.line_to(mapped);
        }
    });
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

// ── Rendering ───────────────────────────────────────────────────────────────

fn fade(color: Rgba, factor: f32) -> Hsla {
    Hsla::from(color).opacity(factor)
}

fn row_id(nav: &ElementId, row: RowRef) -> ElementId {
    let key = match row {
        RowRef::Header(index) => format!("header-{index}"),
        RowRef::Child(section, index) => format!("child-{section}-{index}"),
    };
    ElementId::NamedChild(Box::new(nav.clone()), SharedString::from(key))
}

impl RenderOnce for BranchNav {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let BranchNav {
            base,
            id,
            theme: t,
            items,
            active,
            open,
            row_height,
            indent,
            trunk,
            radius,
            line_width,
            font_size,
            draw_duration,
            fold_duration,
            empty_text,
            focusable,
            on_select,
            on_toggle,
        } = self;
        let c = t.colors;
        let ty = t.typography;
        let at = motion::now();
        let reduced = motion::reduced_motion();
        let row = row_height.max(12.0);
        let marker_height = (font_size + 1.0) * 1.2;
        let gap = 6.0;

        let model = Model::build(&items, row, indent, trunk, radius);

        // The web picks the first enabled child of the first open section when no value is active
        // (`engine.ts:788-801`).
        let active_value: Option<SharedString> = active
            .filter(|value| model.values.contains_key(value))
            .or_else(|| {
                model
                    .sections
                    .iter()
                    .enumerate()
                    .find(|(index, section)| open.contains(index) && section.has_children())
                    .and_then(|(_, section)| {
                        section
                            .children
                            .iter()
                            .find(|child| !child.disabled)
                            .map(|child| child.value.clone())
                    })
            });

        let state_id = ElementId::NamedChild(
            Box::new(id.clone()),
            SharedString::new_static("branch-nav-state"),
        );
        let state_entity = window.use_keyed_state(state_id, cx, |_, _| BranchNavState::default());
        let snapshot = state_entity.update(cx, |state, _| {
            state.sync(
                &model,
                active_value.as_ref(),
                &open,
                draw_duration,
                fold_duration,
                marker_height,
                gap,
                at,
                true,
                reduced,
            )
        });

        if snapshot.running {
            motion::request_frame(window);
        }

        let ink = c.text;
        let ink_h = Hsla::from(ink);
        let accent = c.accent;
        let accent_h = Hsla::from(accent);
        let line = Lerp::lerp(c.bg, c.text, 0.22);
        let hover_ink = fade(ink, 0.9);
        let idle_ink = fade(ink, 0.56);
        let icon_idle = fade(ink, 0.5);
        let tint = Lerp::lerp(line, ink, 0.48);

        // Visible rows in the web's `visibleRows()` order (`engine.ts:852-859`).
        let mut visible = Vec::new();
        for (index, section) in model.sections.iter().enumerate() {
            visible.push(RowRef::Header(index));
            if open.contains(&index) {
                for child in 0..section.children.len() {
                    visible.push(RowRef::Child(index, child));
                }
            }
        }

        let mut handles = HashMap::new();
        if focusable {
            for row_ref in &visible {
                let element = row_id(&id, *row_ref);
                handles.insert(*row_ref, focus::handle(window, cx, &element));
            }
        }

        let mut actions = HashMap::new();
        let mut sections = Vec::with_capacity(model.sections.len());
        for (index, section) in model.sections.iter().enumerate() {
            let is_open = open.contains(&index);
            if section.has_children() {
                actions.insert(
                    RowRef::Header(index),
                    RowAction::Toggle {
                        index,
                        open: !is_open,
                    },
                );
            } else if let Some(value) = section.leaf_value() {
                actions.insert(
                    RowRef::Header(index),
                    RowAction::Select {
                        value,
                        disabled: section.disabled,
                    },
                );
            }
            for (ci, child) in section.children.iter().enumerate() {
                actions.insert(
                    RowRef::Child(index, ci),
                    RowAction::Select {
                        value: child.value.clone(),
                        disabled: child.disabled,
                    },
                );
            }
            sections.push(SectionNav {
                has_children: section.has_children(),
                open: is_open,
            });
        }

        let signals = Rc::new(NavSignals {
            state: state_entity.clone(),
            actions,
            visible,
            handles,
            sections,
            on_select,
            on_toggle,
        });

        // Root rail + marker, behind the rows.
        let rail_inset = row * 0.22;
        let marker = snapshot.marker;
        let line_width_v = line_width.max(0.5);
        let marker_width = line_width_v + 1.0;
        let has_sections = !model.sections.is_empty();
        let rail_layer = canvas(
            |_, _, _| (),
            move |bounds: Bounds<Pixels>, (), window, _| {
                if !has_sections {
                    return;
                }
                let top = bounds.origin.y + px(rail_inset);
                let bottom = bounds.origin.y + bounds.size.height - px(rail_inset);
                if bottom > top {
                    let x = bounds.origin.x;
                    window.paint_quad(
                        fill(
                            Bounds::new(point(x, top), size(px(line_width_v), bottom - top)),
                            line,
                        )
                        .corner_radii(px(line_width_v / 2.0)),
                    );
                }
                if marker.opacity <= 0.01 || marker.y < -1.0 {
                    return;
                }
                let height = marker_height * marker.stretch * marker.grow;
                let center = bounds.origin.y + px(marker.y) + px(marker_height / 2.0);
                let top = center - px(height / 2.0);
                let x = bounds.origin.x + px(line_width_v / 2.0) - px(marker_width / 2.0);
                window.paint_quad(
                    fill(
                        Bounds::new(point(x, top), size(px(marker_width), px(height))),
                        fade(accent, marker.opacity),
                    )
                    .corner_radii(px(marker_width / 2.0)),
                );
            },
        )
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full();

        let mut section_elements: Vec<gpui::AnyElement> = Vec::with_capacity(model.sections.len());
        for (index, section) in model.sections.iter().enumerate() {
            let (fold_p, fold_open) =
                snapshot
                    .folds
                    .get(&index)
                    .map(|v| (v.p, v.open))
                    .unwrap_or((
                        if open.contains(&index) { 1.0 } else { 0.0 },
                        open.contains(&index),
                    ));
            let is_open = open.contains(&index);
            let chevron_open = state_entity.update(cx, |state, _| {
                state.chevron_openness(index, &open, at, reduced)
            });

            let header_ref = RowRef::Header(index);
            let header_id = row_id(&id, header_ref);
            let header_handle = signals.handles.get(&header_ref).cloned();
            let header_focused = header_handle
                .as_ref()
                .is_some_and(|handle| handle.is_focused(window));
            let header_hovered = snapshot.hovered == Some(header_ref);
            let shake = snapshot.shakes.get(&header_ref).copied();
            let shake_x = shake_offset_at(shake, 3.0, SHAKE_DURATION, at);

            let mut header = div()
                .id(header_id.clone())
                .w_full()
                .h(px(row))
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(font_size * 0.6))
                .pl(px(BRANCH_NAV_GUTTER + BRANCH_NAV_PAD))
                .pr(px(BRANCH_NAV_PAD))
                .rounded(px(Radius::PILL))
                .text_size(px(font_size + 1.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if section.disabled {
                    fade(ink, 0.28)
                } else {
                    ink_h
                })
                .relative()
                .left(px(shake_x))
                .when(section.disabled, |d| {
                    d.cursor(gpui::CursorStyle::OperationNotAllowed)
                })
                .when(!section.disabled, |d| d.cursor_pointer())
                .child(
                    div()
                        .min_w(px(0.0))
                        .flex_shrink()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(section.label.clone()),
                );
            if section.has_children() {
                let closed = !fold_open;
                let opacity = if header_hovered || header_focused {
                    0.8
                } else if closed {
                    0.55
                } else {
                    0.0
                };
                let angle = -FRAC_PI_2 * (1.0 - chevron_open);
                let mut chevron = icon_in(
                    IconSet::Stroke,
                    Icon::ChevronDown,
                    (font_size + 1.0) * 0.95,
                    fade(ink, 0.6),
                )
                .with_transformation(Transformation::rotate(radians(angle)));
                chevron = chevron.opacity(opacity);
                header = header.child(div().flex_none().child(chevron));
            }

            let hover_state = state_entity.clone();
            let hover_row = header_ref;
            header = header.on_hover(move |inside, window, cx| {
                let target = inside.then_some(hover_row);
                let changed = hover_state.update(cx, |state, _| {
                    if state.hovered == target {
                        false
                    } else {
                        state.hovered = target;
                        true
                    }
                });
                if changed {
                    window.refresh();
                }
            });
            let click_signals = signals.clone();
            let click_row = header_ref;
            header = header.on_click(move |_: &ClickEvent, window, cx| {
                click_signals.activate(click_row, window, cx);
            });
            let key_signals = signals.clone();
            let key_row = header_ref;
            header = header.on_key_down(move |event, window, cx| {
                key_signals.key(key_row, event, window, cx);
            });
            let header = focus::wire(
                header,
                header_handle,
                &header_id,
                Radius::PILL,
                t.focus_ring(),
            );

            let group = if section.has_children() && (fold_p > 0.001 || is_open) {
                let section_paint = SectionPaint {
                    trunk_x: model.trunk_x,
                    trunk_len: section
                        .children
                        .last()
                        .map(|child| child.metrics.trunk_len)
                        .unwrap_or(0.0),
                    reveal: if fold_p >= 1.0 {
                        f32::INFINITY
                    } else {
                        fold_p
                            * section
                                .children
                                .last()
                                .map(|c| c.metrics.longest)
                                .unwrap_or(0.0)
                    },
                    width: line_width.max(0.5),
                    line,
                    tint,
                    accent,
                    children: section
                        .children
                        .iter()
                        .enumerate()
                        .map(|(ci, child)| {
                            let child_ref = ChildRef {
                                section: index,
                                index: ci,
                            };
                            let handle_focused = signals
                                .handles
                                .get(&RowRef::Child(index, ci))
                                .is_some_and(|handle| handle.is_focused(window));
                            ChildPaint {
                                start: child.metrics.start,
                                elbow_len: child.metrics.elbow_len,
                                lit: snapshot.lit.get(&child_ref).copied().unwrap_or(0.0),
                                tinted: snapshot.hovered == Some(RowRef::Child(index, ci))
                                    || handle_focused,
                            }
                        })
                        .collect(),
                };
                let dots_radius = model.radius;
                let paint_end =
                    (model.content_x - BRANCH_NAV_GAP).max(model.trunk_x + dots_radius + 2.0);
                let layer = canvas(
                    |_, _, _| (),
                    move |bounds: Bounds<Pixels>, (), window, _| {
                        let mut points: Vec<[f32; 2]> = Vec::with_capacity(24);
                        let trunk_visible =
                            section_paint.trunk_len.min(section_paint.reveal).max(0.0);
                        if trunk_visible > 0.01 {
                            paint_polyline(
                                window,
                                bounds,
                                &[
                                    [section_paint.trunk_x, 0.0],
                                    [section_paint.trunk_x, section_paint.trunk_len],
                                ],
                                trunk_visible,
                                section_paint.width,
                                section_paint.line,
                            );
                        }
                        for child in &section_paint.children {
                            let visible =
                                (section_paint.reveal - child.start).clamp(0.0, child.elbow_len);
                            if visible > 0.01 {
                                push_elbow(
                                    &mut points,
                                    section_paint.trunk_x,
                                    child.start,
                                    dots_radius,
                                    paint_end,
                                );
                                paint_polyline(
                                    window,
                                    bounds,
                                    &points,
                                    visible,
                                    section_paint.width,
                                    if child.tinted {
                                        section_paint.tint
                                    } else {
                                        section_paint.line
                                    },
                                );
                            }
                        }
                        for child in &section_paint.children {
                            let visible = child.lit.min(section_paint.reveal).max(0.0);
                            if visible > 0.01 {
                                push_route(
                                    &mut points,
                                    section_paint.trunk_x,
                                    child.start,
                                    dots_radius,
                                    paint_end,
                                );
                                paint_polyline(
                                    window,
                                    bounds,
                                    &points,
                                    visible,
                                    section_paint.width,
                                    section_paint.accent,
                                );
                            }
                        }
                    },
                )
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .w(px(model.content_x))
                .h(px(section.children.len() as f32 * row));

                let count = section.children.len() as f32;
                let duration_secs = fold_duration.as_secs_f32();
                let stagger = if fold_open {
                    (duration_secs / count / 2.0).min(0.04)
                } else {
                    (duration_secs / count / 3.0).min(0.025)
                };
                let stagger_p = if duration_secs > 0.0 {
                    stagger / duration_secs
                } else {
                    0.0
                };
                let span = (1.0 - (count - 1.0) * stagger_p).max(0.01);

                let mut rows = Vec::with_capacity(section.children.len());
                for (ci, child) in section.children.iter().enumerate() {
                    let child_ref = RowRef::Child(index, ci);
                    let child_id = row_id(&id, child_ref);
                    let child_handle = signals.handles.get(&child_ref).cloned();
                    let child_focused = child_handle
                        .as_ref()
                        .is_some_and(|handle| handle.is_focused(window));
                    let child_hovered = snapshot.hovered == Some(child_ref);
                    let active_here = active_value.as_ref() == Some(&child.value);
                    let j = if fold_open {
                        ci as f32
                    } else {
                        (section.children.len() - 1 - ci) as f32
                    };
                    let local = ((fold_p - j * stagger_p) / span).clamp(0.0, 1.0);
                    let opacity = if reduced { 1.0 } else { local };
                    let shift = if fold_open {
                        -6.0 * (1.0 - local)
                    } else {
                        -4.0 * (1.0 - local)
                    };
                    let shake = snapshot.shakes.get(&child_ref).copied();
                    let shake_x = shake_offset_at(shake, 3.0, SHAKE_DURATION, at);
                    let color = if child.disabled {
                        fade(ink, 0.28)
                    } else if active_here {
                        accent_h
                    } else if child_hovered || child_focused {
                        hover_ink
                    } else {
                        idle_ink
                    };
                    let icon_color = if child.disabled {
                        fade(ink, 0.28)
                    } else if active_here {
                        accent_h
                    } else if child_hovered || child_focused {
                        fade(ink, 0.8)
                    } else {
                        icon_idle
                    };
                    let icon_scale = snapshot
                        .icon_pop
                        .filter(|(pop, _)| {
                            *pop == ChildRef {
                                section: index,
                                index: ci,
                            }
                        })
                        .map(|(_, scale)| scale)
                        .unwrap_or(1.0);

                    let mut label_row = div()
                        .id(child_id.clone())
                        .w_full()
                        .h(px(row))
                        .flex_none()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(font_size * 0.6))
                        .pl(px(model.content_x))
                        .pr(px(BRANCH_NAV_PAD))
                        .rounded(px(Radius::PILL))
                        .text_size(px(font_size))
                        .font_weight(if active_here {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(color)
                        .opacity(opacity)
                        .relative()
                        .left(px(shift + shake_x))
                        .when(child.disabled, |d| {
                            d.cursor(gpui::CursorStyle::OperationNotAllowed)
                        })
                        .when(!child.disabled, |d| d.cursor_pointer())
                        .when_some(child.icon, |d, icon| {
                            let mut svg =
                                icon_in(IconSet::Stroke, icon, font_size + 3.0, icon_color);
                            if (icon_scale - 1.0).abs() > 0.001 {
                                svg = svg.with_transformation(Transformation::scale(size(
                                    icon_scale, icon_scale,
                                )));
                            }
                            d.child(div().flex_none().child(svg))
                        })
                        .child(
                            div()
                                .min_w(px(0.0))
                                .flex_shrink()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(child.label.clone()),
                        );

                    let hover_state = state_entity.clone();
                    label_row = label_row.on_hover(move |inside, window, cx| {
                        let target = inside.then_some(child_ref);
                        let changed = hover_state.update(cx, |state, _| {
                            if state.hovered == target {
                                false
                            } else {
                                state.hovered = target;
                                true
                            }
                        });
                        if changed {
                            window.refresh();
                        }
                    });
                    let click_signals = signals.clone();
                    label_row = label_row.on_click(move |_: &ClickEvent, window, cx| {
                        click_signals.activate(child_ref, window, cx);
                    });
                    let key_signals = signals.clone();
                    label_row = label_row.on_key_down(move |event, window, cx| {
                        key_signals.key(child_ref, event, window, cx);
                    });
                    let label_row = focus::wire(
                        label_row,
                        child_handle,
                        &child_id,
                        Radius::PILL,
                        t.focus_ring(),
                    );
                    rows.push(label_row.into_any_element());
                }

                let height = count
                    * row
                    * if reduced {
                        if is_open { 1.0 } else { 0.0 }
                    } else {
                        fold_p
                    };
                Some(
                    div()
                        .relative()
                        .w_full()
                        .overflow_hidden()
                        .h(px(height))
                        .child(layer)
                        .children(rows),
                )
            } else {
                None
            };

            section_elements.push(
                div()
                    .relative()
                    .w_full()
                    .when(index > 0, |d| d.mt(px(gap)))
                    .child(header)
                    .children(group)
                    .into_any_element(),
            );
        }

        let empty = if model.sections.is_empty() {
            Some(
                div()
                    .py(px(8.0))
                    .pl(px(BRANCH_NAV_GUTTER + BRANCH_NAV_PAD))
                    .text_size(px(font_size))
                    .text_color(fade(ink, 0.5))
                    .child(empty_text),
            )
        } else {
            None
        };

        base.id(id)
            .relative()
            .flex()
            .flex_col()
            .font_family(ty.ui_family)
            .text_size(px(font_size))
            .line_height(px(font_size * 1.25))
            .text_color(ink)
            .child(rail_layer)
            .children(section_elements)
            .children(empty)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext, Window, div, px};

    use super::*;
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override,
    };
    use crate::testing::{open_window, press};

    fn sample_items() -> Vec<BranchNavItem> {
        vec![
            BranchNavItem::new("Primeros pasos").children(vec![
                BranchNavChild::new("instalacion", "Instalación").icon(Icon::Download),
                BranchNavChild::new("temas", "Temas").icon(Icon::Appearance),
                BranchNavChild::new("beta", "Beta").disabled(true),
            ]),
            BranchNavItem::new("Componentes").children(vec![
                BranchNavChild::new("botones", "Botones").icon(Icon::Star),
                BranchNavChild::new("capas", "Capas").icon(Icon::Layers),
            ]),
            BranchNavItem::new("Ayuda").value("ayuda"),
        ]
    }

    #[test]
    fn geometry_matches_the_web_engine() {
        let text_x = BRANCH_NAV_GUTTER + BRANCH_NAV_PAD;
        let trunk_x = text_x + 14.0;
        let content_x = text_x + 40.0;
        let metrics = branch_metrics(36.0, trunk_x, content_x, 10.0, 3);
        // engine.ts:490-504: start = cy - r, arc = πr/2, end = max(x + r + 2, indent - 7).
        assert_eq!(metrics[0].start, 8.0);
        assert!(
            (metrics[0].elbow_len
                - (FRAC_PI_2 * 10.0 + (content_x - BRANCH_NAV_GAP - trunk_x - 10.0)))
                .abs()
                < 1e-4
        );
        assert_eq!(metrics[2].trunk_len, metrics[2].start);
        assert_eq!(metrics[2].longest, metrics[2].length);
    }

    #[test]
    fn travel_retracts_then_draws() {
        let start = Instant::now();
        let travel = Travel {
            from: Some(ChildRef {
                section: 0,
                index: 0,
            }),
            from_v: 60.0,
            to: Some(ChildRef {
                section: 0,
                index: 1,
            }),
            meet: 10.0,
            back: 50.0,
            forth: 60.0,
            start,
            dur: Duration::from_millis(400),
            dest: Some(ActiveRef {
                section: 0,
                child: Some(1),
            }),
        };
        let (from, to) = travel_lit_at(&travel, start);
        assert_eq!((from, to), (60.0, 0.0));
        let (from, to) = travel_lit_at(&travel, start + Duration::from_millis(400));
        assert_eq!(from, 0.0);
        assert!((to - 70.0).abs() < 1e-3);
    }

    #[test]
    fn marker_glide_stretches_and_lands() {
        let start = Instant::now();
        let (y, stretch) = marker_glide_at(0.0, 100.0, start, Duration::from_millis(400), start);
        assert_eq!(y, 0.0);
        assert_eq!(stretch, 1.0);
        let (_y, stretch) = marker_glide_at(
            0.0,
            100.0,
            start,
            Duration::from_millis(400),
            start + Duration::from_millis(200),
        );
        assert!(stretch > 1.0, "{stretch}");
        let (y, stretch) = marker_glide_at(
            0.0,
            100.0,
            start,
            Duration::from_millis(400),
            start + Duration::from_millis(400),
        );
        assert!((y - 100.0).abs() < 1e-3);
        assert!((stretch - 1.0).abs() < 1e-6);
    }

    #[test]
    fn icon_pop_rises_then_returns() {
        assert!((icon_pop_scale(0.0) - 1.0).abs() < 1e-6);
        assert!(icon_pop_scale(0.12) > 1.2);
        let end = (BRANCH_NAV_ICON_UP + BRANCH_NAV_ICON_DOWN).as_secs_f32();
        assert!((icon_pop_scale(end) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn fold_lands_at_both_ends() {
        let start = Instant::now();
        let fold = Fold {
            start,
            open: true,
            from: 0.0,
        };
        assert_eq!(
            fold_openness_at(fold, Duration::from_millis(300), start, false),
            0.0
        );
        assert_eq!(
            fold_openness_at(
                fold,
                Duration::from_millis(300),
                start + Duration::from_millis(300),
                false
            ),
            1.0
        );
        assert_eq!(
            fold_openness_at(fold, Duration::from_millis(300), start, true),
            1.0
        );
    }

    struct BranchHarness {
        open: HashSet<usize>,
        active: Option<SharedString>,
        select: Rc<RefCell<Vec<String>>>,
        toggle: Rc<RefCell<Vec<(usize, bool)>>>,
    }

    impl Render for BranchHarness {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::dark();
            let this_select = cx.entity();
            let this_toggle = cx.entity();
            let select = self.select.clone();
            let toggle = self.toggle.clone();
            div().w(px(260.0)).child(
                BranchNav::new("bn-test", &theme, sample_items())
                    .open(self.open.clone())
                    .when_some(self.active.clone(), |nav, value| nav.active(value))
                    .on_select(move |value, _, cx| {
                        select.borrow_mut().push(value.to_string());
                        this_select.update(cx, |h, cx| {
                            h.active = Some(value);
                            cx.notify();
                        });
                    })
                    .on_toggle(move |index, open, _, cx| {
                        toggle.borrow_mut().push((index, open));
                        this_toggle.update(cx, |h, cx| {
                            if open {
                                h.open.insert(index);
                            } else {
                                h.open.remove(&index);
                            }
                            cx.notify();
                        });
                    }),
            )
        }
    }

    #[gpui::test]
    fn keyboard_walks_folds_and_selects(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let select = Rc::new(RefCell::new(Vec::new()));
        let toggle = Rc::new(RefCell::new(Vec::new()));
        let (_, vcx) = open_window(cx, |_, _| BranchHarness {
            open: HashSet::from([0]),
            active: None,
            select: select.clone(),
            toggle: toggle.clone(),
        });

        assert_idle(vcx);

        // Tab focuses the first header; Down enters its first child; Enter selects it.
        press(vcx, "tab");
        press(vcx, "down");
        press(vcx, "enter");
        assert_eq!(select.borrow().as_slice(), ["instalacion".to_string()]);

        advance(Duration::from_millis(600));
        assert_idle(vcx);

        // Up goes back to the header; Left folds it and Right unfolds it.
        press(vcx, "up");
        press(vcx, "left");
        assert!(
            toggle
                .borrow()
                .iter()
                .any(|(index, open)| *index == 0 && !*open)
        );
        advance(Duration::from_millis(400));
        assert_idle(vcx);
        press(vcx, "right");
        assert!(
            toggle
                .borrow()
                .iter()
                .any(|(index, open)| *index == 0 && *open)
        );
        advance(Duration::from_millis(400));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn reduced_motion_is_idle_at_rest(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (_, vcx) = open_window(cx, |_, _| BranchHarness {
            open: HashSet::from([0]),
            active: Some("temas".into()),
            select: Rc::new(RefCell::new(Vec::new())),
            toggle: Rc::new(RefCell::new(Vec::new())),
        });
        assert_idle(vcx);
        let probe = FrameProbe::start();
        press(vcx, "tab");
        press(vcx, "down");
        press(vcx, "left");
        let _ = probe;
        assert_idle(vcx);
    }
}
