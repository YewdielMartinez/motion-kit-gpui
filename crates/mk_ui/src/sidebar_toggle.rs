//! [`SidebarToggle`]: button that alternates a sidebar open/closed state with either a
//! [`Crossfade`](SidebarToggleVariant::Crossfade) icon transition (desktop default, `150 ms`) or
//! the [`Burger`](SidebarToggleVariant::Burger) three-bar-to-X canvas animation (`1.1 s`,
//! `ease::SIENA`, `50 ms` stagger per bar).
//!
//! ```ignore
//! use mk_ui::{SidebarToggle, SidebarToggleVariant};
//!
//! SidebarToggle::new("nav-toggle", &theme, open)
//!     .variant(SidebarToggleVariant::Crossfade)
//!     .toggled_at(toggled_at)
//!     .on_toggle(|next, _, cx| {
//!         // update `open = next`, `toggled_at = Some(mk_ui::motion::now())`
//!     })
//! ```

use std::f32::consts::FRAC_PI_4;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, ElementId, Hsla, IntoElement, PathBuilder, Pixels, RenderOnce, Rgba,
    SharedString, Transformation, Window, canvas, div, point, prelude::*, px, size,
};
use mk_icons::{Icon, icon};
use mk_theme::Theme;

use crate::button::{finalize_button, is_squashing, press_state};
use crate::focus;
use crate::motion::{self, ease};
use crate::tooltip::Tooltip;

type ToggleFn = Box<dyn Fn(bool, &mut Window, &mut App) + 'static>;

/// Duration of the [`SidebarToggleVariant::Crossfade`] transition (`150 ms`).
pub const CROSSFADE_DURATION: Duration = Duration::from_millis(150);
/// Per-bar transition duration of [`SidebarToggleVariant::Burger`] (`1100 ms`, `ease::SIENA`).
pub const BURGER_DURATION: Duration = Duration::from_millis(1100);
/// Stagger delay between consecutive bars of [`SidebarToggleVariant::Burger`] (`50 ms`).
pub const BURGER_STAGGER: Duration = Duration::from_millis(50);

const BURGER_BAR_GAP: f32 = 5.0;
const BURGER_BAR_HEIGHT: f32 = 1.5;
const BURGER_OPEN_SCALE_X: f32 = 0.8;
const CROSSFADE_MIN_SCALE: f32 = 0.85;

/// Visual variant of [`SidebarToggle`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SidebarToggleVariant {
    /// Desktop recommended (`docs/teoria-de-diseno.md` §9.2): crossfades `Icon::SidebarLeft`
    /// (closed) and `Icon::Close` (open) with a subtle scale over `150 ms` (`ease::SIGNATURE`).
    #[default]
    Crossfade,
    /// Web `.mk-burger` parity (`burger.css`): 3 horizontal bars (`1.5 px` thick, `16 px` wide,
    /// `5 px` apart) painted on a canvas that fold into an `X` over `1100 ms` with `ease::SIENA`
    /// and a `50 ms` stagger per bar.
    Burger,
}

const BURGER_CLOSED_POSES: [(f32, f32, f32); 3] = [
    (-BURGER_BAR_GAP, 0.0, 1.0),
    (0.0, 0.0, 1.0),
    (BURGER_BAR_GAP, 0.0, 1.0),
];

const BURGER_OPEN_POSES: [(f32, f32, f32); 3] = [
    (0.0, FRAC_PI_4, BURGER_OPEN_SCALE_X),
    (0.0, 0.0, 0.0),
    (0.0, -FRAC_PI_4, BURGER_OPEN_SCALE_X),
];

/// Returns `[(y_offset_px, angle_rad, scale_x); 3]` for the three burger bars (top, center,
/// bottom) at instant `at`, given the target `open` state and optional `toggled_at` start time.
///
/// When `toggled_at` is `None` or [`reduced_motion`](crate::motion::reduced_motion) is active, the
/// final resting pose for `open` is returned immediately.
pub fn burger_bars_at(
    open: bool,
    toggled_at: Option<Instant>,
    at: Instant,
) -> [(f32, f32, f32); 3] {
    let target = if open {
        BURGER_OPEN_POSES
    } else {
        BURGER_CLOSED_POSES
    };
    let Some(start) = toggled_at else {
        return target;
    };
    if motion::reduced_motion() {
        return target;
    }

    let origin = if open {
        BURGER_CLOSED_POSES
    } else {
        BURGER_OPEN_POSES
    };
    let elapsed = at.saturating_duration_since(start);
    let dur_secs = BURGER_DURATION.as_secs_f32();
    let mut out = [(0.0_f32, 0.0_f32, 1.0_f32); 3];

    for (i, slot) in out.iter_mut().enumerate() {
        let delay = BURGER_STAGGER.saturating_mul(i as u32);
        let raw_t = if elapsed <= delay {
            0.0
        } else {
            ((elapsed - delay).as_secs_f32() / dur_secs).clamp(0.0, 1.0)
        };
        let eased = ease::SIENA.solve(raw_t);
        *slot = (
            motion::lerp(origin[i].0, target[i].0, eased),
            motion::lerp(origin[i].1, target[i].1, eased),
            motion::lerp(origin[i].2, target[i].2, eased),
        );
    }
    out
}

/// Returns `[(closed_opacity, closed_scale), (open_opacity, open_scale)]` for the two
/// [`SidebarToggleVariant::Crossfade`] icons at `at`.
pub fn crossfade_at(open: bool, toggled_at: Option<Instant>, at: Instant) -> [(f32, f32); 2] {
    let target = if open {
        [(0.0, CROSSFADE_MIN_SCALE), (1.0, 1.0)]
    } else {
        [(1.0, 1.0), (0.0, CROSSFADE_MIN_SCALE)]
    };
    let Some(start) = toggled_at else {
        return target;
    };
    if motion::reduced_motion() {
        return target;
    }
    let p = motion::progress(start, CROSSFADE_DURATION, at);
    if p >= 1.0 {
        return target;
    }
    let e = ease::SIGNATURE.solve(p).clamp(0.0, 1.0);
    if open {
        [
            (1.0 - e, motion::lerp(1.0, CROSSFADE_MIN_SCALE, e)),
            (e, motion::lerp(CROSSFADE_MIN_SCALE, 1.0, e)),
        ]
    } else {
        [
            (e, motion::lerp(CROSSFADE_MIN_SCALE, 1.0, e)),
            (1.0 - e, motion::lerp(1.0, CROSSFADE_MIN_SCALE, e)),
        ]
    }
}

fn total_duration(variant: SidebarToggleVariant) -> Duration {
    match variant {
        SidebarToggleVariant::Crossfade => CROSSFADE_DURATION,
        SidebarToggleVariant::Burger => BURGER_DURATION + BURGER_STAGGER.saturating_mul(2),
    }
}

fn is_running_at(variant: SidebarToggleVariant, toggled_at: Option<Instant>, at: Instant) -> bool {
    if motion::reduced_motion() {
        return false;
    }
    let Some(start) = toggled_at else {
        return false;
    };
    at.saturating_duration_since(start) < total_duration(variant)
}

#[derive(Clone, Copy)]
struct ToggleMotionState {
    initialized: bool,
    last_open: bool,
    toggled_at: Option<Instant>,
    origin_bars: Option<[(f32, f32, f32); 3]>,
}

fn burger_bars_from_origin(
    origin: [(f32, f32, f32); 3],
    open: bool,
    started: Instant,
    at: Instant,
) -> [(f32, f32, f32); 3] {
    let target = if open {
        BURGER_OPEN_POSES
    } else {
        BURGER_CLOSED_POSES
    };
    if motion::reduced_motion() {
        return target;
    }
    let elapsed = at.saturating_duration_since(started);
    let dur_secs = BURGER_DURATION.as_secs_f32();
    let mut out = [(0.0_f32, 0.0_f32, 1.0_f32); 3];
    for (i, slot) in out.iter_mut().enumerate() {
        let delay = BURGER_STAGGER.saturating_mul(i as u32);
        let raw_t = if elapsed <= delay {
            0.0
        } else {
            ((elapsed - delay).as_secs_f32() / dur_secs).clamp(0.0, 1.0)
        };
        let eased = ease::SIENA.solve(raw_t);
        *slot = (
            motion::lerp(origin[i].0, target[i].0, eased),
            motion::lerp(origin[i].1, target[i].1, eased),
            motion::lerp(origin[i].2, target[i].2, eased),
        );
    }
    out
}

fn motion_key(id: &ElementId) -> ElementId {
    ElementId::NamedChild(
        Box::new(id.clone()),
        SharedString::new_static("mk-sidebar-toggle-motion"),
    )
}

fn paint_burger_bars(
    bounds: Bounds<Pixels>,
    icon_px: f32,
    bars: [(f32, f32, f32); 3],
    color: Hsla,
    window: &mut Window,
) {
    let scale = (icon_px / 16.0).max(0.25);
    let bar_w = icon_px;
    let bar_h = BURGER_BAR_HEIGHT * scale;
    let center = bounds.center();
    let cx = f32::from(center.x);
    let cy = f32::from(center.y);

    for (y_offset, angle_rad, scale_x) in bars {
        if scale_x <= 0.001 {
            continue;
        }
        let hw = (bar_w * scale_x) * 0.5;
        let hh = bar_h * 0.5;
        let bar_cy = cy + y_offset * scale;
        let (sin, cos) = angle_rad.sin_cos();
        let corner = |lx: f32, ly: f32| {
            point(
                px(cx + lx * cos - ly * sin),
                px(bar_cy + lx * sin + ly * cos),
            )
        };
        let poly = [
            corner(-hw, -hh),
            corner(hw, -hh),
            corner(hw, hh),
            corner(-hw, hh),
        ];
        let mut builder = PathBuilder::fill();
        builder.add_polygon(&poly, true);
        if let Ok(path) = builder.build() {
            window.paint_path(path, color);
        }
    }
}

/// Circular toggle button for opening and closing a sidebar.
///
/// Defaults to `px(32.0)` diameter with `px(16.0)` icon size and
/// [`SidebarToggleVariant::Crossfade`]. Supports keyboard navigation (`Tab`, `Enter`/`Space`),
/// [`focus::wire`](crate::focus::wire) focus ring, Material [`state_layer`](crate::state_layer)
/// hover/press, [`press_squash`](crate::press_squash), [`DISABLED_OPACITY`](crate::DISABLED_OPACITY),
/// and zero frames at rest.
#[derive(IntoElement)]
pub struct SidebarToggle {
    id: ElementId,
    theme: Theme,
    open: bool,
    variant: SidebarToggleVariant,
    toggled_at: Option<Instant>,
    toggled_at_set: bool,
    size: Pixels,
    icon_size: Pixels,
    disabled: bool,
    focusable: bool,
    tooltip: Option<SharedString>,
    on_toggle: Option<ToggleFn>,
}

impl SidebarToggle {
    pub fn new(id: impl Into<ElementId>, theme: &Theme, open: bool) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            open,
            variant: SidebarToggleVariant::Crossfade,
            toggled_at: None,
            toggled_at_set: false,
            size: px(32.0),
            icon_size: px(16.0),
            disabled: false,
            focusable: true,
            tooltip: None,
            on_toggle: None,
        }
    }

    /// Chooses between [`SidebarToggleVariant::Crossfade`] (default) and
    /// [`SidebarToggleVariant::Burger`].
    pub fn variant(mut self, variant: SidebarToggleVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Explicit transition start instant (typically captured via [`motion::now`](crate::motion::now)
    /// inside `on_toggle`). When `None`, the control renders at rest with zero animation frames.
    /// When this builder is omitted, transitions are tracked automatically across `open` changes.
    pub fn toggled_at(mut self, toggled_at: Option<Instant>) -> Self {
        self.toggled_at = toggled_at;
        self.toggled_at_set = true;
        self
    }

    /// Diameter of the circular button in logical pixels (default `px(32.0)`).
    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// Icon edge in logical pixels (default `px(16.0)`).
    pub fn icon_size(mut self, icon_size: Pixels) -> Self {
        self.icon_size = icon_size;
        self
    }

    /// Dimmed (`DISABLED_OPACITY`), inert and excluded from keyboard focus.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus (tab stop + ring). On by default; disabled or handler-less toggles are never
    /// focusable.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// Called with the next `open` value (`!self.open`) when activated by pointer or `Enter`/`Space`.
    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }

    fn render_content(
        &self,
        toggled_at: Option<Instant>,
        origin_bars: Option<[(f32, f32, f32); 3]>,
        at: Instant,
        fg: Rgba,
    ) -> AnyElement {
        let icon_px = f32::from(self.icon_size);
        match self.variant {
            SidebarToggleVariant::Crossfade => {
                let [(closed_a, closed_s), (open_a, open_s)] =
                    crossfade_at(self.open, toggled_at, at);
                if closed_a <= 0.001 || open_a <= 0.001 {
                    let (ic, alpha, scale) = if self.open {
                        (Icon::Close, open_a, open_s)
                    } else {
                        (Icon::SidebarLeft, closed_a, closed_s)
                    };
                    let mut svg = icon(ic, icon_px, fg);
                    if (scale - 1.0).abs() > 1e-4 {
                        svg = svg.with_transformation(Transformation::scale(size(scale, scale)));
                    }
                    return div()
                        .size(self.icon_size)
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .opacity(alpha)
                        .child(svg)
                        .into_any_element();
                }

                let layer = |ic: Icon, alpha: f32, scale: f32| {
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .opacity(alpha)
                        .child(
                            icon(ic, icon_px, fg)
                                .with_transformation(Transformation::scale(size(scale, scale))),
                        )
                };
                div()
                    .relative()
                    .size(self.icon_size)
                    .flex_none()
                    .child(layer(Icon::SidebarLeft, closed_a, closed_s))
                    .child(layer(Icon::Close, open_a, open_s))
                    .into_any_element()
            }
            SidebarToggleVariant::Burger => {
                let bars = match (origin_bars, toggled_at) {
                    (Some(origin), Some(start)) => {
                        burger_bars_from_origin(origin, self.open, start, at)
                    }
                    _ => burger_bars_at(self.open, toggled_at, at),
                };
                let color: Hsla = fg.into();
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        paint_burger_bars(bounds, icon_px, bars, color, window);
                    },
                )
                .size(self.icon_size)
                .flex_none()
                .into_any_element()
            }
        }
    }
}

impl RenderOnce for SidebarToggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let theme = self.theme;
        let enabled = !self.disabled;
        let interactive = enabled && self.on_toggle.is_some();
        let id = self.id.clone();

        let at = motion::now();
        let motion_entity = window.use_keyed_state(motion_key(&id), cx, |_, _| ToggleMotionState {
            initialized: false,
            last_open: self.open,
            toggled_at: None,
            origin_bars: None,
        });
        let (active_toggled_at, origin_bars) = motion_entity.update(cx, |s, _| {
            if !s.initialized {
                s.initialized = true;
                s.last_open = self.open;
                s.toggled_at = if self.toggled_at_set {
                    self.toggled_at
                } else {
                    None
                };
                s.origin_bars = None;
            } else {
                let changed_open = s.last_open != self.open;
                let changed_explicit = self.toggled_at_set && s.toggled_at != self.toggled_at;
                if changed_open || changed_explicit {
                    if self.variant == SidebarToggleVariant::Burger
                        && !motion::reduced_motion()
                        && is_running_at(self.variant, s.toggled_at, at)
                        && let Some(prev_start) = s.toggled_at
                    {
                        let current = match s.origin_bars {
                            Some(origin) => {
                                burger_bars_from_origin(origin, s.last_open, prev_start, at)
                            }
                            None => burger_bars_at(s.last_open, Some(prev_start), at),
                        };
                        s.origin_bars = Some(current);
                    } else {
                        s.origin_bars = None;
                    }
                    s.last_open = self.open;
                    s.toggled_at = if self.toggled_at_set {
                        self.toggled_at
                    } else {
                        Some(at)
                    };
                } else if !self.toggled_at_set
                    && s.toggled_at.is_some()
                    && !is_running_at(self.variant, s.toggled_at, at)
                {
                    s.toggled_at = None;
                    s.origin_bars = None;
                }
            }
            (s.toggled_at, s.origin_bars)
        });

        if is_running_at(self.variant, active_toggled_at, at) {
            motion::request_frame(window);
        }

        let fg = if self.open { c.text } else { c.muted };
        let bg_hover = Rgba {
            a: motion::HOVER_LAYER,
            ..fg
        };
        let bg_press = Rgba {
            a: motion::PRESS_LAYER,
            ..fg
        };
        let content = self.render_content(active_toggled_at, origin_bars, at, fg);

        let focus = (interactive && self.focusable).then(|| focus::handle(window, cx, &id));
        let ps_entity = press_state(window, cx, &id);
        let ps_val = *ps_entity.read(cx);
        let squashing = is_squashing(ps_val, enabled);

        let el = div()
            .id(id.clone())
            .block_mouse_except_scroll()
            .when(squashing.is_some(), |d| d.size_full())
            .when(squashing.is_none(), |d| d.size(self.size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .when(self.disabled, |d| d.opacity(crate::DISABLED_OPACITY))
            .when(enabled, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(bg_hover))
                    .active(move |s| s.bg(bg_press))
            })
            .child(content);

        let mut el = crate::layout_probe::mark(
            el,
            crate::layout_probe::BoxKind::Widget,
            id.to_string(),
            false,
        );

        let next_open = !self.open;
        if interactive && let Some(f) = self.on_toggle {
            el = el.on_click(move |_, window, cx| f(next_open, window, cx));
        }
        if let Some(tip) = self.tooltip {
            el = el.tooltip(Tooltip::text(&theme, tip));
        }

        finalize_button(
            el,
            &id,
            focus,
            f32::from(self.size) * 0.5,
            theme.focus_ring(),
            enabled,
            ps_entity,
            ps_val,
            squashing,
            window,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
        settle,
    };
    use crate::testing::{bounds_of, click_id, open_window, press};

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    fn bars_close(a: [(f32, f32, f32); 3], b: [(f32, f32, f32); 3]) -> bool {
        a.iter()
            .zip(b.iter())
            .all(|(x, y)| close(x.0, y.0) && close(x.1, y.1) && close(x.2, y.2))
    }

    #[test]
    fn burger_bars_at_rest_and_reduced_motion() {
        let t0 = Instant::now();
        let closed = burger_bars_at(false, None, t0);
        assert!(bars_close(closed, BURGER_CLOSED_POSES));

        let opened = burger_bars_at(true, None, t0);
        assert!(bars_close(opened, BURGER_OPEN_POSES));

        let _r = reduced_motion_override(true);
        let snap_open = burger_bars_at(true, Some(t0), t0 + Duration::from_millis(10));
        assert!(bars_close(snap_open, BURGER_OPEN_POSES));
        let snap_closed = burger_bars_at(false, Some(t0), t0 + Duration::from_millis(10));
        assert!(bars_close(snap_closed, BURGER_CLOSED_POSES));
    }

    #[test]
    fn burger_bars_at_stagger_and_siena_progression() {
        let _r = reduced_motion_override(false);
        let t0 = Instant::now();

        let at_start = burger_bars_at(true, Some(t0), t0);
        assert!(bars_close(at_start, BURGER_CLOSED_POSES));

        // 25 ms: bar 0 is moving, bars 1 and 2 are still waiting on their 50 / 100 ms stagger.
        let at_25 = burger_bars_at(true, Some(t0), t0 + Duration::from_millis(25));
        assert!(at_25[0].0 > -5.0 && at_25[0].1 > 0.0);
        assert!(close(at_25[1].2, 1.0));
        assert!(close(at_25[2].0, 5.0) && close(at_25[2].1, 0.0));

        // 75 ms: bars 0 and 1 have started, bar 2 is still waiting on 100 ms stagger.
        let at_75 = burger_bars_at(true, Some(t0), t0 + Duration::from_millis(75));
        assert!(at_75[1].2 < 1.0);
        assert!(close(at_75[2].0, 5.0) && close(at_75[2].1, 0.0));

        // 1100 ms: bar 0 is finished, bar 2 is still 100 ms from completion.
        let at_1100 = burger_bars_at(true, Some(t0), t0 + BURGER_DURATION);
        assert!(close(at_1100[0].0, 0.0) && close(at_1100[0].1, FRAC_PI_4));
        assert!(at_1100[2].1 > -FRAC_PI_4);

        // 1200 ms (1100 + 100 ms): all 3 bars reached their final open pose.
        let at_1200 = burger_bars_at(
            true,
            Some(t0),
            t0 + BURGER_DURATION + BURGER_STAGGER.saturating_mul(2),
        );
        assert!(bars_close(at_1200, BURGER_OPEN_POSES));
    }

    #[test]
    fn crossfade_at_progression_and_reduced_motion() {
        let _r = reduced_motion_override(false);
        let t0 = Instant::now();

        let rest_closed = crossfade_at(false, None, t0);
        assert!(close(rest_closed[0].0, 1.0) && close(rest_closed[1].0, 0.0));

        let mid = crossfade_at(true, Some(t0), t0 + Duration::from_millis(75));
        assert!(mid[0].0 > 0.0 && mid[0].0 < 1.0);
        assert!(mid[1].0 > 0.0 && mid[1].0 < 1.0);
        assert!(close(mid[0].0 + mid[1].0, 1.0));

        let end = crossfade_at(true, Some(t0), t0 + CROSSFADE_DURATION);
        assert!(close(end[0].0, 0.0) && close(end[1].0, 1.0) && close(end[1].1, 1.0));

        let _red = reduced_motion_override(true);
        let snap = crossfade_at(true, Some(t0), t0 + Duration::from_millis(10));
        assert!(close(snap[0].0, 0.0) && close(snap[1].0, 1.0));
    }

    struct ToggleHost {
        theme: Theme,
        crossfade_open: Rc<Cell<bool>>,
        crossfade_at: Rc<Cell<Option<Instant>>>,
        burger_open: Rc<Cell<bool>>,
        burger_at: Rc<Cell<Option<Instant>>>,
        disabled_hits: Rc<Cell<u32>>,
    }

    impl ToggleHost {
        fn new() -> Self {
            Self {
                theme: Theme::dark(),
                crossfade_open: Rc::new(Cell::new(false)),
                crossfade_at: Rc::new(Cell::new(None)),
                burger_open: Rc::new(Cell::new(false)),
                burger_at: Rc::new(Cell::new(None)),
                disabled_hits: Rc::new(Cell::new(0)),
            }
        }
    }

    impl Render for ToggleHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let co = self.crossfade_open.clone();
            let ca = self.crossfade_at.clone();
            let bo = self.burger_open.clone();
            let ba = self.burger_at.clone();
            let dh = self.disabled_hits.clone();

            let root = div()
                .w(px(360.0))
                .p(px(16.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            SidebarToggle::new("sb-crossfade", &self.theme, co.get())
                                .variant(SidebarToggleVariant::Crossfade)
                                .toggled_at(ca.get())
                                .on_toggle(move |next, window, _| {
                                    co.set(next);
                                    ca.set(Some(motion::now()));
                                    window.refresh();
                                }),
                        )
                        .child(div().whitespace_nowrap().child("Crossfade")),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            SidebarToggle::new("sb-burger", &self.theme, bo.get())
                                .variant(SidebarToggleVariant::Burger)
                                .toggled_at(ba.get())
                                .on_toggle(move |next, window, _| {
                                    bo.set(next);
                                    ba.set(Some(motion::now()));
                                    window.refresh();
                                }),
                        )
                        .child(div().whitespace_nowrap().child("Burger")),
                )
                .child(
                    SidebarToggle::new("sb-disabled", &self.theme, false)
                        .disabled(true)
                        .on_toggle(move |_, _, _| dh.set(dh.get() + 1)),
                );

            mark(root, BoxKind::Region, "sb-host", false)
        }
    }

    #[gpui::test]
    fn crossfade_and_burger_idle_at_rest_and_after_settling(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| ToggleHost::new());
        assert_idle(vcx);

        // Trigger Crossfade via keyboard (isolates icon transition from pointer press_squash).
        press(vcx, "tab enter");
        assert!(view.read_with(vcx, |h, _| h.crossfade_open.get()));

        advance(Duration::from_millis(50));
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "Crossfade should request frames during 150 ms"
        );

        advance(Duration::from_millis(120));
        render_frame(vcx);
        assert_idle(vcx);

        // Trigger Burger via keyboard: must still animate past 1100 ms and settle at 1200 ms.
        press(vcx, "tab enter");
        assert!(view.read_with(vcx, |h, _| h.burger_open.get()));

        advance(Duration::from_millis(1150));
        let probe_burger = FrameProbe::start();
        render_frame(vcx);
        assert!(
            probe_burger.requested() > 0,
            "Burger should still request frames at 1150 ms (total 1100 + 100 ms)"
        );

        advance(Duration::from_millis(60));
        render_frame(vcx);
        assert_idle(vcx);

        // Pointer click also settles to zero frames.
        click_id(vcx, "sb-crossfade");
        assert!(!view.read_with(vcx, |h, _| h.crossfade_open.get()));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn keyboard_enter_and_space_toggle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| ToggleHost::new());

        press(vcx, "tab enter");
        assert!(view.read_with(vcx, |h, _| h.crossfade_open.get()));
        press(vcx, "space");
        assert!(!view.read_with(vcx, |h, _| h.crossfade_open.get()));

        press(vcx, "tab space");
        assert!(view.read_with(vcx, |h, _| h.burger_open.get()));
        press(vcx, "enter");
        assert!(!view.read_with(vcx, |h, _| h.burger_open.get()));

        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn disabled_ignores_click_and_keyboard(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let hits = Rc::new(Cell::new(0));
        let h = hits.clone();
        let (_v, vcx) = open_window(cx, |_, _| DisabledHost {
            hits: h,
            theme: Theme::dark(),
        });

        click_id(vcx, "sb-off");
        press(vcx, "tab enter tab space");
        assert_eq!(hits.get(), 0);
        assert_idle(vcx);
    }

    struct DisabledHost {
        theme: Theme,
        hits: Rc<Cell<u32>>,
    }

    impl Render for DisabledHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let h = self.hits.clone();
            SidebarToggle::new("sb-off", &self.theme, false)
                .disabled(true)
                .on_toggle(move |_, _, _| h.set(h.get() + 1))
        }
    }

    #[gpui::test]
    fn reduced_motion_snaps_immediately_with_zero_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (view, vcx) = open_window(cx, |_, _| ToggleHost::new());
        assert_idle(vcx);

        let probe = FrameProbe::start();
        press(vcx, "tab enter tab space");
        probe.assert_none("reduced motion toggles must not request animation frames");
        assert!(view.read_with(vcx, |h, _| h.crossfade_open.get()));
        assert!(view.read_with(vcx, |h, _| h.burger_open.get()));
        assert_idle(vcx);
    }

    #[gpui::test]
    fn implicit_toggled_at_animates_when_open_changes_and_settles_idle(cx: &mut TestAppContext) {
        struct ImplicitHost {
            theme: Theme,
            open: Rc<Cell<bool>>,
        }

        impl Render for ImplicitHost {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let open = self.open.clone();
                SidebarToggle::new("sb-implicit", &self.theme, open.get())
                    .variant(SidebarToggleVariant::Crossfade)
                    .on_toggle(move |next, window, _| {
                        open.set(next);
                        window.refresh();
                    })
            }
        }

        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let open = Rc::new(Cell::new(false));
        let o = open.clone();
        let (_view, vcx) = open_window(cx, |_, _| ImplicitHost {
            theme: Theme::dark(),
            open: o,
        });
        assert_idle(vcx);

        press(vcx, "tab enter");
        assert!(open.get());
        advance(Duration::from_millis(50));
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0);

        advance(Duration::from_millis(120));
        render_frame(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn sidebar_toggle_passes_layout_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (_view, vcx) = open_window(cx, |_, _| ToggleHost::new());
        let frame = measure(vcx, 420.0, 240.0);
        let mut bad = Vec::new();
        let at = |what: &str| what.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "sb-host", &["sb-host"], &mut bad);
        assert!(bad.is_empty(), "{bad:?}");

        for id in ["sb-crossfade", "sb-burger", "sb-disabled"] {
            let b = bounds_of(vcx, id).unwrap_or_else(|| panic!("missing `{id}`"));
            let w = f32::from(b.size.width);
            let h = f32::from(b.size.height);
            assert!(
                (w - 32.0).abs() <= 0.5 && (h - 32.0).abs() <= 0.5,
                "{id}: expected 32x32 px, got {w}x{h}"
            );
        }
    }
}
