//! `BadgeButton`: a button with a label and an inline count badge, as the web `badge-button`
//! (`components/badge-button/badge-button.css`, `engine.ts`; demo `apps/playground/src/demos/badge-button`).
//!
//! - Button (`badge-button.css:3-6`): `min-height 48`, padding `.65rem 1rem .65rem 1.25rem`
//!   (10.4 / 16 / 10.4 / 20 px), 1 px `outline_soft` border, `surface_3` fill, `text` label in DM Sans
//!   500 15 px, `gap .7rem`. Hover: the radius opens from 16 to 24 px in 320 ms `SWATCH` and the fill
//!   goes to `surface_4` in 160 ms (`:7-9`). Focus ring 2 px, offset 4 (`:10`). Disabled: opacity
//!   `.4` (`:11-12`).
//! - Count (`:13`): `min-width 26`, `height 26`, `padding 0 6`, pill, `accent` fill, `on_accent`
//!   text, 12 px weight 650, tabular digits; hidden at 0 while `hide_zero` (`:14`).
//! - Motion (`engine.ts:60-75`): the digits roll (`rollDigits`, 0.34 s); the badge pops from
//!   `(scale .35, y 7)` on `POP` when it appears and from `.8` on `SWATCH` when it changes, 0.5 s;
//!   a click presses the whole button (squash, `:78`). Above `max` (99) the badge reads `99+`.
//!   The pop pose and the roll row come from [`crate::badge_pop`].
//!
//! The count is controlled, like the React wrapper (`README.md:122`): the host owns it, passes it
//! with [`BadgeButton::count`] and receives [`BadgeButton::on_change`] with the next value on each
//! activation (`count + step`, rounded and clamped to a non-negative integer, `engine.ts:21,50,80`).
//! A step of 0 leaves the count alone and only calls [`BadgeButton::on_click`] (`:10`).
//!
//! ```ignore
//! BadgeButton::new("pending", &theme)
//!     .label("Añadir pendiente")
//!     .count(count)
//!     .on_change(move |next, _, cx| this.update(cx, |s, cx| { s.count = next; cx.notify(); }))
//! ```

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ClickEvent, ElementId, FontWeight, IntoElement, MouseButton, RenderOnce, Rgba,
    SharedString, Window, div, prelude::*, px, relative,
};
use mk_theme::motion::{CubicBezier, Ease, ease};
use mk_theme::{Theme, rgb};

use crate::badge_pop::{self, MAX_COUNT, ROLL_DURATION, format_count, pop_at, pop_running_at};
use crate::focus::{self, FocusNext, FocusPrev};
use crate::layout_probe::{BoxKind, mark};
use crate::motion::{self, RollDirection, RollingText, Tween};
use crate::paint::rgba_bits;
use crate::press_wiring::Press;

/// `min-height: 48px` (`badge-button.css:5`).
pub const MIN_HEIGHT: f32 = 48.0;
/// `padding: .65rem 1rem .65rem 1.25rem`, top / bottom (`badge-button.css:5`).
pub const PAD_Y: f32 = 10.4;
/// Left padding, `1.25rem` (`badge-button.css:5`).
pub const PAD_LEFT: f32 = 20.0;
/// Right padding, `1rem` (`badge-button.css:5`).
pub const PAD_RIGHT: f32 = 16.0;
/// `gap: .7rem` between label and badge (`badge-button.css:4`).
pub const GAP: f32 = 11.2;
/// Label size, `.9375rem` weight 500 (`badge-button.css:6`).
pub const LABEL_SIZE: f32 = 15.0;
/// Resting radius (`badge-button.css:5`, `border-radius: 16px`).
pub const RADIUS_REST: f32 = 16.0;
/// Hover radius (`badge-button.css:9`, `border-radius: 24px`).
pub const RADIUS_HOVER: f32 = 24.0;
/// `transition: border-radius 320ms var(--mk-ease-swatch)` (`badge-button.css:7`).
pub const RADIUS_DURATION: Duration = Duration::from_millis(320);
/// `transition: background 160ms` (`badge-button.css:7`).
pub const FILL_DURATION: Duration = Duration::from_millis(160);
/// CSS `ease`, the default timing function of `transition: background 160ms`.
const CSS_EASE: Ease = Ease::Cubic(CubicBezier::new(0.25, 0.1, 0.25, 1.0));
/// `outline-offset: 4px` of the focus ring (`badge-button.css:10`).
pub const FOCUS_OFFSET: f32 = 4.0;
/// `opacity: .4` when disabled (`badge-button.css:11-12`; the web value, not the kit's 0.38).
pub const DISABLED_OPACITY: f32 = 0.4;
/// `min-width: 26px; height: 26px` of the count (`badge-button.css:13`).
pub const BADGE_SIZE: f32 = 26.0;
/// `padding: 0 6px` of the count (`badge-button.css:13`).
pub const BADGE_PAD_X: f32 = 6.0;
/// `font-size: .75rem` of the count (`badge-button.css:13`).
pub const BADGE_TEXT_SIZE: f32 = 12.0;
/// `font-weight: 650` of the count (`badge-button.css:13`).
pub const BADGE_WEIGHT: f32 = 650.0;
/// Largest count the web keeps, `Number.MAX_SAFE_INTEGER` (`engine.ts:21`).
const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

type ChangeFn = Box<dyn Fn(usize, &mut Window, &mut App) + 'static>;
type ClickFn = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// The count after an activation: `count + step` rounded to a non-negative integer
/// (`engine.ts:21,80`).
pub fn next_count(count: usize, step: i64) -> usize {
    let next = (count as i128 + i128::from(step)).clamp(0, i128::from(MAX_SAFE_INTEGER));
    next as usize
}

/// Whether the badge is hidden for `count` (`engine.ts:59`, `hideZero !== false && count === 0`).
pub fn badge_hidden(count: usize, hide_zero: bool) -> bool {
    hide_zero && count == 0
}

/// How the badge reacts to a count change (`engine.ts:60-73`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeChange {
    /// Same count: nothing happens.
    None,
    /// The new count hides the badge, or motion is reduced: the text changes at once.
    Instant,
    /// Digits roll in `direction` and the badge pops; `appearing` when it came from hidden
    /// (`(.35, 7)` on `POP`) and not just changed (`.8` on `SWATCH`).
    Animate {
        direction: RollDirection,
        appearing: bool,
    },
}

/// The pure decision of `setCount` (`engine.ts:60-73`).
pub fn badge_change(
    previous: usize,
    next: usize,
    hide_zero: bool,
    reduced_motion: bool,
) -> BadgeChange {
    if previous == next {
        return BadgeChange::None;
    }
    if reduced_motion || badge_hidden(next, hide_zero) {
        return BadgeChange::Instant;
    }
    BadgeChange::Animate {
        direction: if next >= previous {
            RollDirection::Up
        } else {
            RollDirection::Down
        },
        appearing: badge_hidden(previous, hide_zero),
    }
}

/// Per-button motion state, kept across frames.
struct BadgeState {
    count: usize,
    pop_start: Option<Instant>,
    appearing: bool,
    rolling: RollingText,
    fg_bits: u32,
    radius: Tween<f32>,
    fill: Tween<f32>,
}

/// A button with a label and an inline, animated count badge.
#[derive(IntoElement)]
pub struct BadgeButton {
    id: ElementId,
    theme: Theme,
    label: SharedString,
    count: usize,
    step: i64,
    hide_zero: bool,
    max: usize,
    disabled: bool,
    focusable: bool,
    on_change: Option<ChangeFn>,
    on_click: Option<ClickFn>,
}

impl BadgeButton {
    /// A button with the web default label (`Guardar`, `engine.ts:31`) and count 0.
    pub fn new(id: impl Into<ElementId>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            label: "Guardar".into(),
            count: 0,
            step: 1,
            hide_zero: true,
            max: MAX_COUNT,
            disabled: false,
            focusable: true,
            on_change: None,
            on_click: None,
        }
    }

    /// The button text.
    #[must_use]
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    /// The count shown (host-owned).
    #[must_use]
    pub fn count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }

    /// Increment requested by an activation, default 1; 0 keeps the count (`engine.ts:10`).
    #[must_use]
    pub fn step(mut self, step: i64) -> Self {
        self.step = step;
        self
    }

    /// Hides the badge at 0 (default true, `engine.ts:12`).
    #[must_use]
    pub fn hide_zero(mut self, hide_zero: bool) -> Self {
        self.hide_zero = hide_zero;
        self
    }

    /// Largest count shown as is; above it the badge reads `max+` (default 99, minimum 1;
    /// `engine.ts:49`).
    #[must_use]
    pub fn max(mut self, max: usize) -> Self {
        self.max = max.max(1);
        self
    }

    /// Dimmed to `.4`, inert and out of the tab order.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keyboard focus (tab stop and ring); on by default.
    #[must_use]
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Called with the next count when an activation changes it (`onChange`, `engine.ts:74`).
    #[must_use]
    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Box::new(f));
        self
    }

    /// Called on every activation (pointer click, `Enter`, `Space`), also with step 0.
    #[must_use]
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }
}

/// The badge slot width: the widest digit run of `text` plus the padding, at least
/// [`BADGE_SIZE`] (`min-width: 26px; padding: 0 6px`).
fn badge_width(window: &Window, family: &'static str, text: &str) -> f32 {
    let mut style = window.text_style();
    style.font_family = family.into();
    style.font_weight = FontWeight(BADGE_WEIGHT);
    let font = style.font();
    let id = window.text_system().resolve_font(&font);
    let size = px(BADGE_TEXT_SIZE);
    let advance = |ch: char| {
        window
            .text_system()
            .advance(id, size, ch)
            .map_or(BADGE_TEXT_SIZE * 0.55, |s| f32::from(s.width))
    };
    let digit = ('0'..='9').map(advance).fold(0.0_f32, f32::max);
    let text_w: f32 = text
        .chars()
        .map(|ch| {
            if ch.is_ascii_digit() {
                digit
            } else {
                advance(ch)
            }
        })
        .sum();
    (text_w + 2.0 * BADGE_PAD_X).ceil().max(BADGE_SIZE)
}

fn new_roller(theme: &Theme, text: &str, color: Rgba) -> RollingText {
    let mut r = badge_pop::roller(
        text,
        theme.typography.ui_family,
        BADGE_TEXT_SIZE,
        16.0,
        FontWeight(BADGE_WEIGHT),
        color.into(),
        ROLL_DURATION,
    );
    r.jump_to(text);
    r
}

impl RenderOnce for BadgeButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let roles = self.theme.mk_roles();
        let enabled = !self.disabled;
        let id = self.id.clone();
        let accent = rgb(roles.accent);
        let on_accent = rgb(roles.on_accent);
        let label_text = format_count(self.count, self.max);
        let hidden = badge_hidden(self.count, self.hide_zero);

        // Motion state.
        let state = window.use_keyed_state(
            ElementId::NamedChild(Box::new(id.clone()), "badge-button-state".into()),
            cx,
            |_, _| BadgeState {
                count: self.count,
                pop_start: None,
                appearing: false,
                rolling: new_roller(&self.theme, label_text.as_ref(), on_accent),
                fg_bits: rgba_bits(on_accent),
                radius: Tween::new(RADIUS_REST),
                fill: Tween::new(0.0),
            },
        );
        let at = motion::now();
        let fg_bits = rgba_bits(on_accent);
        let (pose, rolling_el, radius, fill) = state.update(cx, |st, _| {
            if st.fg_bits != fg_bits {
                st.fg_bits = fg_bits;
                st.rolling = new_roller(&self.theme, st.rolling.text(), on_accent);
            }
            match badge_change(
                st.count,
                self.count,
                self.hide_zero,
                motion::reduced_motion(),
            ) {
                BadgeChange::None => {}
                BadgeChange::Instant => {
                    st.rolling.jump_to(label_text.as_ref());
                    st.pop_start = None;
                }
                BadgeChange::Animate {
                    direction,
                    appearing,
                } => {
                    st.rolling.set_with(label_text.as_ref(), direction);
                    st.pop_start = Some(at);
                    st.appearing = appearing;
                }
            }
            st.count = self.count;
            if st.pop_start.is_some() && !pop_running_at(st.pop_start, at) {
                st.pop_start = None;
            }
            if !st.rolling.is_rolling_at(at) && st.rolling.text() != label_text.as_ref() {
                st.rolling.jump_to(label_text.as_ref());
            }
            if !enabled {
                st.radius.set(RADIUS_REST);
                st.fill.set(0.0);
            }
            let pose = pop_at(st.pop_start, st.appearing, at);
            let rolling_el = st
                .rolling
                .is_rolling_at(at)
                .then(|| st.rolling.element(window));
            (
                pose,
                rolling_el,
                st.radius.tick(window).max(0.0),
                st.fill.tick(window).clamp(0.0, 1.0),
            )
        });
        if pop_running_at(state.read(cx).pop_start, at) {
            motion::request_frame(window);
        }

        let bg = motion::lerp(c.surface_3, c.surface_4, fill);

        // Press (squash) and focus.
        let press = Press::new(window, cx, &id, enabled);
        let squashing = press.squashing();
        let focus_handle = (enabled && self.focusable).then(|| focus::handle(window, cx, &id));

        let badge: Option<AnyElement> = (!hidden).then(|| {
            let width = badge_width(window, ty.ui_family, label_text.as_ref());
            let half = (BADGE_SIZE / 2.0) * (1.0 - pose.scale);
            let inset_x = (1.0 - pose.scale) / 2.0;
            // GPUI cannot scale text: the pill's box follows the pose and the digits fade in with
            // it (`docs/teoria-de-diseno.md` §8.3); the slot keeps its layout size, as the web's
            // transform does.
            let content_alpha = if pose.scale >= 1.0 {
                1.0
            } else {
                ((pose.scale - 0.5) / 0.5).clamp(0.0, 1.0)
            };
            let content = match rolling_el {
                Some(el) => el.into_any_element(),
                None => div()
                    .font_family(ty.ui_family)
                    .font_weight(FontWeight(BADGE_WEIGHT))
                    .text_size(px(BADGE_TEXT_SIZE))
                    .line_height(px(16.0))
                    .text_color(on_accent)
                    .whitespace_nowrap()
                    .child(label_text.clone())
                    .into_any_element(),
            };
            div()
                .relative()
                .flex_none()
                .w(px(width))
                .h(px(BADGE_SIZE))
                .child(
                    div()
                        .absolute()
                        .left(relative(inset_x))
                        .right(relative(inset_x))
                        .top(px(half + pose.offset))
                        .bottom(px(half - pose.offset))
                        .rounded_full()
                        .bg(accent)
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().opacity(content_alpha).child(content)),
                )
                .into_any_element()
        });

        let hover_state = state.clone();
        let mut el = div()
            .id(id.clone())
            .occlude()
            .when(squashing.is_some(), |d| d.size_full())
            .when(squashing.is_none(), |d| d.min_h(px(MIN_HEIGHT)))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(GAP))
            .pl(px(PAD_LEFT))
            .pr(px(PAD_RIGHT))
            .py(px(PAD_Y))
            .border_1()
            .border_color(c.outline_soft)
            .rounded(px(radius))
            .bg(bg)
            .text_color(c.text)
            .font_family(ty.ui_family)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(LABEL_SIZE))
            .whitespace_nowrap()
            .when(self.disabled, |d| {
                d.opacity(DISABLED_OPACITY).cursor_not_allowed()
            })
            .when(enabled, |d| {
                d.cursor_pointer().on_hover(move |hovered, window, cx| {
                    hover_state.update(cx, |s, _| {
                        let (r, f) = if *hovered {
                            (RADIUS_HOVER, 1.0)
                        } else {
                            (RADIUS_REST, 0.0)
                        };
                        s.radius.to(r, RADIUS_DURATION, ease::SWATCH);
                        s.fill.to(f, FILL_DURATION, CSS_EASE);
                    });
                    window.refresh();
                })
            })
            .child(div().child(self.label.clone()))
            .when_some(badge, |d, b| d.child(b));

        el = mark(el, BoxKind::Widget, self.label.to_string(), false);

        if enabled {
            let on_change = self.on_change;
            let on_click = self.on_click;
            let (count, step) = (self.count, self.step);
            el = el.on_click(move |e, window, cx| {
                if let Some(f) = &on_click {
                    f(e, window, cx);
                }
                let next = next_count(count, step);
                if next != count
                    && let Some(f) = &on_change
                {
                    f(next, window, cx);
                }
            });
        }

        // Pointer press records the squash (before the focus wiring, so its `prevent_default`
        // still runs), then the focus: tab stop plus a ring offset 4 px (`:10`).
        let ring_color = self.theme.focus_ring();
        let ring_radius = radius + FOCUS_OFFSET - 2.0;
        let el = press.attach(el.relative(), window);
        let mut el = focus::wire(el, None, &id, radius, ring_color);
        if let Some(handle) = focus_handle {
            let ring = div()
                .absolute()
                // The ring sits outside the 1 px border, then `ring_element` dilates it by 2.
                .top(px(-(1.0 + FOCUS_OFFSET - 2.0)))
                .left(px(-(1.0 + FOCUS_OFFSET - 2.0)))
                .right(px(-(1.0 + FOCUS_OFFSET - 2.0)))
                .bottom(px(-(1.0 + FOCUS_OFFSET - 2.0)))
                .child(focus::ring_element(
                    handle.clone(),
                    id.to_string(),
                    ring_radius - 2.0,
                    ring_color,
                ));
            el = el
                .track_focus(&handle)
                .on_action(|_: &FocusNext, window, _| window.focus_next())
                .on_action(|_: &FocusPrev, window, _| window.focus_prev())
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(ring);
        }
        press.wrap(el, window)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::badge_pop::POP_DURATION;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::motion::testing::{
        FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame,
    };
    use crate::testing::{bounds_of, click_id, open_window, press};

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn web_measures_are_the_css_ones() {
        assert_eq!(MIN_HEIGHT, 48.0);
        assert!((PAD_Y - 0.65 * 16.0).abs() < 1e-4);
        assert_eq!((PAD_LEFT, PAD_RIGHT), (1.25 * 16.0, 16.0));
        assert!((GAP - 0.7 * 16.0).abs() < 1e-4);
        assert_eq!(LABEL_SIZE, 0.9375 * 16.0);
        assert_eq!((RADIUS_REST, RADIUS_HOVER), (16.0, 24.0));
        assert_eq!((RADIUS_DURATION, FILL_DURATION), (ms(320), ms(160)));
        assert_eq!(FOCUS_OFFSET, 4.0);
        assert_eq!(DISABLED_OPACITY, 0.4);
        assert_eq!(
            (BADGE_SIZE, BADGE_PAD_X, BADGE_TEXT_SIZE, BADGE_WEIGHT),
            (26.0, 6.0, 12.0, 650.0)
        );
        assert_eq!(POP_DURATION, ms(500));
        assert_eq!(ROLL_DURATION, ms(340));
    }

    #[test]
    fn counts_normalise_step_and_overflow_like_the_engine() {
        assert_eq!(next_count(2, 1), 3);
        assert_eq!(next_count(2, 10), 12);
        assert_eq!(next_count(2, 0), 2);
        assert_eq!(next_count(1, -5), 0);
        assert_eq!(format_count(99, MAX_COUNT).as_ref(), "99");
        assert_eq!(format_count(100, MAX_COUNT).as_ref(), "99+");
        assert_eq!(format_count(8, 5).as_ref(), "5+");
        assert!(badge_hidden(0, true));
        assert!(!badge_hidden(0, false));
        assert!(!badge_hidden(1, true));
    }

    #[test]
    fn change_decision_follows_set_count() {
        use BadgeChange::*;
        assert_eq!(badge_change(3, 3, true, false), None);
        assert_eq!(badge_change(3, 0, true, false), Instant);
        assert_eq!(badge_change(0, 0, true, false), None);
        assert_eq!(badge_change(1, 2, true, true), Instant);
        assert_eq!(
            badge_change(0, 1, true, false),
            Animate {
                direction: RollDirection::Up,
                appearing: true
            }
        );
        assert_eq!(
            badge_change(0, 1, false, false),
            Animate {
                direction: RollDirection::Up,
                appearing: false
            }
        );
        assert_eq!(
            badge_change(5, 4, true, false),
            Animate {
                direction: RollDirection::Down,
                appearing: false
            }
        );
    }

    struct Host {
        theme: Theme,
        count: usize,
        step: i64,
        disabled: bool,
        clicks: Rc<Cell<u32>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let this = cx.entity();
            let clicks = self.clicks.clone();
            mark(
                div().w(px(420.0)).p(px(16.0)).child(
                    BadgeButton::new("bb", &self.theme)
                        .label("Añadir pendiente")
                        .count(self.count)
                        .step(self.step)
                        .disabled(self.disabled)
                        .on_click(move |_, _, _| clicks.set(clicks.get() + 1))
                        .on_change(move |next, _, cx| {
                            this.update(cx, |h, cx| {
                                h.count = next;
                                cx.notify();
                            });
                        }),
                ),
                BoxKind::Region,
                "root",
                false,
            )
        }
    }

    type Opened<'a> = (
        gpui::Entity<Host>,
        &'a mut gpui::VisualTestContext,
        Rc<Cell<u32>>,
    );

    fn host(cx: &mut TestAppContext, count: usize) -> Opened<'_> {
        let clicks = Rc::new(Cell::new(0));
        let c2 = clicks.clone();
        let (view, vcx) = open_window(cx, move |_, _| Host {
            theme: Theme::dark(),
            count,
            step: 1,
            disabled: false,
            clicks: c2,
        });
        (view, vcx, clicks)
    }

    fn texts(vcx: &mut gpui::VisualTestContext) -> Vec<String> {
        measure(vcx, 460.0, 200.0)
            .texts
            .into_iter()
            .map(|t| t.text)
            .collect()
    }

    #[gpui::test]
    fn badge_is_hidden_at_zero_and_reads_ninety_nine_plus(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx, _) = host(cx, 0);
        assert_eq!(texts(vcx), vec!["Añadir pendiente"]);
        for (count, want) in [(2, "2"), (120, "99+")] {
            view.update(vcx, |h, cx| {
                h.count = count;
                cx.notify();
            });
            assert_eq!(texts(vcx), vec!["Añadir pendiente", want]);
        }
        assert_idle(vcx);
    }

    #[gpui::test]
    fn click_steps_the_count_and_pops_then_idles(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (view, vcx, clicks) = host(cx, 0);
        assert_idle(vcx);

        click_id(vcx, "bb");
        assert_eq!(clicks.get(), 1);
        assert_eq!(view.read_with(vcx, |h, _| h.count), 1);
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "0 -> 1 pops the badge");
        advance(POP_DURATION + ms(100));
        render_frame(vcx);
        advance(ms(600));
        render_frame(vcx);
        assert_idle(vcx);

        click_id(vcx, "bb");
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "1 -> 2 rolls");
        advance(ms(900));
        render_frame(vcx);
        advance(ms(900));
        render_frame(vcx);
        assert_idle(vcx);
        assert_eq!(texts(vcx), vec!["Añadir pendiente", "2"]);
    }

    #[gpui::test]
    fn step_zero_keeps_the_count_but_still_clicks(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx, clicks) = host(cx, 4);
        view.update(vcx, |h, cx| {
            h.step = 0;
            cx.notify();
        });
        vcx.run_until_parked();
        click_id(vcx, "bb");
        assert_eq!(clicks.get(), 1);
        assert_eq!(view.read_with(vcx, |h, _| h.count), 4);
    }

    #[gpui::test]
    fn reduced_motion_changes_at_once_without_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let (_view, vcx, _) = host(cx, 0);
        click_id(vcx, "bb");
        let probe = FrameProbe::start();
        render_frame(vcx);
        probe.assert_none("reduced motion pop");
        assert_idle(vcx);
        assert_eq!(texts(vcx), vec!["Añadir pendiente", "1"]);
    }

    #[gpui::test]
    fn keyboard_activates_and_disabled_is_inert(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (view, vcx, clicks) = host(cx, 1);
        press(vcx, "tab enter");
        assert_eq!(clicks.get(), 1);
        press(vcx, "space");
        assert_eq!(clicks.get(), 2);
        assert_eq!(view.read_with(vcx, |h, _| h.count), 3);

        view.update(vcx, |h, cx| {
            h.disabled = true;
            cx.notify();
        });
        vcx.run_until_parked();
        click_id(vcx, "bb");
        press(vcx, "tab enter space");
        assert_eq!(clicks.get(), 2);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn hover_opens_the_radius_and_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let (_view, vcx, _) = host(cx, 2);
        assert_idle(vcx);
        let b = bounds_of(vcx, "bb").unwrap();
        vcx.simulate_mouse_move(b.center(), None, gpui::Modifiers::none());
        let probe = FrameProbe::start();
        render_frame(vcx);
        assert!(probe.requested() > 0, "hover animates the radius");
        advance(ms(400));
        render_frame(vcx);
        advance(ms(400));
        render_frame(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn button_is_at_least_48_tall_and_passes_the_audit(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        for count in [0, 7, 120] {
            let (_view, vcx, _) = host(cx, count);
            let frame = measure(vcx, 460.0, 200.0);
            let mut bad = Vec::new();
            let at = |what: &str| what.to_string();
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "root", &["root"], &mut bad);
            assert!(bad.is_empty(), "layout audit (count={count}): {bad:?}");
            let b = bounds_of(vcx, "bb").unwrap();
            assert!(
                f32::from(b.size.height) >= 47.9,
                "height {:?}",
                b.size.height
            );
        }
    }
}
