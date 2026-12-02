//! Live status indicators: [`StatusDot`] (pulsing availability dot) and [`StatusPill`]
//! (capsule status badge / link, desktop parity for web `.mk-status`).

use std::sync::OnceLock;
use std::time::Instant;

use gpui::{
    App, BorderStyle, Bounds, ClickEvent, ElementId, FontWeight, IntoElement, MouseButton,
    ParentElement, Pixels, RenderOnce, Rgba, SharedString, Size, Window, canvas, div, prelude::*,
    px, quad, size, transparent_black,
};
use mk_icons::{Icon, icon};
use mk_theme::{Theme, motion::ease};

use crate::button::ClickFn;
use crate::focus;
use crate::motion::{self, DISABLED_OPACITY, Interaction, Tween, press_squash, state_layer};

/// Period of the [`StatusDot`] halo pulse cycle in milliseconds (1.6 s).
pub const STATUS_PULSE_PERIOD_MS: f32 = 1600.0;

const DEFAULT_DOT_SIZE: f32 = 8.0;
const PILL_HEIGHT: f32 = 28.0;
const PILL_PAD_X: f32 = 10.0;
const PILL_GAP: f32 = 8.0;
const HOVER_LIFT_PX: f32 = -1.0;
const ARROW_SLIDE_PX: f32 = 2.0;
const ARROW_SIZE: f32 = 12.0;

static PULSE_EPOCH: OnceLock<Instant> = OnceLock::new();

fn pulse_elapsed_ms() -> f32 {
    let now = motion::now();
    let epoch = *PULSE_EPOCH.get_or_init(|| now);
    now.saturating_duration_since(epoch).as_secs_f32() * 1000.0
}

/// Semantic status tone for [`StatusDot`] and [`StatusPill`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StatusTone {
    /// Service or agent is active (`theme.colors.success`). Pulses by default.
    #[default]
    Online,
    /// Busy or degraded (`theme.colors.warning`).
    Busy,
    /// Disconnected or inactive (`theme.colors.muted`).
    Offline,
    /// Error or failed state (`theme.colors.error`).
    Error,
}

impl StatusTone {
    /// Returns the semantic color for this tone from `theme`.
    ///
    /// ```ignore
    /// use mk_theme::Theme;
    /// use mk_ui::StatusTone;
    ///
    /// let theme = Theme::dark();
    /// assert_eq!(StatusTone::Online.color(&theme), theme.colors.success);
    /// assert_eq!(StatusTone::Busy.color(&theme), theme.colors.warning);
    /// assert_eq!(StatusTone::Offline.color(&theme), theme.colors.muted);
    /// assert_eq!(StatusTone::Error.color(&theme), theme.colors.error);
    /// ```
    pub const fn color(self, theme: &Theme) -> Rgba {
        match self {
            Self::Online => theme.colors.success,
            Self::Busy => theme.colors.warning,
            Self::Offline => theme.colors.muted,
            Self::Error => theme.colors.error,
        }
    }
}

/// Computes the halo `(scale, opacity)` of a [`StatusDot`] at `elapsed_ms` within the 1600 ms
/// cycle (`scale`: `1.0 -> 2.6`, `opacity`: `0.6 -> 0.0` with cubic ease-out `1 - (1 - t)^3`).
///
/// ```ignore
/// use mk_ui::status_pulse_at;
///
/// let (scale, opacity) = status_pulse_at(0.0);
/// assert!((scale - 1.0).abs() < 1e-6);
/// assert!((opacity - 0.6).abs() < 1e-6);
/// ```
pub fn status_pulse_at(elapsed_ms: f32) -> (f32, f32) {
    let t = elapsed_ms.rem_euclid(STATUS_PULSE_PERIOD_MS) / STATUS_PULSE_PERIOD_MS;
    let ease_out = 1.0 - (1.0 - t).powi(3);
    let scale = 1.0 + 1.6 * ease_out;
    let opacity = 0.6 * (1.0 - ease_out);
    (scale, opacity)
}

/// Circular status dot with an optional pulsing halo (`1.6 s` ease-out, `scale 1.0 -> 2.6`,
/// `opacity 0.6 -> 0.0`).
///
/// Pulses by default only when `tone == StatusTone::Online` and [`motion::reduced_motion`] is
/// `false`. When `pulse == false` or reduced motion is active, it requests zero animation frames.
///
/// ```ignore
/// use gpui::px;
/// use mk_ui::{StatusDot, StatusTone};
///
/// StatusDot::new(&theme, StatusTone::Online);
/// StatusDot::new(&theme, StatusTone::Busy).size(px(10.0)).pulse(true);
/// ```
#[derive(IntoElement)]
pub struct StatusDot {
    theme: Theme,
    tone: StatusTone,
    size: Pixels,
    pulse: bool,
}

impl StatusDot {
    /// Creates a status dot for `tone` (default `8 px`; pulses by default only for
    /// [`StatusTone::Online`]).
    pub fn new(theme: &Theme, tone: StatusTone) -> Self {
        Self {
            theme: *theme,
            tone,
            size: px(DEFAULT_DOT_SIZE),
            pulse: tone == StatusTone::Online,
        }
    }

    /// Sets the dot diameter (default `8 px`).
    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// Enables or disables the pulsing halo.
    pub fn pulse(mut self, pulse: bool) -> Self {
        self.pulse = pulse;
        self
    }
}

impl RenderOnce for StatusDot {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let dot_size = self.size;
        let color = self.tone.color(&self.theme);
        let animate = self.pulse && !motion::reduced_motion();

        div().size(dot_size).flex_none().child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    let centre = bounds.center();
                    let d = f32::from(dot_size);
                    if animate {
                        let (scale, alpha) = status_pulse_at(pulse_elapsed_ms());
                        let halo_d = d * scale;
                        let halo_color = Rgba {
                            a: color.a * alpha,
                            ..color
                        };
                        window.paint_quad(quad(
                            Bounds::centered_at(centre, size(px(halo_d), px(halo_d))),
                            px(halo_d * 0.5),
                            halo_color,
                            px(0.0),
                            transparent_black(),
                            BorderStyle::default(),
                        ));
                        motion::request_frame(window);
                    }
                    window.paint_quad(quad(
                        Bounds::centered_at(centre, size(dot_size, dot_size)),
                        dot_size * 0.5,
                        color,
                        px(0.0),
                        transparent_black(),
                        BorderStyle::default(),
                    ));
                },
            )
            .size_full(),
        )
    }
}

#[derive(Default)]
struct StatusPillState {
    pressed_at: Option<Instant>,
    size: Option<Size<Pixels>>,
    hover_tween: Tween<f32>,
}

/// Capsule status badge or clickable status link (`28 px` desktop height, `c.surface_2` fill,
/// `1 px` `c.outline_soft` border).
///
/// Without [`StatusPill::on_click`] it renders as a static badge with no keyboard tab stop. When
/// interactive (with `on_click` and not `disabled`), it adds Material hover/press
/// [`state_layer`], a `-1 px` hover lift, `+2 px` trailing arrow slide, [`press_squash`], keyboard
/// activation (`Enter` / `Space`), and the [`focus::wire`] ring.
///
/// ```ignore
/// use mk_ui::{StatusPill, StatusTone};
///
/// StatusPill::new("status-api", &theme, StatusTone::Online, "Operational")
///     .detail("us-east · 14 ms")
///     .trailing_arrow(true)
///     .on_click(|_, _, _| {});
/// ```
#[derive(IntoElement)]
pub struct StatusPill {
    id: ElementId,
    theme: Theme,
    tone: StatusTone,
    label: SharedString,
    detail: Option<SharedString>,
    trailing_arrow: bool,
    pulse: bool,
    disabled: bool,
    focusable: bool,
    on_click: Option<ClickFn>,
}

impl StatusPill {
    /// Creates a `StatusPill` for `tone` and primary `label`.
    pub fn new(
        id: impl Into<ElementId>,
        theme: &Theme,
        tone: StatusTone,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            tone,
            label: label.into(),
            detail: None,
            trailing_arrow: false,
            pulse: tone == StatusTone::Online,
            disabled: false,
            focusable: true,
            on_click: None,
        }
    }

    /// Adds secondary muted text separated by a `1 px × 12 px` vertical divider.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Shows a `12 px` [`Icon::ArrowUpRight`] at the trailing edge that slides `+2 px` on hover.
    pub fn trailing_arrow(mut self, show: bool) -> Self {
        self.trailing_arrow = show;
        self
    }

    /// Propagates pulse configuration to the inner [`StatusDot`].
    pub fn pulse(mut self, pulse: bool) -> Self {
        self.pulse = pulse;
        self
    }

    /// Dimmed (`DISABLED_OPACITY` = 0.38), non-clickable, and non-focusable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus (tab stop + ring) when interactive; on by default.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Makes the pill interactive (hover/press state layer, `-1 px` lift, `press_squash`,
    /// keyboard focus, and `Enter` / `Space` activation).
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }
}

impl RenderOnce for StatusPill {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let interactive = !self.disabled && self.on_click.is_some();
        let focus = (interactive && self.focusable).then(|| focus::handle(window, cx, &self.id));

        let state_entity = window.use_keyed_state(
            ElementId::NamedChild(Box::new(self.id.clone()), "status-pill-state".into()),
            cx,
            |_, _| StatusPillState::default(),
        );
        let (pressed_at, measured_size, hover_p) = {
            let s = state_entity.read(cx);
            let p = if interactive {
                s.hover_tween.tick(window).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (s.pressed_at, s.size, p)
        };
        let slide_p = if motion::reduced_motion() {
            0.0
        } else {
            hover_p
        };
        let lift_y = HOVER_LIFT_PX * slide_p;
        let arrow_dx = ARROW_SLIDE_PX * slide_p;
        let squashing = interactive && motion::squash_running(pressed_at, motion::now());

        let hover_bg = state_layer(c.text, c.surface_2, Interaction::Hover);
        let press_bg = state_layer(c.text, c.surface_2, Interaction::Press);

        let pill = div()
            .id(ElementId::NamedChild(
                Box::new(self.id.clone()),
                "status-pill-body".into(),
            ))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(PILL_GAP))
            .px(px(PILL_PAD_X))
            .rounded_full()
            .bg(c.surface_2)
            .border_1()
            .border_color(c.outline_soft)
            .font_family(ty.ui_family)
            .text_size(px(ty.ui_size_md))
            .font_weight(FontWeight::MEDIUM)
            .text_color(c.text)
            .when(interactive, |d| {
                d.hover(move |s| s.bg(hover_bg).border_color(c.outline))
                    .active(move |s| s.bg(press_bg))
            })
            .child(StatusDot::new(&self.theme, self.tone).pulse(self.pulse))
            .child(div().whitespace_nowrap().child(self.label.clone()))
            .when_some(self.detail, |d, detail| {
                d.child(div().w(px(1.0)).h(px(12.0)).flex_none().bg(c.outline_soft))
                    .child(div().whitespace_nowrap().text_color(c.muted).child(detail))
            })
            .when(self.trailing_arrow, |d| {
                d.child(
                    div()
                        .flex_none()
                        .relative()
                        .when(arrow_dx != 0.0, |d| d.left(px(arrow_dx)))
                        .child(icon(Icon::ArrowUpRight, ARROW_SIZE, c.muted)),
                )
            });

        let body = if squashing && let Some(sz) = measured_size {
            press_squash(pill.size_full(), sz, pressed_at).into_any_element()
        } else {
            pill.h(px(PILL_HEIGHT)).flex_none().into_any_element()
        };

        let id = self.id;
        let mut el = div()
            .id(id.clone())
            .relative()
            .occlude()
            .h(px(PILL_HEIGHT))
            .flex_none()
            .rounded_full()
            .when(lift_y != 0.0, |d| d.top(px(lift_y)))
            .when(self.disabled, |d| d.opacity(DISABLED_OPACITY))
            .when(interactive, |d| d.cursor_pointer())
            .child(body);

        if interactive && !squashing {
            let measure_state = state_entity.clone();
            let measure = canvas(
                move |bounds, _, cx| {
                    measure_state.update(cx, |s, _| {
                        if s.size != Some(bounds.size) {
                            s.size = Some(bounds.size);
                        }
                    });
                },
                |_, (), _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full();
            el = el.child(measure);
            if !motion::reduced_motion() && motion::squash_running(pressed_at, motion::now()) {
                motion::request_frame(window);
            }
        }

        if interactive {
            let hover_state = state_entity.clone();
            el = el.on_hover(move |hovered, window, cx| {
                hover_state.update(cx, |s, _| {
                    s.hover_tween.to(
                        if *hovered { 1.0 } else { 0.0 },
                        mk_theme::motion::duration::BASE,
                        ease::FLOW,
                    );
                });
                window.refresh();
            });
            let down_state = state_entity.clone();
            el = el.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                if !motion::reduced_motion() {
                    down_state.update(cx, |s, _| s.pressed_at = Some(motion::now()));
                    window.refresh();
                }
            });
            let click_state = state_entity;
            if let Some(on_click) = self.on_click {
                el = el.on_click(move |ev, window, cx| {
                    if !motion::reduced_motion() && matches!(ev, ClickEvent::Keyboard(_)) {
                        click_state.update(cx, |s, _| s.pressed_at = Some(motion::now()));
                        window.refresh();
                    }
                    on_click(ev, window, cx);
                });
            }
        }

        let el = crate::layout_probe::mark(
            el,
            crate::layout_probe::BoxKind::Widget,
            self.label.to_string(),
            false,
        );
        focus::wire(el, focus, &id, PILL_HEIGHT / 2.0, self.theme.focus_ring())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
    };
    use crate::testing::{bounds_of, click_id, open_window, press};

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn pulse_curve_scales_and_fades_across_1600_ms_cycle() {
        let (s0, a0) = status_pulse_at(0.0);
        assert!(close(s0, 1.0), "start scale {s0}");
        assert!(close(a0, 0.6), "start opacity {a0}");

        // Midpoint t = 0.5 -> ease_out = 1 - 0.5^3 = 0.875.
        let (sm, am) = status_pulse_at(800.0);
        assert!(close(sm, 1.0 + 1.6 * 0.875), "mid scale {sm}");
        assert!(close(am, 0.6 * 0.125), "mid opacity {am}");

        // End of cycle approaches (2.6, 0.0) and wraps cleanly at 1600 ms.
        let (se, ae) = status_pulse_at(1599.9);
        assert!(se > 2.59 && se <= 2.6, "end scale {se}");
        assert!((0.0..0.001).contains(&ae), "end opacity {ae}");

        let (sw, aw) = status_pulse_at(1600.0);
        assert!(close(sw, 1.0) && close(aw, 0.6));

        let (sn, an) = status_pulse_at(-800.0);
        assert!(close(sn, sm) && close(an, am));
    }

    #[test]
    fn status_tone_maps_semantic_theme_colors() {
        for theme in [Theme::dark(), Theme::light(), Theme::oled()] {
            assert_eq!(StatusTone::Online.color(&theme), theme.colors.success);
            assert_eq!(StatusTone::Busy.color(&theme), theme.colors.warning);
            assert_eq!(StatusTone::Offline.color(&theme), theme.colors.muted);
            assert_eq!(StatusTone::Error.color(&theme), theme.colors.error);
        }
        assert_eq!(StatusTone::default(), StatusTone::Online);
    }

    #[test]
    fn status_dot_defaults() {
        let theme = Theme::dark();
        assert!(StatusDot::new(&theme, StatusTone::Online).pulse);
        assert!(!StatusDot::new(&theme, StatusTone::Busy).pulse);
        assert!(!StatusDot::new(&theme, StatusTone::Offline).pulse);
        assert!(!StatusDot::new(&theme, StatusTone::Error).pulse);
        assert!(
            !StatusDot::new(&theme, StatusTone::Online)
                .pulse(false)
                .pulse
        );
        assert!(StatusDot::new(&theme, StatusTone::Busy).pulse(true).pulse);
        assert_eq!(StatusDot::new(&theme, StatusTone::Online).size, px(8.0));
        assert_eq!(
            StatusDot::new(&theme, StatusTone::Online)
                .size(px(12.0))
                .size,
            px(12.0)
        );
    }

    struct DotHost {
        tone: StatusTone,
        pulse: Option<bool>,
    }

    impl Render for DotHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let mut dot = StatusDot::new(&t, self.tone);
            if let Some(p) = self.pulse {
                dot = dot.pulse(p);
            }
            div().p(px(16.0)).child(dot)
        }
    }

    #[gpui::test]
    fn static_and_reduced_motion_dots_are_idle_at_rest(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        for tone in [StatusTone::Busy, StatusTone::Offline, StatusTone::Error] {
            let (_v, vcx) = open_window(cx, move |_, _| DotHost { tone, pulse: None });
            assert_idle(vcx);
        }

        let (_v, vcx) = open_window(cx, |_, _| DotHost {
            tone: StatusTone::Online,
            pulse: Some(false),
        });
        assert_idle(vcx);

        let _r = reduced_motion_override(true);
        let (_v, vcx) = open_window(cx, |_, _| DotHost {
            tone: StatusTone::Online,
            pulse: None,
        });
        assert_idle(vcx);
    }

    #[gpui::test]
    fn online_pulsing_dot_requests_frames_when_painted(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_v, vcx) = open_window(cx, |_, _| DotHost {
            tone: StatusTone::Online,
            pulse: None,
        });
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "pulsing Online StatusDot must request frames while painted"
        );
    }

    struct PillHost {
        hits: Rc<Cell<u32>>,
        disabled_hits: Rc<Cell<u32>>,
    }

    impl Render for PillHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let hits = self.hits.clone();
            let disabled_hits = self.disabled_hits.clone();
            let root = div()
                .w(px(620.0))
                .p(px(16.0))
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .child(
                    StatusPill::new("pill-static", &t, StatusTone::Offline, "Static")
                        .detail("v0.20"),
                )
                .child(
                    StatusPill::new("pill-action", &t, StatusTone::Busy, "Building")
                        .detail("3/4")
                        .trailing_arrow(true)
                        .on_click(move |_, _, _| hits.set(hits.get() + 1)),
                )
                .child(
                    StatusPill::new("pill-error", &t, StatusTone::Error, "Failed")
                        .pulse(false)
                        .on_click(|_, _, _| {}),
                )
                .child(
                    StatusPill::new("pill-disabled", &t, StatusTone::Offline, "Disabled")
                        .detail("idle")
                        .disabled(true)
                        .on_click(move |_, _, _| disabled_hits.set(disabled_hits.get() + 1)),
                );
            mark(root, BoxKind::Region, "status-root", false)
        }
    }

    #[gpui::test]
    fn status_pill_height_click_disabled_and_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let hits = Rc::new(Cell::new(0));
        let disabled_hits = Rc::new(Cell::new(0));
        let (_v, vcx) = open_window(cx, {
            let hits = hits.clone();
            let disabled_hits = disabled_hits.clone();
            move |_, _| PillHost {
                hits,
                disabled_hits,
            }
        });
        assert_idle(vcx);

        let h = f32::from(
            bounds_of(vcx, "pill-action")
                .expect("pill-action bounds")
                .size
                .height,
        );
        assert!((h - 28.0).abs() < 0.5, "pill height {h}");

        click_id(vcx, "pill-disabled");
        assert_eq!(disabled_hits.get(), 0, "disabled pill must be inert");
        assert_idle(vcx);

        click_id(vcx, "pill-action");
        assert_eq!(hits.get(), 1);
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(
            probe.requested() > 0,
            "press_squash must request frames on click"
        );
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn status_pill_keyboard_navigation_skips_static_unfocusable_and_disabled(
        cx: &mut TestAppContext,
    ) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let log: Rc<RefCell<Vec<&'static str>>> = Rc::default();

        struct KeyHost(Rc<RefCell<Vec<&'static str>>>);
        impl Render for KeyHost {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let t = Theme::dark();
                let l1 = self.0.clone();
                let l2 = self.0.clone();
                let l3 = self.0.clone();
                let l4 = self.0.clone();
                div()
                    .p(px(12.0))
                    .flex()
                    .gap(px(8.0))
                    .child(StatusPill::new(
                        "k-static",
                        &t,
                        StatusTone::Offline,
                        "Static",
                    ))
                    .child(
                        StatusPill::new("k-first", &t, StatusTone::Busy, "First")
                            .pulse(false)
                            .on_click(move |_, _, _| l1.borrow_mut().push("first")),
                    )
                    .child(
                        StatusPill::new("k-skip", &t, StatusTone::Offline, "Skip")
                            .focusable(false)
                            .on_click(move |_, _, _| l2.borrow_mut().push("skip")),
                    )
                    .child(
                        StatusPill::new("k-disabled", &t, StatusTone::Offline, "Off")
                            .disabled(true)
                            .on_click(move |_, _, _| l3.borrow_mut().push("disabled")),
                    )
                    .child(
                        StatusPill::new("k-second", &t, StatusTone::Error, "Second")
                            .trailing_arrow(true)
                            .on_click(move |_, _, _| l4.borrow_mut().push("second")),
                    )
            }
        }

        let (_v, vcx) = open_window(cx, {
            let log = log.clone();
            move |_, _| KeyHost(log)
        });
        press(vcx, "tab enter tab space");
        assert_eq!(*log.borrow(), ["first", "second"]);
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn status_pill_reduced_motion_click_is_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let hits = Rc::new(Cell::new(0));
        let (_v, vcx) = open_window(cx, {
            let hits = hits.clone();
            move |_, _| PillHost {
                hits,
                disabled_hits: Rc::new(Cell::new(0)),
            }
        });
        assert_idle(vcx);

        click_id(vcx, "pill-action");
        assert_eq!(hits.get(), 1);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn layout_audit_passes_for_status_pills(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (_v, vcx) = open_window(cx, |_, _| PillHost {
            hits: Rc::new(Cell::new(0)),
            disabled_hits: Rc::new(Cell::new(0)),
        });
        for width in [360.0, 620.0] {
            let frame = measure(vcx, width, 200.0);
            let mut bad = Vec::new();
            let at = |what: &str| format!("w={width}: {what}");
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "status-root", &["status-root"], &mut bad);
            assert!(bad.is_empty(), "{bad:?}");
        }
    }
}
