//! `PillButton`: a dark pill with a label and an arrow. On hover (or keyboard focus) the fill
//! gathers into a circle around the icon on the swatch curve, the label slides left and turns to
//! the text colour, and the arrow stays put; leaving, the fill spreads back into the pill. The web
//! `pill-button` (`components/pill-button/engine.ts`, `pill-button.css`).
//!
//! - 48 px (`3rem`) pill, 36 px (`2.25rem`) dot, 6 px gap, left padding 24 and the fill clipped to
//!   `inset(gap gap gap calc(100% − gap − dot)) round full` when gathered (`pill-button.css:3-28`).
//! - The fill is `--mk-text`; the label / arrow are `--mk-bg` at rest, the label turns to the text
//!   colour while gathered (`:7-8,44-50`). The gather, label slide (−0.5rem) and label colour run
//!   0.5 s / 0.45 s on `SWATCH` (`:41,47-49`); the 18 px arrow sits on the right (`:52-60`).
//! - `expand` starts as the circle and spreads into the pill on hover; the label shifts +0.25rem
//!   (`:90-112`). Focus shows the kit's ring; disabled is 0.5 with a `not-allowed` cursor (`:114-122`).
//!
//! # Differences from the web
//!
//! GPUI cannot `clip-path` a `div`, so the fill is a rounded rectangle painted on a `canvas` whose
//! box interpolates from the full pill to the dot (a size change, not a clip); see
//! `docs/teoria-de-diseno.md` §8.3. The label's `transform: translateX` becomes a relative `left`
//! offset (paint-only, no reflow). The label colour is interpolated with the gather factor instead
//! of the web's separate 0.2 s transition. The press is the shared [`press_squash`] (`engine.ts:64`,
//! `press()`); the touch "gathered for 650 ms" hold (`:62-70`) is desktop-irrelevant and omitted.

use std::time::Duration;

use gpui::{
    App, BorderStyle, Bounds, ClickEvent, Corners, Div, Edges, ElementId, Hsla, IntoElement,
    PathBuilder, Pixels, RenderOnce, Rgba, SharedString, Stateful, Window, canvas, div, point,
    prelude::*, px, quad, size, transparent_black,
};
use mk_icons::{Icon, icon_in};
use mk_theme::Theme;

use crate::focus;
use crate::motion::{self, Tween, ease, lerp};
use crate::press_wiring::{ButtonRoot, Press};

/// Pill height (`--mk-pill-height: 3rem`).
pub(crate) const HEIGHT: f32 = 48.0;
/// Dot diameter (`--mk-pill-dot: 2.25rem`).
pub(crate) const DOT: f32 = 36.0;
/// Vertical / right gap of the gathered circle (`--mk-pill-gap`).
pub(crate) const GAP: f32 = (HEIGHT - DOT) / 2.0;
/// Left padding (`padding: … 0 1.5rem`).
const PAD_LEFT: f32 = 24.0;
/// Right padding that reserves the label→icon gap (20), the icon (18) and the right inset (15).
const PAD_RIGHT: f32 = 20.0 + 18.0 + 15.0;
/// Icon box and its right inset (`svg { width/height: 1.125rem }`, dot inset + centring).
const ICON: f32 = 18.0;
/// Icon right inset = `gap + (dot − 18) / 2`.
const ICON_RIGHT: f32 = GAP + (DOT - ICON) / 2.0;
/// The fill gather (`transition: clip-path 0.5s swatch`) (`pill-button.css:41`).
pub(crate) const GATHER: Duration = Duration::from_millis(500);
/// Label slide (`transform 0.45s swatch`) (`pill-button.css:47`).
pub(crate) const LABEL_SLIDE: Duration = Duration::from_millis(450);
/// Label colour (`color 0.2s ease 0.05s`) (`pill-button.css:48`).
pub(crate) const LABEL_INK: Duration = Duration::from_millis(200);
/// Delay of the label colour (`0.05s`) (`pill-button.css:48`).
pub(crate) const LABEL_INK_DELAY: Duration = Duration::from_millis(50);
/// CSS `ease`.
const CSS_EASE: motion::Ease = motion::Ease::Cubic(motion::CubicBezier::new(0.25, 0.1, 0.25, 1.0));
/// `-0.5rem` gathered slide.
const LABEL_SHIFT: f32 = 8.0;
const EXPAND_SHIFT: f32 = 4.0;

type ClickFn = dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static;

/// The geometry of the fill at gather `g` (0 = the full pill, 1 = the dot at the right), in px
/// measured from the button's top-left: `(left, top, width, height)`. Pure, so it is unit tested.
pub(crate) fn fill_geometry(width: f32, g: f32) -> (f32, f32, f32, f32) {
    let left = g * (width - GAP - DOT);
    let top = g * GAP;
    let w = width + g * (DOT - width);
    let h = HEIGHT + g * (DOT - HEIGHT);
    (left, top, w, h)
}

/// The label's paint offset at gather `g` (`-0.5rem` when gathered, `+0.25rem` for `expand`).
pub(crate) fn label_shift(expand: bool, g: f32) -> f32 {
    if expand {
        EXPAND_SHIFT * (1.0 - g)
    } else {
        -LABEL_SHIFT * g
    }
}

/// A pill with a label and an arrow whose fill gathers around the icon on hover or focus. Build it
/// with [`PillButton::new`].
///
/// ```ignore
/// PillButton::new("ask", &theme, "Haz una pregunta").on_click(|_, _, _| {})
/// PillButton::new("start", &theme, "Empezar un proyecto").expand(true)
/// ```
#[derive(IntoElement)]
pub struct PillButton {
    id: SharedString,
    theme: Theme,
    label: SharedString,
    expand: bool,
    icon: Option<Icon>,
    disabled: bool,
    focusable: bool,
    on_click: Option<Box<ClickFn>>,
}

impl PillButton {
    pub fn new(id: impl Into<SharedString>, theme: &Theme, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            label: label.into(),
            expand: false,
            icon: None,
            disabled: false,
            focusable: true,
            on_click: None,
        }
    }

    /// Starts as the circle and spreads into the pill on hover (`pill-button.css:90-112`).
    pub fn expand(mut self, expand: bool) -> Self {
        self.expand = expand;
        self
    }

    /// Replaces the painted arrow with a stroke icon (tinted `--mk-bg`).
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus (tab stop + ring); on by default.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }
}

impl RenderOnce for PillButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let enabled = !self.disabled;
        let id = ElementId::from(self.id.clone());
        let focus = (enabled && self.focusable && self.on_click.is_some())
            .then(|| focus::handle(window, cx, &id));
        let is_focused = focus.as_ref().is_some_and(|h| h.is_focused(window));

        let theme = self.theme;
        let expand = self.expand;
        let state_key = ElementId::NamedChild(
            Box::new(id.clone()),
            SharedString::new_static("mk-pill-state"),
        );
        let state_entity = window.use_keyed_state(state_key, cx, |_, _| PillState {
            hovered: false,
            gather: Tween::new(if expand { 1.0 } else { 0.0 }),
            slide: Tween::new(if expand { 1.0 } else { 0.0 }),
            ink: Tween::new(if expand { 1.0 } else { 0.0 }),
        });

        let hover = state_entity.clone();
        let g = state_entity.update(cx, |s, _| {
            let target = if expand {
                if s.hovered || is_focused { 0.0 } else { 1.0 }
            } else if s.hovered || is_focused {
                1.0
            } else {
                0.0
            };
            if motion::reduced_motion() {
                s.gather.set(target);
                s.slide.set(target);
                s.ink.set(target);
            } else {
                let at = motion::now();
                s.gather.to_at(target, GATHER, ease::SWATCH, at);
                s.slide.to_at(target, LABEL_SLIDE, ease::SWATCH, at);
                s.ink
                    .to_at(target, LABEL_INK, CSS_EASE, at + LABEL_INK_DELAY);
            }
            (
                s.gather.tick(window),
                s.slide.tick(window),
                s.ink.tick(window),
            )
        });
        let (g, slide, ink_mix) = g;

        let ink = c.text;
        let on_ink = c.bg;
        let label_color = lerp(on_ink, ink, ink_mix.clamp(0.0, 1.0));
        let shift = label_shift(expand, slide);

        let press = Press::new(window, cx, &id, enabled);
        let squashing = press.squashing();
        let ring_radius = HEIGHT / 2.0;
        let icon = self.icon;
        let fill_g = g;

        let probe = self.label.clone();
        let base: Stateful<Div> = div().id(id.clone()).block_mouse_except_scroll();
        let label = div()
            .relative()
            .left(px(shift))
            .whitespace_nowrap()
            .text_size(px(16.0))
            .line_height(px(16.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(label_color)
            .child(self.label);
        let el = base
            .when(squashing.is_some(), |d| d.size_full())
            .when(squashing.is_none(), |d| d.h(px(HEIGHT)))
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .pl(px(PAD_LEFT))
            .pr(px(PAD_RIGHT))
            .rounded_full()
            .font_family(theme.typography.ui_family)
            .whitespace_nowrap()
            // The fill: a rounded rect that shrinks from the full pill to the dot (a size change
            // standing in for the web's `clip-path`).
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
                        let w = f32::from(bounds.size.width);
                        let (left, top, fw, fh) = fill_geometry(w, fill_g);
                        let rect = Bounds::new(
                            point(bounds.left() + px(left), bounds.top() + px(top)),
                            size(px(fw), px(fh)),
                        );
                        let radius = px((fw.min(fh)) / 2.0);
                        window.paint_quad(quad(
                            rect,
                            Corners::all(radius),
                            ink,
                            Edges::all(px(0.0)),
                            transparent_black(),
                            BorderStyle::Solid,
                        ));
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(label)
            // The icon (a painted arrow, or a stroke icon).
            .child(
                div()
                    .absolute()
                    .right(px(ICON_RIGHT))
                    .top(px((HEIGHT - ICON) / 2.0))
                    .size(px(ICON))
                    .when_some(icon, |d, i| {
                        d.child(icon_in(mk_icons::IconSet::Stroke, i, ICON, on_ink))
                    })
                    .when(icon.is_none(), |d| d.child(arrow_canvas(on_ink))),
            )
            .when(enabled, |d| {
                d.cursor_pointer().on_hover(move |inside, window, cx| {
                    hover.update(cx, |s, _| s.hovered = *inside);
                    window.refresh();
                })
            })
            .when(!enabled, |d| d.opacity(0.5).cursor_not_allowed());

        let mut el =
            crate::layout_probe::mark(el, crate::layout_probe::BoxKind::Widget, probe, false);
        if enabled && let Some(f) = self.on_click {
            el = el.on_click(move |e, w, cx| f(e, w, cx));
        }
        press.finish(
            el,
            ButtonRoot {
                id: &id,
                focus,
                ring_radius,
                ring_color: theme.focus_ring(),
            },
            window,
        )
    }
}

struct PillState {
    hovered: bool,
    gather: Tween<f32>,
    /// The label slide, 0.45 s.
    slide: Tween<f32>,
    /// The label colour, 0.2 s after 50 ms.
    ink: Tween<f32>,
}

/// The 18 px default arrow (`M5 12h14`, `m13 6 6 6-6 6`, 24-unit viewBox at stroke 2,
/// `engine.ts:27-28`), painted scaled to the icon box.
fn arrow_canvas(color: Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let s = f32::from(bounds.size.width) / 24.0;
            let left = f32::from(bounds.left());
            let top = f32::from(bounds.top());
            let p = |x: f32, y: f32| point(px(left + x * s), px(top + y * s));
            let mut builder = PathBuilder::stroke(px(2.0 * s));
            builder.move_to(p(5.0, 12.0));
            builder.line_to(p(19.0, 12.0));
            builder.move_to(p(13.0, 6.0));
            builder.line_to(p(19.0, 12.0));
            builder.line_to(p(13.0, 18.0));
            let color: Hsla = color.into();
            if let Ok(path) = builder.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size(px(ICON))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{AnyElement, Context, Render, TestAppContext, div};

    use super::*;
    use crate::motion::testing as mtest;
    use crate::testing;

    #[test]
    fn fill_starts_full_and_ends_as_the_dot() {
        let (l, t, w, h) = fill_geometry(200.0, 0.0);
        assert_eq!((l, t, w, h), (0.0, 0.0, 200.0, HEIGHT));
        let (l, t, w, h) = fill_geometry(200.0, 1.0);
        assert!((l - (200.0 - GAP - DOT)).abs() < 1e-4);
        assert!((t - GAP).abs() < 1e-4);
        assert!((w - DOT).abs() < 1e-4 && (h - DOT).abs() < 1e-4);
        // Halfway the radius stays a pill.
        let (_, _, w, h) = fill_geometry(200.0, 0.5);
        assert!(w > DOT && w < 200.0 && h > DOT && h < HEIGHT);
    }

    #[test]
    fn label_shift_matches_the_two_variants() {
        assert_eq!(label_shift(false, 0.0), 0.0);
        assert_eq!(label_shift(false, 1.0), -LABEL_SHIFT);
        assert_eq!(label_shift(true, 1.0), 0.0);
        assert_eq!(label_shift(true, 0.0), EXPAND_SHIFT);
    }

    #[test]
    fn geometry_constants_match_the_css() {
        assert_eq!(HEIGHT, 48.0);
        assert_eq!(DOT, 36.0);
        assert_eq!(GAP, 6.0);
        assert_eq!(PAD_LEFT, 24.0);
        assert_eq!(ICON, 18.0);
    }

    type BuildFn = Box<dyn Fn(&mut Window, &mut Context<Host>) -> AnyElement>;

    struct Host {
        build: BuildFn,
    }

    impl Render for Host {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(420.0))
                .p(px(24.0))
                .child((self.build)(window, cx))
        }
    }

    fn open(
        cx: &mut TestAppContext,
        clicks: Rc<Cell<u32>>,
    ) -> (gpui::Entity<Host>, &mut gpui::VisualTestContext) {
        testing::open_window(cx, move |_, _| {
            let build: BuildFn = Box::new(move |_, _| {
                let c = clicks.clone();
                div()
                    .flex()
                    .gap(px(12.0))
                    .child(
                        PillButton::new("pill-a", &Theme::dark(), "Haz una pregunta")
                            .on_click(move |_, _, _| c.set(c.get() + 1)),
                    )
                    .child(
                        PillButton::new("pill-b", &Theme::dark(), "Empezar un proyecto")
                            .expand(true),
                    )
                    .child(
                        PillButton::new("pill-off", &Theme::dark(), "Deshabilitado").disabled(true),
                    )
                    .into_any_element()
            });
            Host { build }
        })
    }

    #[gpui::test]
    fn pill_click_and_keyboard_fire_and_settle_idle(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let clicks = Rc::new(Cell::new(0));
        let (_h, vcx) = open(cx, clicks.clone());
        mtest::assert_idle(vcx);

        testing::click_id(vcx, "pill-a");
        assert_eq!(clicks.get(), 1);
        mtest::settle(vcx);
        mtest::assert_idle(vcx);

        // Tab focuses pill-a (the fill gathers, then settles); Enter / Space activate it.
        testing::press(vcx, "tab");
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
        testing::press(vcx, "enter");
        testing::press(vcx, "space");
        assert_eq!(clicks.get(), 3);
        mtest::settle(vcx);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn pill_disabled_ignores_pointer(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let clicks = Rc::new(Cell::new(0));
        let (_h, vcx) = open(cx, clicks.clone());
        mtest::assert_idle(vcx);
        let b = testing::bounds_of(vcx, "pill-off").expect("disabled pill measured");
        assert!((f32::from(b.size.height) - HEIGHT).abs() < 0.5);
        testing::click_id(vcx, "pill-off");
        assert_eq!(clicks.get(), 0);
        mtest::assert_idle(vcx);
    }

    #[gpui::test]
    fn pill_reduced_motion_gathers_instantly(cx: &mut TestAppContext) {
        let _clock = mtest::freeze_clock();
        let _r = mtest::reduced_motion_override(true);
        let clicks = Rc::new(Cell::new(0));
        let (_h, vcx) = open(cx, clicks.clone());
        mtest::assert_idle(vcx);
        testing::press(vcx, "tab");
        mtest::assert_idle(vcx);
        testing::click_id(vcx, "pill-a");
        assert_eq!(clicks.get(), 1);
        mtest::assert_idle(vcx);
    }
}
